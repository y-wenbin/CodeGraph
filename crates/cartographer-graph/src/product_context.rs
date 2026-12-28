//! The screens, designs, features and tickets behind a piece of code, for `context_pack` and `impact_analysis`.

use crate::answer::AnswerReason;
use crate::cluster::metrics_of;
use anyhow::Result;
use cartographer_parser::extract::file_node_id;
use cartographer_store::{Dependent, EdgeKind, ExternalLink, GraphStore, Node, NodeKind};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ProductRef {
    pub id: String,
    pub name: String,
    pub kind: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub provider: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub url: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub status: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct NodeProductContext {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub features: Vec<ProductRef>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub prototypes: Vec<ProductRef>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub ui_elements: Vec<ProductRef>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub tickets: Vec<ProductRef>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub feature_flags: Vec<ProductRef>,
    /// Screens and controls that lead here over more than [`PRODUCT_DEPTH`] steps, which are not listed
    #[serde(skip)]
    pub beyond_depth: usize,
}

/// How many steps from code to a screen still say something about both
const PRODUCT_DEPTH: usize = 5;
const PRODUCT_KINDS: &[NodeKind] = &[
    NodeKind::Feature,
    NodeKind::Prototype,
    NodeKind::DesignComponent,
    NodeKind::UiSurface,
    NodeKind::UiElement,
    NodeKind::Ticket,
    NodeKind::FeatureFlag,
];

impl NodeProductContext {
    pub fn is_empty(&self) -> bool {
        self.features.is_empty()
            && self.prototypes.is_empty()
            && self.ui_elements.is_empty()
            && self.tickets.is_empty()
            && self.feature_flags.is_empty()
    }

    pub(crate) fn depth_reason(&self) -> Option<AnswerReason> {
        let message = format!("{} more screens and controls are over {PRODUCT_DEPTH} steps away.", self.beyond_depth);
        (self.beyond_depth > 0).then(|| AnswerReason::new("product_depth_limit_reached", message))
    }
}

impl ProductRef {
    /// With only what the graph says of it
    pub(crate) fn new(n: &Node) -> Self {
        let metrics = metrics_of(n);
        let text = |key: &str| metrics.get(key).and_then(Value::as_str).unwrap_or_default().to_string();
        Self {
            id: n.id.clone(),
            name: n.name.clone(),
            kind: n.kind.as_str().to_string(),
            provider: text("provider"),
            url: text("url"),
            status: text("status"),
        }
    }
}

/// The links to trackers and design tools by node, which complete a [`ProductRef`].
pub(crate) struct ExternalLinks(HashMap<String, ExternalLink>);

impl ExternalLinks {
    pub fn load(store: &GraphStore) -> Result<Self> {
        let links = store.list_external_links(None)?;
        Ok(Self(links.into_iter().map(|link| (link.node_id.clone(), link)).collect()))
    }

    pub fn product_ref(&self, n: &Node) -> ProductRef {
        let mut found = ProductRef::new(n);
        if let Some(link) = self.0.get(&n.id) {
            for (known, linked) in
                [(&mut found.provider, &link.provider), (&mut found.url, &link.url), (&mut found.status, &link.status)]
            {
                if known.is_empty() {
                    known.clone_from(linked);
                }
            }
        }
        found
    }
}

/// What uses a node over any number of links, and what those are linked to. `None` where there is nothing of it.
pub fn collect_product_context_for_node(store: &GraphStore, node_id: &str) -> Result<Option<NodeProductContext>> {
    collect_product_context(store, &[node_id.to_string()], &[])
}

/// The same for a whole set and what is inside of it, nearest first. One of `node_ids` is only listed
/// when another node leads to it.
pub fn collect_product_context(
    store: &GraphStore,
    node_ids: &[String],
    members: &[String],
) -> Result<Option<NodeProductContext>> {
    let mut nodes: HashMap<String, Node> = HashMap::new();
    for kind in PRODUCT_KINDS {
        nodes.extend(store.list_nodes_by_kind(kind)?.into_iter().map(|n| (n.id.clone(), n)));
    }
    if nodes.is_empty() {
        return Ok(None);
    }
    let Users { nearest_first, using_another } = users_of(store, with_files(store, node_ids, members)?)?;
    let (near, far) = nearest_first.split_at(nearest_first.partition_point(|(_, depth)| *depth <= PRODUCT_DEPTH));
    let near: Vec<&String> = near.iter().map(|(id, _)| id).collect();
    let links = product_links(store, &near)?;
    let mut listed: Vec<&String> = Vec::new();
    for id in near {
        if using_another.contains(id) || !node_ids.contains(id) {
            listed.push(id);
        }
        listed.extend(links.get(id).into_iter().flatten());
    }

    // Features bring their tickets and designs
    let features: Vec<&String> =
        listed.iter().filter(|id| nodes.get(**id).is_some_and(|n| n.kind == NodeKind::Feature)).copied().collect();
    let feature_links = product_links(store, &features)?;
    listed.extend(features.iter().filter_map(|id| feature_links.get(*id)).flatten());

    let is_screen = |(id, _): &&(String, usize)| {
        nodes.get(id).is_some_and(|n| matches!(n.kind, NodeKind::UiElement | NodeKind::UiSurface))
    };
    let mut context = NodeProductContext { beyond_depth: far.iter().filter(is_screen).count(), ..Default::default() };
    let external = ExternalLinks::load(store)?;
    let mut seen = HashSet::new();
    for node in listed.into_iter().filter(|id| seen.insert(*id)).filter_map(|id| nodes.get(id)) {
        let list = match node.kind {
            NodeKind::Feature => &mut context.features,
            NodeKind::Prototype | NodeKind::DesignComponent => &mut context.prototypes,
            NodeKind::UiElement | NodeKind::UiSurface => &mut context.ui_elements,
            NodeKind::Ticket => &mut context.tickets,
            NodeKind::FeatureFlag => &mut context.feature_flags,
            _ => continue,
        };
        list.push(external.product_ref(node));
    }
    Ok((!context.is_empty() || context.beyond_depth > 0).then_some(context))
}

/// Each with its file, because tickets, features and designs can be linked to that instead of the symbol.
fn with_files(store: &GraphStore, node_ids: &[String], members: &[String]) -> Result<Vec<String>> {
    let nodes = store.get_nodes_by_ids(node_ids.iter().chain(members))?;
    let file_ids: HashSet<String> = nodes.values().map(|n| file_node_id(&n.file_path)).collect();
    let files = store.get_nodes_by_ids(&file_ids)?;
    let mut seen = HashSet::new();
    let mut found = Vec::new();
    for id in node_ids.iter().chain(members) {
        let file = nodes.get(id).and_then(|n| files.get(&file_node_id(&n.file_path)));
        found.extend([Some(id), file.map(|f| &f.id)].into_iter().flatten().filter(|id| seen.insert(id.to_string())).cloned());
    }
    Ok(found)
}

/// Some nodes and all that uses them.
struct Users {
    /// With the number of links in between
    nearest_first: Vec<(String, usize)>,
    /// Those that use another of them, which the nodes at the start can do as well
    using_another: HashSet<String>,
}

fn users_of(store: &GraphStore, starts: Vec<String>) -> Result<Users> {
    let mut seen: HashSet<String> = starts.iter().cloned().collect();
    let mut using_another = HashSet::new();
    let mut nearest_first = Vec::new();
    let mut frontier = starts;
    for depth in 0.. {
        if frontier.is_empty() {
            break;
        }
        let mut next = Vec::new();
        let mut direct = direct_users(store, &frontier)?;
        for id in &frontier {
            for user in direct.remove(id).unwrap_or_default().into_iter().filter(|user| user != id) {
                if seen.insert(user.clone()) {
                    next.push(user.clone());
                }
                using_another.insert(user);
            }
        }
        nearest_first.extend(frontier.into_iter().map(|id| (id, depth)));
        frontier = next;
    }
    Ok(Users { nearest_first, using_another })
}

/// What a click, a request or an event can come from, by the node that it leads to.
fn direct_users(store: &GraphStore, ids: &[String]) -> Result<HashMap<String, Vec<String>>> {
    let (from_target, from_source): (Vec<EdgeKind>, Vec<EdgeKind>) = [
        EdgeKind::Calls,
        EdgeKind::Triggers,
        EdgeKind::ContainsUi,
        EdgeKind::Imports,
        EdgeKind::CallsRoute,
        EdgeKind::ExposesRoute,
        EdgeKind::PublishesEvent,
        EdgeKind::SubscribesEvent,
    ]
    .into_iter()
    .partition(|kind| kind.dependent() == Some(Dependent::Target));
    let mut users: HashMap<String, Vec<String>> = HashMap::new();
    for (user, id) in store.links_into(ids, &from_source)? {
        users.entry(id).or_default().push(user);
    }
    for (id, user) in store.links_from(ids, &from_target)? {
        users.entry(id).or_default().push(user);
    }
    Ok(users)
}

/// What nodes are linked to by hand or by a comment: features, designs, tickets and flags.
fn product_links(store: &GraphStore, ids: &[&String]) -> Result<HashMap<String, Vec<String>>> {
    let ids: Vec<String> = ids.iter().map(|id| id.to_string()).collect();
    let kinds = [
        EdgeKind::ImplementsFeature,
        EdgeKind::DesignedIn,
        EdgeKind::TrackedBy,
        EdgeKind::GatedBy,
        EdgeKind::TokensFrom,
    ];
    let mut links: HashMap<String, Vec<String>> = HashMap::new();
    for (id, linked) in store.links_from(&ids, &kinds)? {
        links.entry(id).or_default().push(linked);
    }
    Ok(links)
}

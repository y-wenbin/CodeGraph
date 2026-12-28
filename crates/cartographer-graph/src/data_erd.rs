//! `data_erd_map`: who reads and writes each table, and who publishes and receives each event.

use crate::answer::{by_file, ListedSymbol};
use anyhow::Result;
use cartographer_store::{Edge, EdgeKind, GraphStore, Node, NodeKind};
use serde::Serialize;
use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, Serialize)]
pub struct DataAccessorRef {
    #[serde(flatten)]
    pub symbol: ListedSymbol,
    pub provenance: String,
}

impl AsRef<ListedSymbol> for DataAccessorRef {
    fn as_ref(&self) -> &ListedSymbol {
        &self.symbol
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct DataTableEntry {
    pub id: String,
    pub name: String,
    #[serde(serialize_with = "by_file")]
    pub readers: Vec<DataAccessorRef>,
    #[serde(serialize_with = "by_file")]
    pub writers: Vec<DataAccessorRef>,
}

#[derive(Debug, Clone, Serialize)]
pub struct DataEventEntry {
    pub id: String,
    pub name: String,
    #[serde(serialize_with = "by_file")]
    pub publishers: Vec<DataAccessorRef>,
    #[serde(serialize_with = "by_file")]
    pub subscribers: Vec<DataAccessorRef>,
}

#[derive(Debug, Clone, Serialize)]
pub struct DataErdMap {
    pub status: String,
    pub tables: Vec<DataTableEntry>,
    pub events: Vec<DataEventEntry>,
}

/// The most used tables and events first.
pub fn data_erd_map(store: &GraphStore) -> Result<DataErdMap> {
    let tables: Vec<DataTableEntry> = accessed(store, NodeKind::Table, EdgeKind::ReadsTable, EdgeKind::WritesTable)?
        .into_iter()
        .map(|Accessed { node, first, second }| DataTableEntry { id: node.id, name: node.name, readers: first, writers: second })
        .collect();
    let events: Vec<DataEventEntry> =
        accessed(store, NodeKind::Event, EdgeKind::PublishesEvent, EdgeKind::SubscribesEvent)?
            .into_iter()
            .map(|Accessed { node, first, second }| DataEventEntry {
                id: node.id,
                name: node.name,
                publishers: first,
                subscribers: second,
            })
            .collect();
    let status = if tables.is_empty() && events.is_empty() { "layer_not_present" } else { "ok" };
    Ok(DataErdMap { status: status.to_string(), tables, events })
}

/// A table or an event, with what is linked to it in the first way and in the second.
struct Accessed {
    node: Node,
    first: Vec<DataAccessorRef>,
    second: Vec<DataAccessorRef>,
}

fn accessed(store: &GraphStore, kind: NodeKind, first: EdgeKind, second: EdgeKind) -> Result<Vec<Accessed>> {
    let nodes = store.list_nodes_by_kind(&kind)?;
    let mut links = store.get_edges_into(&nodes.iter().map(|n| n.id.clone()).collect::<Vec<_>>())?;
    links.retain(|e| e.kind == first || e.kind == second);
    let accessors = store.get_nodes_by_ids(links.iter().map(|e| &e.src_id).collect::<HashSet<_>>())?;
    let mut links_to: HashMap<&str, Vec<&Edge>> = HashMap::new();
    for e in &links {
        links_to.entry(&e.dst_id).or_default().push(e);
    }

    let mut found: Vec<Accessed> = nodes
        .into_iter()
        .map(|node| {
            let links = links_to.remove(node.id.as_str()).unwrap_or_default();
            let through = |kind: &EdgeKind| -> Vec<DataAccessorRef> {
                let mut seen = HashSet::new();
                let links = links.iter().filter(|e| e.kind == *kind && seen.insert(&e.src_id));
                links.filter_map(|e| Some(accessor_ref(accessors.get(&e.src_id)?, e))).collect()
            };
            let (first, second) = (through(&first), through(&second));
            Accessed { node, first, second }
        })
        .collect();
    found.sort_by_cached_key(|a| (Reverse(a.first.len() + a.second.len()), a.node.name.clone()));
    Ok(found)
}

fn accessor_ref(node: &Node, link: &Edge) -> DataAccessorRef {
    DataAccessorRef { symbol: node.into(), provenance: link.provenance.as_str().to_string() }
}

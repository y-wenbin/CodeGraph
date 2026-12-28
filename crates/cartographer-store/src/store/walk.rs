//! Follows links from node to node.

use super::GraphStore;
use crate::models::{Dependent, Edge, EdgeKind, Traversal, TraversalNode};
use anyhow::Result;
use std::collections::{btree_map::Entry, BTreeMap, HashSet};

/// The neighbors of a node, for [`GraphStore::walk`]: id, kind of the link, and whether it leads there
const LINKS_IN: &str = "SELECT src_id, kind, 0 FROM edges WHERE dst_id = ?1";
const LINKS_OUT: &str = "SELECT dst_id, kind, 1 FROM edges WHERE src_id = ?1";
/// What makes an object of the class that a constructor belongs to: the code names only the class.
const MAKERS_IN: &str = "SELECT make.src_id, make.kind, 0 FROM nodes n \
     JOIN edges has ON has.dst_id = n.id AND has.kind = 'CONTAINS' \
     JOIN nodes class ON class.id = has.src_id \
     JOIN edges make ON make.dst_id = class.id AND make.kind IN ('CALLS', 'TESTS') \
     WHERE n.id = ?1";
/// Whether the member `n` of `class` runs when an object of it is made
const IS_CONSTRUCTOR: &str = "(class.kind IN ('class', 'struct', 'enum') AND n.kind = 'method' AND (n.name = class.name \
         OR n.name IN ('constructor', '__init__', '__construct') \
         OR (n.name = 'init' AND n.file_path LIKE '%.swift') OR (n.name = 'initialize' AND n.file_path LIKE '%.rb')))";

/// One link that a walk can follow.
struct Step<'a> {
    from: &'a str,
    to: &'a str,
    kind: EdgeKind,
    /// The link points at `to`
    is_out: bool,
    depth: i64,
}

impl GraphStore {
    /// Everything reachable within `max_depth` links, whatever their kind.
    pub fn traverse_forward(&self, start_id: &str, max_depth: i64) -> Result<Vec<TraversalNode>> {
        Ok(self.walk(LINKS_OUT, &[start_id.to_string()], max_depth, |_| true)?.nodes)
    }

    /// Everything that leads here within `max_depth` links, whatever their kind.
    pub fn traverse_reverse(&self, target_id: &str, max_depth: i64) -> Result<Vec<TraversalNode>> {
        Ok(self.walk(LINKS_IN, &[target_id.to_string()], max_depth, |_| true)?.nodes)
    }

    /// Everything that depends on a member of the set, also across routes and events: see
    /// [`EdgeKind::dependent`]. The depth counts from the nearest member, and the members themselves
    /// are left out.
    pub fn traverse_reverse_from(&self, target_ids: &[String], max_depth: i64) -> Result<Traversal> {
        // Whoever serves or publishes a changed contract has to follow it, but its other contracts don't
        let mut providers: HashSet<String> = HashSet::new();
        let links = format!("{LINKS_IN} UNION ALL {MAKERS_IN} AND {IS_CONSTRUCTOR} UNION ALL {LINKS_OUT}");
        self.walk(&links, target_ids, max_depth, |step| {
            match (step.kind.dependent(), step.is_out) {
                (Some(Dependent::Source), false) => true,
                (Some(Dependent::Target), true) => !providers.contains(step.from),
                (Some(Dependent::Target), false) if step.depth == 1 => {
                    providers.insert(step.to.to_string());
                    true
                }
                _ => false,
            }
        })
    }

    /// Breadth first, so each node is expanded once however many paths lead to it.
    fn walk(
        &self,
        neighbors_sql: &str,
        starts: &[String],
        max_depth: i64,
        mut follows: impl FnMut(&Step) -> bool,
    ) -> Result<Traversal> {
        let mut stmt = self.conn.prepare_cached(neighbors_sql)?;
        let mut seen: HashSet<String> = starts.iter().cloned().collect();
        let mut frontier = starts.to_vec();
        let mut nodes = Vec::new();
        let mut depth = 0;
        loop {
            depth += 1;
            // Several links can lead to one node, and the strongest names it
            let mut found: BTreeMap<String, (u8, String, &str)> = BTreeMap::new();
            for from in &frontier {
                let mut rows = stmt.query([from])?;
                while let Some(row) = rows.next()? {
                    let (id, kind): (String, String) = (row.get(0)?, row.get(1)?);
                    let step = Step { from, to: &id, kind: EdgeKind::parse(&kind), is_out: row.get(2)?, depth };
                    if seen.contains(&id) || !follows(&step) {
                        continue;
                    }
                    let via = (link_rank(&kind), kind, from.as_str());
                    match found.entry(id) {
                        Entry::Vacant(slot) => {
                            slot.insert(via);
                        }
                        Entry::Occupied(mut slot) if via < *slot.get() => {
                            slot.insert(via);
                        }
                        Entry::Occupied(_) => {}
                    }
                }
            }
            if found.is_empty() || depth > max_depth {
                return Ok(Traversal { nodes, depth_limited: !found.is_empty() });
            }
            let next: Vec<String> = found.keys().cloned().collect();
            nodes.extend(found.into_iter().map(|(node_id, (_, via_kind, from))| TraversalNode {
                node_id,
                depth,
                via_kind,
                from_id: from.to_string(),
            }));
            seen.extend(next.iter().cloned());
            frontier = next;
        }
    }

    /// The links from a class to its constructors. A call that makes an object only leads to the class.
    pub fn constructors_of(&self, class_id: &str) -> Result<Vec<Edge>> {
        let condition = format!(
            "src_id = ?1 AND kind = 'CONTAINS' AND EXISTS \
             (SELECT 1 FROM nodes n, nodes class WHERE n.id = dst_id AND class.id = src_id AND {IS_CONSTRUCTOR})"
        );
        self.query_edges(&condition, [class_id])
    }

    /// `ids` and everything they contain, such as the methods of a class or the symbols of a file. Each once,
    /// `ids` first.
    pub fn with_members(&self, ids: &[String]) -> Result<Vec<String>> {
        let mut members = self.conn.prepare("SELECT dst_id FROM edges WHERE src_id = ?1 AND kind = 'CONTAINS'")?;
        let mut seen: HashSet<String> = HashSet::new();
        let mut found: Vec<String> = ids.iter().filter(|id| seen.insert(id.to_string())).cloned().collect();
        let mut next = 0;
        while let Some(id) = found.get(next) {
            let inside = members.query_map([id], |r| r.get(0))?.collect::<rusqlite::Result<Vec<String>>>()?;
            found.extend(inside.into_iter().filter(|id| seen.insert(id.clone())));
            next += 1;
        }
        Ok(found)
    }
}

fn link_rank(kind: &str) -> u8 {
    match kind {
        "TESTS" => 0,
        "CONTAINS" | "CO_CHANGES_WITH" => 2,
        _ => 1,
    }
}

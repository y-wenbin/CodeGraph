//! The architecture of a repository as Markdown with a Mermaid diagram.

use crate::arch_map::arch_map;
use crate::markdown::{markdown_code, markdown_text, mermaid_label};
use anyhow::Result;
use cartographer_store::GraphStore;
use std::collections::HashSet;
use std::fmt::Write as _;

/// The diagram has at most 20 domains, more than which nobody can read.
pub fn generate_bounded_markdown_report(store: &GraphStore, title: &str) -> Result<String> {
    let map = arch_map(store, "domains", None)?;
    let mod_map = arch_map(store, "modules", None)?;
    let stats = store.stats()?;

    let mut out = String::new();
    writeln!(&mut out, "# Architecture Report — {}\n", markdown_text(title))?;
    writeln!(&mut out, "## Summary")?;
    writeln!(
        &mut out,
        "- **Files**: {} · **Nodes**: {} · **Edges**: {} · **SQLite Mode**: `{}`",
        stats.files, stats.nodes, stats.edges, stats.journal_mode
    )?;
    writeln!(
        &mut out,
        "- **Provenance**: {}",
        stats
            .by_provenance
            .iter()
            .map(|(k, v)| format!("{k}={v}"))
            .collect::<Vec<_>>()
            .join(", ")
    )?;
    for (what, gaps) in [("domains", &map.reasons), ("modules", &mod_map.reasons)] {
        for gap in gaps {
            writeln!(&mut out, "- **Not all {what} are shown**: {}", markdown_text(&gap.message))?;
        }
    }
    writeln!(
        &mut out,
        "- **Circular File Dependencies**: {}\n",
        map.circular_dependencies.len()
    )?;

    writeln!(&mut out, "## Domain Architecture Map (Bounded <= 20 Nodes)\n")?;
    writeln!(&mut out, "```mermaid")?;
    writeln!(&mut out, "flowchart LR")?;
    let mut shown_ids = HashSet::new();
    for d in map.domains.iter().take(20) {
        let safe = mermaid_id(&d.id);
        shown_ids.insert(d.id.clone());
        writeln!(
            &mut out,
            "    {safe}[\"{} ({} symbols)\"]",
            mermaid_label(&d.name),
            d.node_count
        )?;
    }
    for e in &map.inter_domain_edges {
        if shown_ids.contains(&e.from) && shown_ids.contains(&e.to) {
            writeln!(
                &mut out,
                "    {} -->|{}| {}",
                mermaid_id(&e.from),
                e.count,
                mermaid_id(&e.to)
            )?;
        }
    }
    writeln!(&mut out, "```\n")?;

    if !map.utility_hubs.is_empty() {
        writeln!(&mut out, "## Dampened Utility Hubs (Excluded from Domain Collapse)")?;
        for h in &map.utility_hubs {
            writeln!(&mut out, "- {}", markdown_code(h))?;
        }
        writeln!(&mut out)?;
    }

    if !map.circular_dependencies.is_empty() {
        writeln!(&mut out, "## Circular Dependencies Detected")?;
        for cyc in &map.circular_dependencies {
            writeln!(&mut out, "- {}", markdown_text(&cyc.join(" -> ")))?;
        }
        writeln!(&mut out)?;
    }

    writeln!(&mut out, "## Modules (Top 20)")?;
    for m in mod_map.domains.iter().take(20) {
        writeln!(
            &mut out,
            "### {} ({} · {} symbols · cohesion {:.2})",
            markdown_text(&m.name),
            markdown_code(&m.id),
            m.node_count,
            m.cohesion
        )?;
        if !m.summary.is_empty() {
            writeln!(&mut out, "- {}", markdown_text(&m.summary))?;
        }
        if !m.entry_points.is_empty() {
            writeln!(&mut out, "- Entry points: {}", markdown_text(&m.entry_points.join(", ")))?;
        }
        writeln!(&mut out)?;
    }

    Ok(out)
}

fn mermaid_id(raw: &str) -> String {
    raw.chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect()
}

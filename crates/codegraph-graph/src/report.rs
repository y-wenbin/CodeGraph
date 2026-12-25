use crate::queries::arch_map;
use anyhow::Result;
use codegraph_store::GraphStore;
use std::collections::HashSet;
use std::fmt::Write as _;

/// Generates a bounded, human-readable Markdown + Mermaid architectural report.
/// Every Mermaid diagram is strictly capped at <=20 nodes so it never degrades into a hairball.
pub fn generate_bounded_markdown_report(store: &GraphStore, title: &str) -> Result<String> {
    let map = arch_map(store, "domains", None)?;
    let mod_map = arch_map(store, "modules", None)?;
    let stats = store.stats()?;

    let mut out = String::new();
    writeln!(&mut out, "# Architecture Report — {title}\n")?;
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
    writeln!(
        &mut out,
        "- **Circular File Dependencies**: {}\n",
        map.circular_dependencies.len()
    )?;

    // Bounded Domain Diagram (max 20 nodes)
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
            d.name.replace('"', "'"),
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
            writeln!(&mut out, "- `{h}`")?;
        }
        writeln!(&mut out)?;
    }

    if !map.circular_dependencies.is_empty() {
        writeln!(&mut out, "## Circular Dependencies Detected")?;
        for cyc in &map.circular_dependencies {
            writeln!(&mut out, "- {}", cyc.join(" -> "))?;
        }
        writeln!(&mut out)?;
    }

    writeln!(&mut out, "## Modules (Top 20)")?;
    for m in mod_map.domains.iter().take(20) {
        writeln!(
            &mut out,
            "### {} (`{}` · {} symbols · cohesion {:.2})",
            m.name, m.id, m.node_count, m.cohesion
        )?;
        if !m.summary.is_empty() {
            writeln!(&mut out, "- {}", m.summary)?;
        }
        if !m.entry_points.is_empty() {
            writeln!(&mut out, "- Entry points: {}", m.entry_points.join(", "))?;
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

use cartographer_graph::{
    apply_product_manifest, compute_design_drift, load_config, sync_design_from_file,
    sync_tickets_from_custom_cmd, sync_tickets_from_file,
};
use cartographer_parser::{index_repository, mine_inline_ticket_tags};
use cartographer_store::{EdgeKind, GraphStore, NodeKind};
use std::path::Path;
use std::process::Command;
use tempfile::tempdir;

fn run_git(dir: &Path, args: &[&str]) {
    let out = Command::new("git")
        .args(args)
        .current_dir(dir)
        .output()
        .expect("git failed");
    assert!(
        out.status.success(),
        "git {:?} failed: {}",
        args,
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn phase_p3_backtest_git_diff_hunk_exact_symbol_attribution() {
    let dir = tempdir().unwrap();
    let rp = dir.path();
    run_git(rp, &["init"]);
    run_git(rp, &["config", "user.email", "dev@example.com"]);
    run_git(rp, &["config", "user.name", "Dev"]);

    std::fs::create_dir_all(rp.join("src")).unwrap();
    // Commit 1: initial file with two separate functions
    std::fs::write(
        rp.join("src/billing.py"),
        r#"def compute_tax(subtotal: float) -> float:
    rate = 0.05
    return subtotal * rate


def charge_card(amount: float) -> bool:
    # TODO(OPS-77): add retry backoff
    return amount > 0
"#,
    )
    .unwrap();
    run_git(rp, &["add", "."]);
    run_git(rp, &["commit", "-m", "initial billing module"]);

    // Commit 2: ENG-142 edits only charge_card
    std::fs::write(
        rp.join("src/billing.py"),
        r#"def compute_tax(subtotal: float) -> float:
    rate = 0.05
    return subtotal * rate


def charge_card(amount: float) -> bool:
    # TODO(OPS-77): add retry backoff
    rounded = round(amount, 2)
    return rounded > 0
"#,
    )
    .unwrap();
    run_git(rp, &["add", "."]);
    run_git(rp, &["commit", "-m", "ENG-142 fix rounding in charge_card"]);

    // Commit 3: LARK-88 + #19 edits only compute_tax
    std::fs::write(
        rp.join("src/billing.py"),
        r#"def compute_tax(subtotal: float) -> float:
    rate = 0.08
    return subtotal * rate


def charge_card(amount: float) -> bool:
    # TODO(OPS-77): add retry backoff
    rounded = round(amount, 2)
    return rounded > 0
"#,
    )
    .unwrap();
    run_git(rp, &["add", "."]);
    run_git(rp, &["commit", "-m", "LARK-88 update tax rate (#19)"]);

    let mut store = GraphStore::open(&rp.join(".cartographer/graph.db")).unwrap();
    index_repository(rp, &mut store, true).unwrap();
    let inline_count = mine_inline_ticket_tags(rp, &mut store).unwrap();
    assert!(inline_count >= 1, "inline TODO(OPS-77) should be mined");

    let charge_id = store.locate("charge_card", Some(&NodeKind::Function), 1).unwrap()[0]
        .node
        .id
        .clone();
    let tax_id = store.locate("compute_tax", Some(&NodeKind::Function), 1).unwrap()[0]
        .node
        .id
        .clone();

    let charge_tickets: Vec<String> = store
        .neighbors_out(&charge_id)
        .unwrap()
        .into_iter()
        .filter(|e| e.kind == EdgeKind::TrackedBy)
        .map(|e| e.dst_id)
        .collect();
    let tax_tickets: Vec<String> = store
        .neighbors_out(&tax_id)
        .unwrap()
        .into_iter()
        .filter(|e| e.kind == EdgeKind::TrackedBy)
        .map(|e| e.dst_id)
        .collect();

    eprintln!(
        "[BACKTEST Phase P3 diff-hunks] charge_card={:?} compute_tax={:?}",
        charge_tickets, tax_tickets
    );

    // Exact diff-hunk isolation: charge_card -> ENG-142 + OPS-77 (not LARK-88)
    assert!(charge_tickets.contains(&"ticket::ENG-142".to_string()));
    assert!(charge_tickets.contains(&"ticket::OPS-77".to_string()));
    assert!(!charge_tickets.contains(&"ticket::LARK-88".to_string()));

    // compute_tax -> LARK-88 + GH-19 (not ENG-142)
    assert!(tax_tickets.contains(&"ticket::LARK-88".to_string()));
    assert!(tax_tickets.contains(&"ticket::GH-19".to_string()));
    assert!(!tax_tickets.contains(&"ticket::ENG-142".to_string()));
}

#[test]
fn phase_p3_forward_lark_bitable_json_csv_and_custom_cmd_sync() {
    let dir = tempdir().unwrap();
    let repo = dir.path();
    std::fs::create_dir_all(repo.join(".cartographer")).unwrap();

    // Configure custom Lark Bitable dot-path field mapping in .cartographer/config.yaml
    std::fs::write(
        repo.join(".cartographer/config.yaml"),
        r#"
tickets:
  diff_hunk_commits: 100
  field_mappings:
    lark_bitable:
      id: "fields.Ticket ID"
      title: "fields.Title"
      status: "fields.Status"
      priority: "fields.Priority"
      epic: "fields.Epic"
      url: "fields.Link.link"
      acceptance_criteria: "fields.Acceptance Criteria"
      linked_features: "fields.Features"
    csv_tracker:
      id: "Key"
      title: "Summary"
      status: "State"
      linked_features: "Feature"
"#,
    )
    .unwrap();

    // Lark Bitable nested JSON export
    let lark_json = repo.join(".cartographer/lark_tickets.json");
    std::fs::write(
        &lark_json,
        r#"{
  "code": 0,
  "data": {
    "items": [
      {
        "record_id": "rec1",
        "fields": {
          "Ticket ID": "LARK-88",
          "Title": "Prevent duplicate payment on double click",
          "Status": "In Progress",
          "Priority": "P0",
          "Epic": "Checkout Reliability",
          "Link": { "link": "https://company.larksuite.com/base/app1?record=rec1" },
          "Acceptance Criteria": "Button disables immediately and API enforces idempotency key",
          "Features": "checkout-express"
        }
      }
    ]
  }
}"#,
    )
    .unwrap();

    // Generic CSV export (e.g., Lark Bitable / Notion / Airtable CSV)
    let csv_file = repo.join(".cartographer/notion_export.csv");
    std::fs::write(
        &csv_file,
        "Key,Summary,State,Feature\nNOTION-12,\"Export invoice PDF, multi-currency\",Open,billing-export\n",
    )
    .unwrap();

    let cfg = load_config(repo).unwrap();
    let mut store = GraphStore::open(&repo.join(".cartographer/graph.db")).unwrap();

    let rep_lark = sync_tickets_from_file(
        repo,
        &mut store,
        &lark_json,
        "lark_bitable",
        cfg.tickets.field_mappings.get("lark_bitable"),
    )
    .unwrap();
    assert_eq!(rep_lark.tickets_synced, 1);
    assert_eq!(rep_lark.feature_links_added, 1);

    let rep_csv = sync_tickets_from_file(
        repo,
        &mut store,
        &csv_file,
        "csv",
        cfg.tickets.field_mappings.get("csv_tracker"),
    )
    .unwrap();
    assert_eq!(rep_csv.tickets_synced, 1);

    // Universal `custom_cmd` adapter (cross-platform Unix sh + Windows cmd)
    let custom_out = repo.join(".cartographer/custom_out.json");
    std::fs::write(
        &custom_out,
        r#"[{"id":"CUSTOM-7","title":"Internal ERP sync","status":"open"}]"#,
    )
    .unwrap();
    let custom_cmd = if cfg!(windows) {
        r"type .cartographer\custom_out.json"
    } else {
        "cat .cartographer/custom_out.json"
    };
    let rep_cmd = sync_tickets_from_custom_cmd(repo, &mut store, custom_cmd, "custom", None).unwrap();
    assert_eq!(rep_cmd.tickets_synced, 1);

    // FTS5 locates tickets from all 3 trackers by natural language
    assert!(!store.locate("idempotency key", Some(&NodeKind::Ticket), 5).unwrap().is_empty());
    assert!(!store.locate("multi-currency", Some(&NodeKind::Ticket), 5).unwrap().is_empty());
    assert!(!store.locate("Internal ERP", Some(&NodeKind::Ticket), 5).unwrap().is_empty());
}

#[test]
fn phase_p3_forward_product_manifest_and_design_drift() {
    let dir = tempdir().unwrap();
    let repo = dir.path();
    std::fs::create_dir_all(repo.join("src")).unwrap();
    std::fs::create_dir_all(repo.join(".cartographer")).unwrap();

    std::fs::write(
        repo.join("src/CheckoutPage.tsx"),
        "export function CheckoutPage() { return <button data-testid=\"pay-now-btn\">Pay Now</button>; }\n",
    )
    .unwrap();
    std::fs::write(
        repo.join("src/SettingsPage.tsx"),
        "export function SettingsPage() { return <button>Save</button>; }\n",
    )
    .unwrap();

    std::fs::write(
        repo.join(".cartographer/product.yaml"),
        r#"
version: 1
features:
  - id: checkout-express
    name: Express Checkout
    owner: payments-team
    status: active
    description: One-click checkout experience
    flags: [express_checkout]
    tickets: [LARK-88]
    designs:
      - name: Checkout Framer Prototype
        provider: framer
        url: https://checkout-demo.framer.website/pay
    specs:
      - title: Checkout PRD
        url: docs/checkout-prd.md
    selectors:
      symbols: [CheckoutPage]
"#,
    )
    .unwrap();

    // Design snapshot with a future timestamp (triggers stale implementation drift) + an unimplemented prototype
    let future_ts = cartographer_store::unix_now() + 86_400;
    std::fs::write(
        repo.join(".cartographer/design.json"),
        serde_json::json!({
            "prototypes": [
                {
                    "id": "12:34",
                    "provider": "figma",
                    "name": "Checkout v2 Frame",
                    "url": "https://www.figma.com/design/Demo/App?node-id=12-34",
                    "last_modified_ts": future_ts,
                    "linked_symbols": ["CheckoutPage"]
                },
                {
                    "id": "promo-banner",
                    "provider": "claude_artifact",
                    "name": "Promo Banner Concept",
                    "url": "https://claude.ai/artifacts/promo-1",
                    "last_modified_ts": future_ts,
                    "linked_symbols": []
                }
            ]
        })
        .to_string(),
    )
    .unwrap();

    let mut store = GraphStore::open(&repo.join(".cartographer/graph.db")).unwrap();
    index_repository(repo, &mut store, false).unwrap();
    cartographer_parser::extract_ui_layer(repo, &mut store).unwrap();

    let mf = apply_product_manifest(repo, &mut store).unwrap();
    assert_eq!(mf.features_loaded, 1);
    assert!(mf.manifest_edges_added >= 4);

    let ds = sync_design_from_file(repo, &mut store, &repo.join(".cartographer/design.json")).unwrap();
    assert_eq!(ds.prototypes_synced, 2);
    assert_eq!(ds.links_added, 1);

    let drift = compute_design_drift(&store).unwrap();
    eprintln!("[FORWARD Phase P3 design_drift] {:?}", drift);
    assert_eq!(drift.status, "ok");
    assert_eq!(drift.stale_implementations.len(), 1);
    assert_eq!(drift.stale_implementations[0].prototype_name, "Checkout v2 Frame");
    assert!(drift
        .unimplemented_prototypes
        .iter()
        .any(|p| p.contains("Promo Banner Concept")));
    assert!(drift
        .unlinked_ui_surfaces
        .iter()
        .any(|s| s.contains("SettingsPage")));
}

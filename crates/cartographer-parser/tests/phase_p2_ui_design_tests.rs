use cartographer_parser::{
    extract_design_layer, extract_ui_layer, index_repository, DesignExtractConfig,
};
use cartographer_store::{EdgeKind, GraphStore, NodeKind, Provenance};
use std::path::PathBuf;
use tempfile::tempdir;

/// Asked when the test runs: `env!` names the folder of the build, which is another one after `target` was copied.
fn workspace_root() -> PathBuf {
    PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").unwrap()).join("../..").canonicalize().unwrap()
}

#[test]
fn phase_p2_backtest_dogfood_explorer_ui_and_pure_code_zero_noise() {
    // Dogfood backtest on our own TypeScript React Explorer UI
    let ui_src = workspace_root().join("packages/explorer-ui/src");
    let dir = tempdir().unwrap();
    let mut ui_store = GraphStore::open(&dir.path().join("ui_dogfood.db")).unwrap();
    index_repository(&ui_src, &mut ui_store, false).unwrap();
    let rep = extract_ui_layer(&ui_src, &mut ui_store).unwrap();

    eprintln!(
        "[BACKTEST Phase P2 explorer-ui] surfaces={} elements={} triggers={}",
        rep.ui_surfaces, rep.ui_elements, rep.trigger_edges
    );
    assert!(rep.ui_surfaces >= 2, "expected App + Inspector UI surfaces");
    assert!(rep.ui_elements >= 6, "expected real buttons extracted from explorer-ui");
    assert!(
        rep.trigger_edges >= 4,
        "expected >=4 real button -> handler TRIGGERS edges in explorer-ui, got {}",
        rep.trigger_edges
    );

    // Must find our actual buttons via FTS5
    assert!(!ui_store.locate("Copy test names", Some(&NodeKind::UiElement), 5).unwrap().is_empty());
    assert!(!ui_store.locate("Show on the map", Some(&NodeKind::UiElement), 5).unwrap().is_empty());
    assert!(!ui_store.locate("Pin note", Some(&NodeKind::UiElement), 5).unwrap().is_empty());

    // Pure-code backtest on fixtures/polyglot/rust: must create zero UI or Prototype noise
    let rust_fixture = workspace_root().join("fixtures/polyglot/rust");
    let mut pure_store = GraphStore::open(&dir.path().join("rust_p2.db")).unwrap();
    index_repository(&rust_fixture, &mut pure_store, false).unwrap();
    let pure_ui = extract_ui_layer(&rust_fixture, &mut pure_store).unwrap();
    let pure_des =
        extract_design_layer(&rust_fixture, &mut pure_store, &DesignExtractConfig::default())
            .unwrap();
    assert_eq!(pure_ui.ui_surfaces, 0);
    assert_eq!(pure_ui.ui_elements, 0);
    assert_eq!(pure_des.prototypes_found, 0);
    assert_eq!(pure_des.design_components_found, 0);
}

#[test]
fn phase_p2_forward_multi_provider_tier_adaptive_prototypes_and_ui_triggers() {
    let dir = tempdir().unwrap();
    let repo = dir.path().join("product_app");
    std::fs::create_dir_all(repo.join("web")).unwrap();
    std::fs::create_dir_all(repo.join("prototypes")).unwrap();
    std::fs::create_dir_all(repo.join("tests")).unwrap();

    // React TSX checkout screen with Framer URL comment, feature flag, button + handler
    std::fs::write(
        repo.join("web/CheckoutPage.tsx"),
        r#"
// Framer: https://checkout-demo.framer.website/pay
// Figma Free: https://www.figma.com/design/FreeKey99/Shop?node-id=4-20
export function handlePay(amount: number) {
  return axios.post("/api/orders", { amount });
}

export function CheckoutPage() {
  const express = useFeatureFlag("express_checkout");
  return (
    <main>
      <button data-testid="pay-now-btn" aria-label="Pay Now" onClick={() => handlePay(2500)}>
        Pay Now
      </button>
    </main>
  );
}
"#,
    )
    .unwrap();

    // Paid-tier Figma Code Connect file
    std::fs::write(
        repo.join("web/CheckoutPage.figma.tsx"),
        r#"
import figma from "@figma/code-connect";
import { CheckoutPage } from "./CheckoutPage";
figma.connect(CheckoutPage, "https://www.figma.com/design/PaidKey12/Shop?node-id=12-34", {});
"#,
    )
    .unwrap();

    // Local Claude Artifact HTML prototype
    std::fs::write(
        repo.join("prototypes/checkout.artifact.html"),
        r#"
<!doctype html>
<html>
  <head><title>Express Checkout Claude Artifact</title></head>
  <body>
    <button data-testid="pay-now-btn">Pay Now</button>
  </body>
</html>
"#,
    )
    .unwrap();

    // Playwright E2E test targeting the button's data-testid
    std::fs::write(
        repo.join("tests/checkout.spec.ts"),
        r#"
export async function testExpressCheckout(page: any) {
  await page.getByTestId("pay-now-btn").click();
}
"#,
    )
    .unwrap();

    let mut store = GraphStore::open(&dir.path().join("prod.db")).unwrap();
    index_repository(&repo, &mut store, false).unwrap();
    let ui_rep = extract_ui_layer(&repo, &mut store).unwrap();
    let des_rep =
        extract_design_layer(&repo, &mut store, &DesignExtractConfig::default()).unwrap();

    eprintln!(
        "[FORWARD Phase P2] ui={:?} design={:?}",
        ui_rep, des_rep
    );

    assert_eq!(ui_rep.ui_elements, 1);
    assert!(ui_rep.trigger_edges >= 1, "Pay Now button must TRIGGER handlePay");
    assert_eq!(ui_rep.e2e_links, 1, "Playwright test must link via VERIFIED_BY_E2E");
    assert_eq!(ui_rep.feature_flags, 1, "express_checkout feature flag must be extracted");

    // Must detect all 3 design providers: claude_artifact, figma, framer
    assert!(des_rep.active_providers.contains(&"claude_artifact".to_string()));
    assert!(des_rep.active_providers.contains(&"framer".to_string()));
    assert!(des_rep.active_providers.contains(&"figma".to_string()));
    assert!(des_rep.active_tiers.contains(&"figma_code_connect".to_string()));
    assert!(des_rep.active_tiers.contains(&"local_prototype_artifacts".to_string()));

    let edges = store.list_edges().unwrap();
    assert!(edges.iter().any(|e| e.kind == EdgeKind::Triggers && e.dst_id.contains("handlePay")));
    assert!(edges.iter().any(|e| e.kind == EdgeKind::VerifiedByE2e));
    assert!(edges.iter().any(|e| e.kind == EdgeKind::GatedBy && e.dst_id == "flag::express_checkout"));
    assert!(edges.iter().any(|e| e.kind == EdgeKind::DesignedIn && e.provenance == Provenance::DesignSync));

    // Tier-Adaptive Graceful Degradation Test:
    // Remove paid Figma Code Connect file -> tool must degrade cleanly to Free URL + Framer + Claude Artifact
    std::fs::remove_file(repo.join("web/CheckoutPage.figma.tsx")).unwrap();
    index_repository(&repo, &mut store, false).unwrap();
    extract_ui_layer(&repo, &mut store).unwrap();
    let free_rep =
        extract_design_layer(&repo, &mut store, &DesignExtractConfig::default()).unwrap();
    assert!(!free_rep.active_tiers.contains(&"figma_code_connect".to_string()));
    assert!(free_rep.active_providers.contains(&"figma".to_string())); // Free URL still works!
    assert!(free_rep.active_providers.contains(&"framer".to_string()));
    assert!(free_rep.active_providers.contains(&"claude_artifact".to_string()));
}

/// What only changes the state of a component says nothing about what an element is for, whatever its name is.
#[test]
fn the_setters_of_state_are_no_handlers() {
    let dir = tempdir().unwrap();
    std::fs::write(
        dir.path().join("Form.tsx"),
        r#"
import { useState } from 'react';
export function setNoteText(text: string) { return fetch('/notes', { method: 'POST', body: text }); }
export function Form() {
  const [name, setName] = useState('');
  const [open, setOpen] = React.useState<boolean>(false);
  return (
    <main>
      <input value={name} onChange={(e) => setName(String(e.target.value))} />
      <button onClick={() => setOpen(!open)}>More</button>
      <button onClick={() => setNoteText(name).then(done)}>Save</button>
    </main>
  );
}
"#,
    )
    .unwrap();
    std::fs::write(dir.path().join("store.ts"), "export function setOpen() {}\nexport class Task {\n  then() {}\n}\n").unwrap();
    let mut store = GraphStore::open_in_memory().unwrap();
    index_repository(dir.path(), &mut store, false).unwrap();
    extract_ui_layer(dir.path(), &mut store).unwrap();

    let mut elements: Vec<String> = store.list_nodes_by_kind(&NodeKind::UiElement).unwrap().into_iter().map(|n| n.name).collect();
    elements.sort();
    assert_eq!(elements, ["More", "Save"]);
    let triggers = store.list_edges().unwrap().into_iter().filter(|e| e.kind == EdgeKind::Triggers);
    let targets: Vec<String> = triggers.map(|e| e.dst_id).collect();
    assert_eq!(targets, ["function::Form.tsx::setNoteText"]);
}

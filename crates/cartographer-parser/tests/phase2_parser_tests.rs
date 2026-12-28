use cartographer_parser::extract::parse_source_file;
use cartographer_parser::lang::Language;
use cartographer_parser::{index_repository, sync_dirty_files};
use cartographer_store::{EdgeKind, GraphStore, NodeKind, Provenance};
use std::path::{Path, PathBuf};
use std::process::Command;
use tempfile::tempdir;

/// Asked when the test runs: `env!` names the folder of the build, which is another one after `target` was copied.
fn workspace_root() -> PathBuf {
    PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").unwrap()).join("../..").canonicalize().unwrap()
}

#[test]
fn phase2_backtest_self_dogfood_cartographer_rust_workspace() {
    let crates_dir = workspace_root().join("crates");
    let dir = tempdir().unwrap();
    let mut store = GraphStore::open(&dir.path().join("cartographer_self.db")).unwrap();

    let report = index_repository(&crates_dir, &mut store, false).unwrap();
    let stats = store.stats().unwrap();

    eprintln!(
        "[BACKTEST self-dogfood crates/] files={} nodes={} edges={} elapsed={}ms by_edge={:?} by_prov={:?}",
        report.files_scanned,
        stats.nodes,
        stats.edges,
        report.elapsed_ms,
        stats.by_edge_kind,
        stats.by_provenance
    );

    assert!(
        report.files_scanned >= 20,
        "expected >=20 Rust files in crates/, got {}",
        report.files_scanned
    );
    assert!(
        stats.nodes >= 250,
        "expected >=250 nodes in crates/, got {}",
        stats.nodes
    );
    assert!(
        stats.edges >= 400,
        "expected >=400 edges in crates/, got {}",
        stats.edges
    );

    // Verify rich AST call and import edges across crates
    let edges = store.list_edges().unwrap();
    let calls_count = edges.iter().filter(|e| e.kind == EdgeKind::Calls).count();
    let imports_count = edges.iter().filter(|e| e.kind == EdgeKind::Imports).count();
    assert!(
        calls_count >= 100,
        "expected >=100 CALLS edges in crates/, got {calls_count}"
    );
    assert!(
        imports_count >= 20,
        "expected >=20 IMPORTS edges in crates/, got {imports_count}"
    );
}

/// In the fixtures, so that the names in our own source are free to change
#[test]
fn symbols_are_found_by_name_in_every_kind_of_source() {
    let mut store = GraphStore::open_in_memory().unwrap();
    index_repository(&workspace_root().join("fixtures/polyglot"), &mut store, false).unwrap();
    for name in ["evaluate_rank", "CheckoutService", "registerRoutes", "UsTaxCalculator", "authenticate_user", "vec2_dot"] {
        let hits = store.locate(name, None, 10).unwrap();
        assert!(hits.iter().any(|h| h.node.name == name), "{name}");
    }
}

#[test]
fn phase2_backtest_explorer_ui_and_git_commit_replay() {
    // Real-world TypeScript/React codebase dogfood backtest on packages/explorer-ui/src
    let ui_src = workspace_root().join("packages/explorer-ui/src");
    let dir = tempdir().unwrap();
    let mut store = GraphStore::open(&dir.path().join("ui_self.db")).unwrap();
    let rep = index_repository(&ui_src, &mut store, false).unwrap();
    eprintln!(
        "[BACKTEST explorer-ui/src] files={} nodes={} edges={} elapsed={}ms",
        rep.files_scanned, rep.nodes_total, rep.edges_total, rep.elapsed_ms
    );
    assert!(rep.files_scanned >= 4);
    assert!(rep.nodes_total >= 30);
    assert!(rep.edges_total >= 30);

    // Historical git commit replay backtest for CO_CHANGES_WITH + graph_diff
    let repo_dir = tempdir().unwrap();
    let rp = repo_dir.path();
    run_git(rp, &["init"]);
    run_git(rp, &["config", "user.email", "test@example.com"]);
    run_git(rp, &["config", "user.name", "Tester"]);

    std::fs::create_dir_all(rp.join("src")).unwrap();
    for i in 1..=4 {
        std::fs::write(
            rp.join("src/billing.py"),
            format!("def charge_{i}(amt):\n    return amt * {i}\n"),
        )
        .unwrap();
        std::fs::write(
            rp.join("src/ledger.py"),
            format!("from src.billing import charge_{i}\ndef record_{i}(x):\n    return charge_{i}(x)\n"),
        )
        .unwrap();
        run_git(rp, &["add", "."]);
        run_git(rp, &["commit", "-m", &format!("commit {i}")]);
    }

    let mut git_store = GraphStore::open(&rp.join(".cartographer/graph.db")).unwrap();
    let git_rep = index_repository(rp, &mut git_store, true).unwrap();
    assert!(
        git_rep.git_co_change_edges >= 2,
        "expected >=2 CO_CHANGES_WITH edges from 4 co-changed commits, got {}",
        git_rep.git_co_change_edges
    );
    git_store.save_snapshot("commit4", &git_rep.git_head).unwrap();

    // Commit 5 introduces a new helper and calls it -> verify graph_diff catches the new edge
    std::fs::write(
        rp.join("src/audit.py"),
        "def write_audit(msg):\n    return msg\n",
    )
    .unwrap();
    std::fs::write(
        rp.join("src/ledger.py"),
        "from src.billing import charge_4\nfrom src.audit import write_audit\ndef record_4(x):\n    write_audit('ok')\n    return charge_4(x)\n",
    )
    .unwrap();
    run_git(rp, &["add", "."]);
    run_git(rp, &["commit", "-m", "commit 5 add audit"]);

    let rep5 = index_repository(rp, &mut git_store, true).unwrap();
    assert!(rep5.files_indexed >= 2);
    let diff = git_store.diff_snapshot_against_current("commit4").unwrap();
    assert!(
        diff.added_edges
            .iter()
            .any(|e| e.dst_id.contains("write_audit") || e.dst_id.contains("audit.py")),
        "graph_diff should detect newly added audit edge: {:?}",
        diff.added_edges
    );
}

#[test]
fn phase2_forward_all_ten_languages_polyglot_suite() {
    let poly_root = workspace_root().join("fixtures/polyglot");
    struct LangExpect {
        folder: &'static str,
        must_find_symbol: &'static str,
        expect_heritage: bool,
        expect_imports: bool,
        expect_tests_edge: bool,
    }

    let cases = [
        LangExpect { folder: "ts", must_find_symbol: "CheckoutService", expect_heritage: true, expect_imports: true, expect_tests_edge: true },
        LangExpect { folder: "js", must_find_symbol: "InvoiceBuilder", expect_heritage: false, expect_imports: true, expect_tests_edge: true },
        LangExpect { folder: "java", must_find_symbol: "UsTaxCalculator", expect_heritage: true, expect_imports: true, expect_tests_edge: true },
        LangExpect { folder: "python", must_find_symbol: "UserRepository", expect_heritage: true, expect_imports: true, expect_tests_edge: true },
        LangExpect { folder: "go", must_find_symbol: "LookupSession", expect_heritage: false, expect_imports: true, expect_tests_edge: true },
        LangExpect { folder: "rust", must_find_symbol: "LengthScorer", expect_heritage: true, expect_imports: true, expect_tests_edge: true },
        LangExpect { folder: "r", must_find_symbol: "normalize_vector", expect_heritage: false, expect_imports: true, expect_tests_edge: true },
        LangExpect { folder: "cpp", must_find_symbol: "CanvasRenderer", expect_heritage: true, expect_imports: true, expect_tests_edge: true },
        LangExpect { folder: "c", must_find_symbol: "vec2_dot", expect_heritage: false, expect_imports: true, expect_tests_edge: true },
        LangExpect { folder: "csharp", must_find_symbol: "FulfillmentHandler", expect_heritage: true, expect_imports: true, expect_tests_edge: true },
    ];

    for c in cases {
        let dir = tempdir().unwrap();
        let mut store = GraphStore::open(&dir.path().join(format!("{}.db", c.folder))).unwrap();
        let report = index_repository(&poly_root.join(c.folder), &mut store, false).unwrap();
        let edges = store.list_edges().unwrap();

        let imports = edges.iter().filter(|e| e.kind == EdgeKind::Imports).count();
        let calls = edges.iter().filter(|e| e.kind == EdgeKind::Calls).count();
        let heritage = edges
            .iter()
            .filter(|e| matches!(e.kind, EdgeKind::Extends | EdgeKind::Implements))
            .count();
        let tests_edges = edges.iter().filter(|e| e.kind == EdgeKind::Tests).count();

        eprintln!(
            "[FORWARD {:<6}] files={} nodes={} edges={} imports={} calls={} heritage={} tests={}",
            c.folder, report.files_scanned, report.nodes_total, report.edges_total, imports, calls, heritage, tests_edges
        );

        let hits = store.locate(c.must_find_symbol, None, 5).unwrap();
        assert!(
            hits.iter().any(|h| h.node.name == c.must_find_symbol),
            "[{}] failed to locate {}",
            c.folder,
            c.must_find_symbol
        );
        assert!(calls >= 1, "[{}] expected >=1 CALLS edge", c.folder);
        if c.expect_imports {
            assert!(imports >= 1, "[{}] expected >=1 IMPORTS edge", c.folder);
        }
        if c.expect_heritage {
            assert!(
                heritage >= 1,
                "[{}] expected >=1 EXTENDS/IMPLEMENTS edge",
                c.folder
            );
        }
        if c.expect_tests_edge {
            assert!(
                tests_edges >= 1,
                "[{}] expected >=1 TESTS edge linking test -> prod symbol",
                c.folder
            );
        }
    }
}

#[test]
fn phase2_forward_live_mutation_zero_staleness() {
    let dir = tempdir().unwrap();
    let repo = dir.path().join("repo");
    std::fs::create_dir_all(repo.join("src")).unwrap();
    std::fs::write(
        repo.join("src/math.ts"),
        "export function addNums(a: number, b: number) { return a + b; }\n",
    )
    .unwrap();
    std::fs::write(
        repo.join("src/app.ts"),
        "import { addNums } from './math';\nexport function run() { return addNums(1, 2); }\n",
    )
    .unwrap();

    let mut store = GraphStore::open(&dir.path().join("graph.db")).unwrap();
    let r1 = index_repository(&repo, &mut store, false).unwrap();
    assert_eq!(r1.files_indexed, 2);
    assert!(!store.locate("addNums", None, 5).unwrap().is_empty());

    // Re-running with zero edits must skip all files from cache
    let r_noop = sync_dirty_files(&repo, &mut store).unwrap();
    assert_eq!(r_noop.files_indexed, 0);
    assert_eq!(r_noop.files_skipped_cached, 2);

    // Mutation 1: Edit math.ts (rename addNums -> sumNums) and app.ts
    std::fs::write(
        repo.join("src/math.ts"),
        "export function sumNums(a: number, b: number) { return a + b; }\n",
    )
    .unwrap();
    std::fs::write(
        repo.join("src/app.ts"),
        "import { sumNums } from './math';\nexport function run() { return sumNums(1, 2); }\n",
    )
    .unwrap();
    // Mutation 2: Add new file extra.ts
    std::fs::write(
        repo.join("src/extra.ts"),
        "export function bonusHelper() { return 42; }\n",
    )
    .unwrap();

    let r2 = sync_dirty_files(&repo, &mut store).unwrap();
    assert!(r2.files_indexed >= 2);
    assert!(r2.elapsed_ms < 500, "incremental sync should be very fast");
    assert!(store.locate("addNums", None, 5).unwrap().is_empty());
    assert!(!store.locate("sumNums", None, 5).unwrap().is_empty());
    assert!(!store.locate("bonusHelper", None, 5).unwrap().is_empty());

    // Mutation 3: Delete extra.ts -> zero stale nodes/edges left
    std::fs::remove_file(repo.join("src/extra.ts")).unwrap();
    let r3 = sync_dirty_files(&repo, &mut store).unwrap();
    assert_eq!(r3.files_deleted, 1);
    assert!(store.locate("bonusHelper", None, 5).unwrap().is_empty());

    // Verify provenance is AST_EXTRACTED
    let edges = store.list_edges().unwrap();
    assert!(edges.iter().any(|e| {
        e.kind == EdgeKind::Calls && e.provenance == Provenance::AstExtracted && e.dst_id.contains("sumNums")
    }));
    let nodes = store.list_nodes().unwrap();
    assert!(nodes.iter().any(|n| n.kind == NodeKind::Function && n.name == "sumNums"));
}

#[test]
fn phase2_regression_parent_gitignore_does_not_hide_child_repo_files() {
    let dir = tempdir().unwrap();
    // Parent directory has a `.gitignore` that ignores everything (`*`)
    std::fs::write(dir.path().join(".gitignore"), "*\n").unwrap();
    let child = dir.path().join("child_repo");
    std::fs::create_dir_all(child.join("src")).unwrap();
    std::fs::write(
        child.join("src/app.py"),
        "def hello():\n    return 'world'\n",
    )
    .unwrap();
    // Child's own `.gitignore` SHOULD still be respected
    std::fs::write(child.join(".gitignore"), "ignored.py\n").unwrap();
    std::fs::write(child.join("ignored.py"), "def secret(): pass\n").unwrap();

    let mut store = GraphStore::open_in_memory().unwrap();
    let rep = index_repository(&child, &mut store, false).unwrap();
    assert_eq!(rep.files_scanned, 1, "parent .gitignore must not hide child files");
    assert!(!store.locate("hello", None, 5).unwrap().is_empty());
    assert!(store.locate("secret", None, 5).unwrap().is_empty());
}

#[test]
fn phase2_forward_extended_six_languages_swift_matlab_ruby_kotlin_php_rattle() {
    let dir = tempdir().unwrap();
    let root = dir.path();

    // Swift (protocol, struct, class implementing protocol, function, test)
    std::fs::create_dir_all(root.join("swift")).unwrap();
    std::fs::write(
        root.join("swift/Pricer.swift"),
        r#"import Foundation

public protocol DiscountPolicy {
    func applyDiscount(cents: Int) -> Int
}

public struct LoyaltyPolicy: DiscountPolicy {
    public func applyDiscount(cents: Int) -> Int {
        return cents - 50
    }
}

public func computeSwiftTotal(policy: LoyaltyPolicy, cents: Int) -> Int {
    return policy.applyDiscount(cents: cents)
}
"#,
    )
    .unwrap();
    std::fs::write(
        root.join("swift/PricerTests.swift"),
        r#"import Pricer

func testSwiftPricing() {
    let p = LoyaltyPolicy()
    _ = computeSwiftTotal(policy: p, cents: 500)
}
"#,
    )
    .unwrap();

    // MATLAB (classdef with superclass, methods, standalone function, call)
    std::fs::create_dir_all(root.join("matlab")).unwrap();
    std::fs::write(
        root.join("matlab/BaseFilter.m"),
        r#"% Base signal filter
classdef BaseFilter
    methods
        function y = normalizeSignal(obj, x)
            y = x / max(abs(x));
        end
    end
end
"#,
    )
    .unwrap();
    std::fs::write(
        root.join("matlab/KalmanFilter.m"),
        r#"classdef KalmanFilter < BaseFilter
    methods
        function out = runKalmanStep(obj, raw)
            out = normalizeSignal(obj, raw);
        end
    end
end
"#,
    )
    .unwrap();

    // Ruby (module, class inheritance, include mixin, require_relative, call, spec)
    std::fs::create_dir_all(root.join("ruby")).unwrap();
    std::fs::write(
        root.join("ruby/auditable.rb"),
        r#"module Auditable
  def record_audit_event(action)
    action
  end
end
"#,
    )
    .unwrap();
    std::fs::write(
        root.join("ruby/ledger.rb"),
        r#"require_relative 'auditable'

class BaseLedger
  def base_balance
    100
  end
end

class PaymentLedger < BaseLedger
  include Auditable

  def settle_invoice(amount)
    record_audit_event(amount)
    base_balance
  end
end
"#,
    )
    .unwrap();
    std::fs::write(
        root.join("ruby/ledger_spec.rb"),
        r#"require_relative 'ledger'

def test_ruby_ledger
  l = PaymentLedger.new
  l.settle_invoice(25)
end
"#,
    )
    .unwrap();

    // Kotlin (interface, class implementing interface, method, call, test)
    std::fs::create_dir_all(root.join("kotlin")).unwrap();
    std::fs::write(
        root.join("kotlin/Notifier.kt"),
        r#"package com.demo

interface AlertChannel {
    fun deliverAlert(msg: String): Boolean
}

class SlackChannel : AlertChannel {
    override fun deliverAlert(msg: String): Boolean {
        return msg.isNotEmpty()
    }
}
"#,
    )
    .unwrap();
    std::fs::write(
        root.join("kotlin/AlertService.kt"),
        r#"package com.demo

import com.demo.Notifier

class AlertService {
    fun dispatchIncident(ch: SlackChannel, msg: String): Boolean {
        return ch.deliverAlert(msg)
    }
}
"#,
    )
    .unwrap();
    std::fs::write(
        root.join("kotlin/AlertServiceTest.kt"),
        r#"package com.demo

import com.demo.AlertService

class AlertServiceTest {
    @Test
    fun verifyDispatch() {
        val svc = AlertService()
        svc.dispatchIncident(SlackChannel(), "down")
    }
}
"#,
    )
    .unwrap();

    // PHP (namespace, interface, trait, class extending & implementing, method calls, test)
    std::fs::create_dir_all(root.join("php")).unwrap();
    std::fs::write(
        root.join("php/Gateway.php"),
        r#"<?php
namespace App\Payments;

interface PaymentGateway {
    public function chargeCard(int $cents): bool;
}

class BaseGateway {
    public function logCharge(int $cents): void {}
}

class StripeGateway extends BaseGateway implements PaymentGateway {
    public function chargeCard(int $cents): bool {
        $this->logCharge($cents);
        return $cents > 0;
    }
}
"#,
    )
    .unwrap();
    std::fs::write(
        root.join("php/GatewayTest.php"),
        r#"<?php
use App\Payments\Gateway;

class GatewayTest {
    public function testChargeCard(): void {
        $gw = new StripeGateway();
        $gw->chargeCard(100);
    }
}
"#,
    )
    .unwrap();

    // Rattle (`.rt` — dependently typed Rust-styled language with requires/ensures/ghost)
    std::fs::create_dir_all(root.join("rattle")).unwrap();
    std::fs::write(
        root.join("rattle/block.rt"),
        r#"pub trait Weigh {
    fn weigh(&self) -> u8;
}

#[derive(Drop)]
pub struct Blocks<'a> {
    input: &'a [u8],
    from: usize,
    ghost room: { count <= length tokens },
}

impl Weigh for Blocks<'_> {
    fn weigh(&self) -> u8 {
        1
    }
}

#[total]
pub fn write_block(x: u8, y: u8) -> u8
requires { x <= 250 }
ensures { result >= x }
{
    if x < y { y } else { x }
}
"#,
    )
    .unwrap();
    std::fs::write(
        root.join("rattle/encoder.rt"),
        r#"mod block;
use block::write_block;

#[total]
pub fn encode_frame(a: u8, b: u8) -> u8
requires { a <= 250 }
ensures { result >= a }
{
    write_block(a, b)
}

#[cfg(test)]
mod tests {
    use super::encode_frame;

    #[test]
    fn verify_rattle_frame() {
        let _ = encode_frame(4, 9);
    }
}
"#,
    )
    .unwrap();

    let mut store = GraphStore::open_in_memory().unwrap();
    let rep = index_repository(root, &mut store, false).unwrap();
    assert_eq!(rep.files_indexed, 14, "all 14 files across 6 new languages must be indexed");

    let files = store.list_files().unwrap();
    let langs: std::collections::HashSet<&str> = files.iter().map(|f| f.lang.as_str()).collect();
    for expected in ["swift", "matlab", "ruby", "kotlin", "php", "rattle"] {
        assert!(langs.contains(expected), "missing language `{expected}` in {langs:?}");
    }

    let nodes = store.list_nodes().unwrap();
    let edges = store.list_edges().unwrap();

    // Verify symbols extracted per language
    for expected_sym in [
        "DiscountPolicy",
        "LoyaltyPolicy",
        "computeSwiftTotal",
        "BaseFilter",
        "KalmanFilter",
        "runKalmanStep",
        "Auditable",
        "PaymentLedger",
        "settle_invoice",
        "AlertChannel",
        "SlackChannel",
        "dispatchIncident",
        "PaymentGateway",
        "StripeGateway",
        "chargeCard",
        "Weigh",
        "Blocks",
        "write_block",
        "encode_frame",
    ] {
        assert!(
            nodes.iter().any(|n| n.name == expected_sym),
            "missing extracted symbol `{expected_sym}`"
        );
    }

    // Verify Rattle contract preservation in docstring
    let write_block_node = nodes
        .iter()
        .find(|n| n.name == "write_block")
        .expect("write_block node missing");
    assert!(
        write_block_node.docstring.contains("requires") && write_block_node.docstring.contains("ensures"),
        "expected Rattle contracts in docstring, got `{}`",
        write_block_node.docstring
    );

    // Verify cross-file edges across the new languages
    let has_edge = |kind: EdgeKind, src_sub: &str, dst_sub: &str| {
        edges
            .iter()
            .any(|e| e.kind == kind && e.src_id.contains(src_sub) && e.dst_id.contains(dst_sub))
    };

    assert!(has_edge(EdgeKind::Implements, "LoyaltyPolicy", "DiscountPolicy"), "Swift IMPLEMENTS missing");
    assert!(has_edge(EdgeKind::Tests, "testSwiftPricing", "computeSwiftTotal"), "Swift TESTS missing");

    assert!(has_edge(EdgeKind::Extends, "KalmanFilter", "BaseFilter"), "MATLAB EXTENDS missing");
    assert!(has_edge(EdgeKind::Calls, "runKalmanStep", "normalizeSignal"), "MATLAB CALLS missing");

    assert!(has_edge(EdgeKind::Imports, "ledger.rb", "auditable.rb"), "Ruby IMPORTS missing");
    assert!(has_edge(EdgeKind::Extends, "PaymentLedger", "BaseLedger"), "Ruby EXTENDS missing");
    assert!(has_edge(EdgeKind::Implements, "PaymentLedger", "Auditable"), "Ruby IMPLEMENTS missing");
    assert!(has_edge(EdgeKind::Tests, "test_ruby_ledger", "settle_invoice"), "Ruby TESTS missing");

    assert!(has_edge(EdgeKind::Implements, "SlackChannel", "AlertChannel"), "Kotlin IMPLEMENTS missing");
    assert!(has_edge(EdgeKind::Calls, "dispatchIncident", "deliverAlert"), "Kotlin CALLS missing");
    assert!(has_edge(EdgeKind::Tests, "verifyDispatch", "dispatchIncident"), "Kotlin TESTS missing");

    assert!(has_edge(EdgeKind::Extends, "StripeGateway", "BaseGateway"), "PHP EXTENDS missing");
    assert!(has_edge(EdgeKind::Implements, "StripeGateway", "PaymentGateway"), "PHP IMPLEMENTS missing");
    assert!(has_edge(EdgeKind::Calls, "chargeCard", "logCharge"), "PHP CALLS missing");
    assert!(has_edge(EdgeKind::Tests, "testChargeCard", "chargeCard"), "PHP TESTS missing");

    assert!(has_edge(EdgeKind::Imports, "encoder.rt", "block.rt"), "Rattle IMPORTS missing");
    assert!(has_edge(EdgeKind::Implements, "Blocks", "Weigh"), "Rattle IMPLEMENTS missing");
    assert!(has_edge(EdgeKind::Calls, "encode_frame", "write_block"), "Rattle CALLS missing");
    assert!(has_edge(EdgeKind::Tests, "verify_rattle_frame", "encode_frame"), "Rattle TESTS missing");
}

fn run_git(dir: &Path, args: &[&str]) {
    let status = Command::new("git")
        .args(args)
        .current_dir(dir)
        .output()
        .expect("git command failed");
    assert!(
        status.status.success(),
        "git {:?} failed: {}",
        args,
        String::from_utf8_lossy(&status.stderr)
    );
}

#[test]
fn a_comment_above_a_declaration_documents_it() {
    for (path, source, documented) in [
        ("a.ts", "/** doc */\nexport class A {}\n", "A"),
        ("a.ts", "/** doc */\nexport function a() {}\n", "a"),
        ("a.ts", "/** doc */\nexport default function a() {}\n", "a"),
        ("a.ts", "/** doc */\nexport const a = () => 1;\n", "a"),
        ("a.ts", "/** doc */\n@Injectable()\nexport class A {}\n", "A"),
        ("a.ts", "/** doc */\n@Injectable() class A {}\n", "A"),
        ("a.ts", "class A {\n  /** doc */\n  @Input()\n  a() {}\n}\n", "a"),
        ("a.py", "# doc\n@cached\ndef a():\n    pass\n", "a"),
        ("a.py", "class A:\n    # doc\n    @property\n    def a(self):\n        pass\n", "a"),
        ("a.rs", "/// doc\n#[derive(Debug)]\n#[repr(C)]\npub struct A;\n", "A"),
        ("A.java", "/** doc */\n@Service\npublic class A {}\n", "A"),
        ("a.go", "package a\n\n// doc\ntype A struct{}\n", "A"),
        ("a.rb", "class A\n  # doc\n  def a\n  end\nend\n", "a"),
        ("a.cpp", "/// doc\ntemplate <class T>\nclass A {};\n", "A"),
    ] {
        let parsed = parse_source_file(path, Language::from_path(Path::new(path)).unwrap(), source, 0).unwrap();
        let found = |name: &str| parsed.nodes.iter().find(|n| n.name == name && n.kind != NodeKind::File).unwrap();
        assert_eq!(found(documented).docstring, "doc", "{source}");
    }
}

#[test]
fn a_comment_about_something_else_documents_nothing() {
    for (path, source) in [
        ("a.ts", "start(); // doc\nexport function a() {}\n"),
        ("a.ts", "/** doc */\nstart();\nexport function a() {}\n"),
        ("a.ts", "/** doc */\nexport const b = 1, a = () => 1;\n"),
        ("a.py", "class A:  # doc\n    def a(self):\n        pass\n"),
        ("a.rb", "class A # doc\n  def a\n  end\nend\n"),
    ] {
        let parsed = parse_source_file(path, Language::from_path(Path::new(path)).unwrap(), source, 0).unwrap();
        let a = parsed.nodes.iter().find(|n| n.name == "a").unwrap();
        assert_eq!(a.docstring, "", "{source}");
    }
}

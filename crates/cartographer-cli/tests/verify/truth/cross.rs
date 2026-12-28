use crate::truth::*;

#[test]
fn a_name_in_every_language_stays_in_its_own() {
    let files: Files = &[
        ("a/m.py", "def tally(): pass\n\n\ndef run():\n    tally()  # @@ tally => ::tally\n"),
        ("a/m.ts", "export function tally() {}\nexport function run() {\n  tally(); // @@ tally => ::tally\n}\n"),
        ("a/m.go", "package m\n\nfunc tally() {}\n\nfunc run() {\n\ttally() // @@ tally => ::tally\n}\n"),
        ("a/m.rs", "fn tally() {}\nfn run() {\n    tally(); // @@ tally => ::tally\n}\n"),
        ("a/m.rb", "def tally; end\n\ndef run\n  tally() # @@ tally => ::tally\nend\n"),
        ("a/m.php", "<?php\nfunction tally() {}\nfunction run() {\n  tally(); // @@ tally => ::tally\n}\n"),
        ("a/m.c", "void tally(void) {}\nvoid run(void) {\n  tally(); // @@ tally => ::tally\n}\n"),
        ("a/m.swift", "func tally() {}\n\nfunc run() {\n    tally() // @@ tally => ::tally\n}\n"),
        ("a/m.kt", "fun tally() {}\n\nfun run() {\n    tally() // @@ tally => ::tally\n}\n"),
        ("a/m.R", "tally <- function() 1\nrun <- function() {\n  tally() # @@ tally => ::tally\n}\n"),
    ];
    check(files);
    let store = index(files);
    for e in store.list_edges().unwrap().iter().filter(|e| is_link(e)) {
        assert_eq!(file_of(&e.src_id), file_of(&e.dst_id), "{e:?}");
    }
}

#[test]
fn a_caller_without_its_own_does_not_borrow_from_another_language() {
    for (caller, text) in [
        ("b.py", "def run():\n    tally()  # @@ tally -> -\n"),
        ("b.go", "package b\nfunc run() {\n\ttally() // @@ tally -> -\n}\n"),
        ("b.rs", "fn run() {\n    tally(); // @@ tally -> -\n}\n"),
        ("b.rb", "def run\n  tally() # @@ tally -> -\nend\n"),
        ("b.java", "class B {\n  void run() {\n    tally(); // @@ tally -> -\n  }\n}\n"),
        ("b.cs", "class B {\n  void Run() {\n    tally(); // @@ tally -> -\n  }\n}\n"),
        ("b.php", "<?php\nfunction run() {\n  tally(); // @@ tally -> -\n}\n"),
    ] {
        let files: Files = &[("a.ts", "export function tally() {}\n"), (caller, text)];
        check(files);
        let store = index(files);
        let reasons = rows(&store, "SELECT reason FROM unresolved_calls");
        assert_eq!(reasons.into_iter().collect::<Vec<_>>(), ["cross_language"], "{caller}");
    }
}

#[test]
fn an_import_does_not_cross_languages() {
    assert_eq!(certain_imports(&[("cart.py", "x = 1\n"), ("b.ts", "import { x } from './cart';\n")]), [""; 0]);
    assert_eq!(certain_imports(&[("cart.ts", "export const x = 1;\n"), ("b.py", "import cart\n")]), [""; 0]);
}

/// Every link and every unresolved call has to have a reason that an agent can read.
#[test]
fn every_unresolved_call_has_a_known_reason() {
    let store = index(&[
        ("a.ts", "function hidden() {}\nexport class A { push() {} open() {} }\nexport class B { open() {} ship() {} }\nexport class C { ship() {} }\n"),
        ("b.ts", "export function run(x: any) { hidden(); x.push(); x.open(); x.ship(); }\n"),
    ]);
    let found = rows(&store, "SELECT target_name || ' ' || reason FROM unresolved_calls WHERE file_path = 'b.ts'");
    assert_eq!(found.into_iter().collect::<Vec<_>>(), ["hidden unexported_target", "open common_name", "push builtin_method", "ship ambiguous"]);
}

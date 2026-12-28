//! Links between files need evidence. A call without it gets no link and is kept as unresolved.

use cartographer_parser::{index_repository, sync_dirty_files};
use cartographer_store::{Edge, EdgeKind, GraphStore, Provenance, UnresolvedReason};
use std::fs;
use std::path::Path;
use tempfile::{tempdir, TempDir};
use UnresolvedReason::*;

type Files<'a> = &'a [(&'a str, &'a str)];

fn write(root: &Path, files: Files) {
    for (path, text) in files {
        let path = root.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
}

fn index(files: Files) -> (TempDir, GraphStore) {
    let dir = tempdir().unwrap();
    write(dir.path(), files);
    let mut store = GraphStore::open_in_memory().unwrap();
    index_repository(dir.path(), &mut store, false).unwrap();
    (dir, store)
}

/// Links to a symbol called `name` from another file
fn links_to(store: &GraphStore, name: &str) -> Vec<Edge> {
    let file = |id: &str| id.split("::").nth(1).unwrap_or("").to_string();
    let links = store.list_edges().unwrap().into_iter().filter(|e| {
        matches!(e.kind, EdgeKind::Calls | EdgeKind::Tests | EdgeKind::Extends | EdgeKind::Implements)
    });
    links.filter(|e| e.dst_id.ends_with(&format!("::{name}")) && file(&e.src_id) != file(&e.dst_id)).collect()
}

fn assert_not_linked(files: Files, name: &str, reason: UnresolvedReason) {
    let (_dir, store) = index(files);
    assert!(store.list_nodes().unwrap().iter().any(|n| n.name == name), "no symbol {name}: {files:?}");
    assert_eq!(links_to(&store, name).len(), 0, "{files:?}: {:?}", links_to(&store, name));
    let reasons: Vec<_> = store.unresolved_calls_to(name).unwrap().iter().map(|u| u.reason).collect();
    assert_eq!(reasons, [reason], "{files:?}");
}

/// Expects one CALLS link, and that it counts as a fact or as a guess.
fn assert_linked(files: Files, name: &str, provenance: Provenance) {
    let (_dir, store) = index(files);
    let calls: Vec<Edge> = links_to(&store, name).into_iter().filter(|e| e.kind == EdgeKind::Calls).collect();
    assert_eq!(calls.len(), 1, "{files:?}: {calls:?}");
    assert_eq!(calls[0].provenance, provenance, "{files:?}");
    assert_eq!(calls[0].confidence >= 0.90, provenance == Provenance::AstExtracted, "{files:?}");
    assert_eq!(store.unresolved_calls_to(name).unwrap(), [], "{files:?}");
}

#[test]
fn a_private_symbol_is_not_linked_from_another_file() {
    let cases: &[(Files, &str)] = &[
        (&[("a.ts", "function tally() {}\nexport const x = 1;"), ("b.ts", "import { y } from './c';\ntally();")], "tally"),
        (&[("a.ts", "const tally = () => 1;\nexport const x = tally();"), ("b.ts", "import { x } from './a';\ntally();")], "tally"),
        (&[("a.ts", "export function f() { function tally() {} tally(); }"), ("b.ts", "export const y = tally();")], "tally"),
        (&[("a.ts", "export class A { private tally() {} }"), ("b.ts", "import { A } from './a';\nnew A().tally();")], "tally"),
        (&[("a.js", "const fs = require('fs');\nfunction tally() {}\nmodule.exports = { other };"), ("b.js", "tally();")], "tally"),
        (&[("src/a.rs", "fn tally() {}"), ("src/b.rs", "fn b() { tally(); }")], "tally"),
        (&[("src/a.rs", "impl A { fn tally(&self) {} }"), ("src/b.rs", "use crate::a::A;\nfn b(a: A) { a.tally(); }")], "tally"),
        (&[("store/a.go", "package store\nfunc tally() {}"), ("web/b.go", "package web\nfunc B() { tally() }")], "tally"),
        (&[("A.java", "class A { private void tally() {} }"), ("B.java", "class B { void b(A a) { a.tally(); } }")], "tally"),
        (&[("a.kt", "private fun tally() {}"), ("b.kt", "fun b() { tally() }")], "tally"),
        (&[("A.cs", "class A { private void Tally() {} }"), ("B.cs", "class B { void M(A a) { a.Tally(); } }")], "Tally"),
        (&[("a.swift", "fileprivate func tally() {}"), ("b.swift", "func b() { tally() }")], "tally"),
        (&[("a.php", "<?php class A { private function tally() {} }"), ("b.php", "<?php function b($a) { $a->tally(); }")], "tally"),
        (&[("a.c", "static int tally(void) { return 1; }"), ("b.c", "int b(void) { return tally(); }")], "tally"),
        (&[("a.cpp", "static int tally() { return 1; }"), ("b.cpp", "int b() { return tally(); }")], "tally"),
    ];
    for (files, name) in cases {
        assert_not_linked(files, name, UnexportedTarget);
    }
}

#[test]
fn a_symbol_that_others_can_use_is_linked() {
    // Only the name fits, in each of these
    let guesses: &[(Files, &str)] = &[
        (&[("a.ts", "export function tally() {}"), ("b.ts", "import { tally } from '@acme/a';\nexport const y = tally();")], "tally"),
        (&[("a.ts", "function tally() {}\nexport { tally };"), ("b.ts", "export const y = tally();")], "tally"),
        (&[("a.ts", "const tally = () => 1;\nexport default memo(tally);"), ("b.ts", "export const y = tally();")], "tally"),
        (&[("a.ts", "export function useTally() { const tally = () => 1; return { tally }; }"), ("b.ts", "export const y = tally();")], "tally"),
        (&[("a.js", "function tally() {}\nmodule.exports = { tally };"), ("b.js", "tally();")], "tally"),
        // Scripts of one page share their names
        (&[("a.js", "function tally() {}"), ("b.js", "tally();")], "tally"),
        (&[("a.py", "def tally(): pass"), ("b.py", "def b(): tally()")], "tally"),
        (&[("src/a.rs", "trait T { fn tally(&self) {} }"), ("src/b.rs", "fn b(t: X) { t.tally(); }")], "tally"),
        (&[("store/a.go", "package store\nfunc tally() {}"), ("store/b.go", "package store\nfunc B() { tally() }")], "tally"),
        (&[("A.java", "class A { void tally() {} }"), ("B.kt", "fun b(a: A) { a.tally() }")], "tally"),
        (&[("A1.cs", "partial class A { private void Tally() {} }"), ("A2.cs", "partial class A { void M() { Tally(); } }")], "Tally"),
        (&[("a.php", "<?php trait A { private function tally() {} }"), ("b.php", "<?php class B { use A; function b() { $this->tally(); } }")], "tally"),
        (&[("a.c", "int tally(void) { return 1; }"), ("b.cpp", "int b() { return tally(); }")], "tally"),
        (&[("a.rb", "def tally; end"), ("b.rb", "def b\n  self.tally()\nend")], "tally"),
    ];
    for (files, name) in guesses {
        assert_linked(files, name, Provenance::Inferred);
    }

    let facts: &[(Files, &str)] = &[
        (&[("a.ts", "export function tally() {}"), ("b.ts", "import { tally } from './a';\nexport const y = tally();")], "tally"),
        (&[("user.service.ts", "export function tally() {}"), ("user.ts", "export const u = 1;"), ("b.ts", "import * as s from './user.service';\ns.tally();")], "tally"),
        (&[("a.js", "exports.x = 1;\nfunction tally() {}\nmodule.exports = { tally };"), ("b.js", "const { tally } = require('./a');\ntally();")], "tally"),
        (&[("a.ts", "export function* tally() {}"), ("b.ts", "import { tally } from './a';\ntally();")], "tally"),
        (&[("pkg/a.py", "def tally(): pass"), ("pkg/b.py", "from .a import tally\ndef b(): tally()")], "tally"),
        (&[("src/a.rs", "pub fn tally() {}"), ("src/b.rs", "use crate::a::tally;\nfn b() { tally(); }")], "tally"),
        // A module can use what is private in the ones around it
        (&[("src/lib.rs", "fn tally() {}"), ("src/b.rs", "fn b() { crate::tally(); }")], "tally"),
        (&[("go.mod", "module example.com/shop\n"), ("store/a.go", "package store\nfunc Tally() {}"), ("web/b.go", "package web\nimport \"example.com/shop/store\"\nfunc B() { store.Tally() }")], "Tally"),
        // `#include` brings private functions along
        (&[("a.c", "static int tally(void) { return 1; }"), ("t.c", "#include \"a.c\"\nint b(void) { return tally(); }")], "tally"),
    ];
    for (files, name) in facts {
        assert_linked(files, name, Provenance::AstExtracted);
    }

    let (_dir, store) = index(&[("a.ts", "import { x } from './b';\nfunction tally() {}\nexport const y = tally();")]);
    let same_file = |store: &GraphStore| {
        let call = store.list_edges_by_kind(&EdgeKind::Calls).unwrap().remove(0);
        (call.provenance, call.confidence)
    };
    assert_eq!(same_file(&store), (Provenance::AstExtracted, 0.95));
    let (_dir, store) = index(&[("A.java", "class A { void load() {} }\nclass B extends A { void b() { this.load(); } }")]);
    assert_eq!(same_file(&store), (Provenance::AstExtracted, 0.95), "inherited");
}

#[test]
fn a_name_in_another_language_is_not_linked() {
    let cases: &[Files] = &[
        &[("a.py", "def tally(): pass"), ("b.ts", "export const y = tally();")],
        &[("a.ts", "export function tally() {}"), ("b.py", "def b(): tally()")],
        &[("a.go", "package a\nfunc tally() {}"), ("b.rs", "fn b() { tally(); }")],
        &[("a.rs", "pub fn tally() {}"), ("b.go", "package b\nfunc B() { tally() }")],
        &[("a.c", "int tally(void) { return 1; }"), ("b.swift", "func b() { tally() }")],
        &[("a.swift", "func tally() {}"), ("b.c", "int b(void) { return tally(); }")],
        &[("A.java", "class A { void tally() {} }"), ("b.cs", "class B { void M(A a) { a.tally(); } }")],
        &[("a.cs", "class A { public void tally() {} }"), ("b.java", "class B { void b(A a) { a.tally(); } }")],
        &[("a.php", "<?php function tally() {}"), ("b.rb", "def b\n  tally(1)\nend")],
        &[("a.rb", "def tally; end"), ("b.php", "<?php function b() { tally(); }")],
        &[("a.cpp", "int tally() { return 1; }"), ("b.R", "b <- function() tally()")],
        &[("a.R", "tally <- function() 1"), ("b.m", "function y = b()\n  y = tally(1);\nend")],
    ];
    for files in cases {
        assert_not_linked(files, "tally", CrossLanguage);
    }

    // An import doesn't cross over either
    let (_dir, store) = index(&[("json.ts", "export function loads() {}"), ("b.py", "import json\ndef b(): json.loads('1')")]);
    assert!(store.list_edges().unwrap().iter().all(|e| e.kind == EdgeKind::Contains));
}

#[test]
fn a_call_on_a_library_is_not_linked() {
    let equal = "export function equal() {}";
    let cases: &[(Files, &str)] = &[
        (&[("a.ts", equal), ("b.test.ts", "import assert from 'node:assert';\nassert.equal(1, 1);")], "equal"),
        (&[("a.ts", equal), ("b.test.ts", "import assert from 'assert';\nassert.strict.equal(1, 1);")], "equal"),
        (&[("a.ts", equal), ("b.test.ts", "import { equal as same, equal } from 'chai';\nequal(1, 1);")], "equal"),
        (&[("a.js", equal), ("b.js", "const assert = require('assert').strict;\nassert.equal(1, 1);")], "equal"),
        (&[("a.js", equal), ("b.js", "const { x: equal } = require('chai');\nequal(1, 1);")], "equal"),
        (&[("a.ts", "export function string() {}"), ("b.ts", "import * as z from 'zod';\nz.string();")], "string"),
        (&[("a.ts", "export function assign() {}"), ("b.ts", "export const y = Object.assign({}, 1);")], "assign"),
        (&[("a.py", "def median(): pass"), ("b.py", "import numpy as np\ndef b(): np.median([1])")], "median"),
        (&[("a.py", "def median(): pass"), ("b.py", "from numpy import middle as median\ndef b(): median([1])")], "median"),
        (&[("a.go", "package a\nfunc Fields() {}"), ("b/b.go", "package b\nimport str \"strings\"\nfunc B() { str.Fields(\"\") }")], "Fields"),
        (&[("a.rs", "pub fn copy() {}"), ("b.rs", "use std::fs::{self, File};\nfn b() { fs::copy(1, 2); }")], "copy"),
        (&[("a.rs", "pub fn copy() {}"), ("b.rs", "fn b() { std::fs::copy(1, 2); }")], "copy"),
        (&[("A.java", "class A { void of() {} }"), ("B.java", "import java.util.List;\nclass B { void b() { List.of(1); } }")], "of"),
        (&[("a.kt", "fun abs() {}"), ("b.kt", "import kotlin.math.abs\nfun b() { abs(1) }")], "abs"),
        (&[("a.php", "<?php class A { function slug() {} }"), ("b.php", "<?php use Illuminate\\Support\\Str;\nfunction b() { Str::slug('a'); }")], "slug"),
        (&[("a.cpp", "int swap() { return 1; }"), ("b.cpp", "void b(int x, int y) { std::swap(x, y); }")], "swap"),
    ];
    for (files, name) in cases {
        assert_not_linked(files, name, ExternalModule);
    }

    // Not even with a symbol in the same file, and not as a parent type
    let (_dir, store) = index(&[
        ("a.ts", "import assert from 'node:assert';\nfunction equal() {}\nexport function f() { assert.equal(1, 1); }"),
        ("b.ts", "export class Component {}"),
        ("c.ts", "import { Component } from 'react';\nexport class C extends Component {}"),
    ]);
    assert!(store.list_edges().unwrap().iter().all(|e| e.kind == EdgeKind::Contains));
}

#[test]
fn a_builtin_method_needs_a_fitting_receiver() {
    let cases: &[(Files, &str)] = &[
        (&[("a.ts", "export class Grid { map() {} }"), ("b.ts", "export const f = (rows: number[]) => rows.map(String);")], "map"),
        (&[("a.py", "class Grid:\n    def append(self): pass"), ("b.py", "def b(rows): rows.append(1)")], "append"),
        (&[("a.rs", "impl Grid { pub fn push(&self) {} }"), ("b.rs", "fn b(rows: X) { rows.push(1); }")], "push"),
        (&[("A.java", "class Grid { void size() {} }"), ("B.java", "class B { void b(X rows) { rows.size(); } }")], "size"),
        (&[("a.go", "package a\ntype Grid struct{}\nfunc (g Grid) Len() {}"), ("b.go", "package a\nfunc B(rows X) { rows.Len() }")], "Len"),
        (&[("a.rb", "class Grid\n  def each_push; end\n  def push; end\nend"), ("b.rb", "def b(rows)\n  rows.push(1)\nend")], "push"),
    ];
    for (files, name) in cases {
        assert_not_linked(files, name, BuiltinMethod);
    }

    let grid = "export class Grid { push() {} }";
    for call in ["import { Grid } from './a';\nexport const f = () => { const g = new Grid(); g.push(1); };", "export const f = (grid: X) => grid.push(1);"] {
        assert_linked(&[("a.ts", grid), ("b.ts", call)], "push", Provenance::Inferred);
    }
}

#[test]
fn a_method_call_without_a_nameable_receiver_is_no_function_call() {
    let mode = ("src/mode.rs", "pub struct Mode;\nimpl Mode { pub fn as_str(&self) {} }");
    let cases = [
        ("v[\"id\"]\n        .as_str()", BuiltinMethod),
        ("assert!(v()?.as_str())", BuiltinMethod),
        ("Vec::<u8>::as_str()", ExternalModule),
    ];
    for (call, reason) in cases {
        let caller = format!("use crate::mode::Mode;\nfn a(v: V, m: Mode) {{\n    {call};\n}}");
        assert_not_linked(&[mode, ("src/a.rs", &caller)], "as_str", reason);
    }
}

#[test]
fn a_refused_symbol_does_not_promote_another() {
    let files: Files = &[
        ("src/a.ts", "function tally() {}\nexport const x = 1;"),
        ("lib/c.ts", "export function tally() {}"),
        ("src/b.ts", "export const y = tally();"),
    ];
    assert_not_linked(files, "tally", UnexportedTarget);

    let two = [("a/a.py", "def tally(): pass"), ("c/c.py", "def tally(): pass"), ("b/b.py", "def b(): tally()")];
    assert_not_linked(&two, "tally", Ambiguous);
    assert_not_linked(&[("a/a.py", "def run(): pass"), ("b/b.py", "def b(): run()")], "run", CommonName);
}

#[test]
fn a_receiver_named_after_another_type_outweighs_an_import() {
    let (_dir, store) = index(&[
        ("src/shop.rs", "pub struct Shop;\nimpl Shop { pub fn locate() {} }"),
        ("lib/cart.rs", "impl Cart { pub fn locate(&self) {} }"),
        ("src/a.rs", "use crate::shop::Shop;\nfn a(cart: C) {\n  Shop::locate();\n  cart.locate();\n}"),
    ]);
    let mut found: Vec<_> = links_to(&store, "locate").into_iter().map(|e| (e.line, e.dst_id, e.provenance)).collect();
    found.sort_by_key(|(line, ..)| *line);
    assert_eq!(found, [
        (3, "method::src/shop.rs::Shop::locate".to_string(), Provenance::AstExtracted),
        (4, "method::lib/cart.rs::Cart::locate".to_string(), Provenance::Inferred),
    ]);
}

#[test]
fn a_package_is_not_the_project_file_with_its_name() {
    let (_dir, store) = index(&[
        ("src/path.ts", "export function resolvePath() {}"),
        ("src/a.ts", "import path from 'path';\nimport { resolvePath } from '@/path';\nresolvePath();"),
    ]);
    let imports = store.list_edges_by_kind(&EdgeKind::Imports).unwrap();
    let found: Vec<_> = imports.iter().map(|e| (e.line, e.provenance.clone())).collect();
    assert_eq!(found, [(1, Provenance::Inferred), (2, Provenance::AstExtracted)]);
    assert_eq!(links_to(&store, "resolvePath")[0].provenance, Provenance::AstExtracted);
}

fn unresolved_total(store: &GraphStore) -> usize {
    store.count_unresolved_calls_by_reason().unwrap().values().sum()
}

#[test]
fn unresolved_calls_follow_every_edit() {
    let (dir, mut live) = index(&[
        ("a.ts", "function tally() {}\nexport const x = 1;"),
        ("b.ts", "export function b() { tally(); }"),
        ("c.ts", "export function c() { return tally() + tally(); }"),
    ]);
    let caller = "function::b.ts::b";
    let calls = live.unresolved_calls_to("tally").unwrap();
    let from_b: Vec<_> = calls.iter().filter(|c| c.caller_id == caller).map(|c| (c.file_path.as_str(), c.line)).collect();
    assert_eq!(from_b, [("b.ts", 1)]);
    assert_eq!(unresolved_total(&live), 2, "the same call twice on one line counts once");

    let all = |store: &GraphStore| {
        (store.unresolved_calls_to("tally").unwrap(), unresolved_total(store), links_to(store, "tally").len())
    };
    let edits: &[(&str, Option<&str>, usize)] = &[
        ("b.ts", Some("\nexport function b() { tally(); }"), 2),
        ("a.ts", Some("export function tally() {}"), 0),
        ("a.ts", Some("function tally() {}\nexport const x = 1;"), 2),
        ("c.ts", None, 1),
        // Then the name could only be a library's
        ("a.ts", None, 1),
    ];
    for (path, text, expected) in edits {
        match text {
            Some(text) => write(dir.path(), &[(path, text)]),
            None => fs::remove_file(dir.path().join(path)).unwrap(),
        }
        sync_dirty_files(dir.path(), &mut live).unwrap();
        assert_eq!(unresolved_total(&live), *expected, "{path}: {text:?}");
        let mut fresh = GraphStore::open_in_memory().unwrap();
        index_repository(dir.path(), &mut fresh, false).unwrap();
        assert_eq!(all(&live), all(&fresh), "{path}: {text:?}");
    }
}

#[test]
fn a_database_of_the_previous_version_is_upgraded() {
    let (dir, _) = index(&[("a.ts", "function tally() {}\nexport const x = 1;"), ("b.ts", "export const y = tally();")]);
    let db = dir.path().join("graph.db");
    let mut store = GraphStore::open(&db).unwrap();
    index_repository(dir.path(), &mut store, false).unwrap();
    store.conn().execute_batch("DROP TABLE unresolved_calls; DELETE FROM file_refs WHERE ref_kind = 'private'").unwrap();
    store.set_meta("schema_version", "3").unwrap();
    store.set_meta("extraction_rules", "5").unwrap();
    drop(store);

    let mut store = GraphStore::open(&db).unwrap();
    assert_eq!(unresolved_total(&store), 0);
    assert_eq!(sync_dirty_files(dir.path(), &mut store).unwrap().files_indexed, 2);
    assert_eq!(store.unresolved_calls_to("tally").unwrap()[0].reason, UnexportedTarget);
}

/// `target confidence` for each call from `file`, as far as it is linked
fn calls_from(files: Files, file: &str) -> Vec<String> {
    let (_dir, store) = index(files);
    let calls = store.list_edges_by_kind(&EdgeKind::Calls).unwrap().into_iter();
    let from_file = calls.filter(|e| e.src_id.split("::").nth(1) == Some(file));
    let mut found: Vec<String> =
        from_file.map(|e| format!("{} {:.2}", e.dst_id.split_once("::").unwrap().1, e.confidence)).collect();
    found.sort();
    found
}

#[test]
fn a_parameter_or_variable_hides_a_function() {
    let cases: &[(&str, &str)] = &[
        ("a.ts", "function tally() {}\nexport const f = tally2(({ x: tally }) => tally());"),
        ("a.ts", "function tally() {}\nexport const f = (tally) => tally();"),
        ("a.ts", "function tally() {}\nexport function f(xs) { for (const tally of xs) tally(); }"),
        ("a.ts", "function tally() {}\nexport function f() { try { g(); } catch (tally) { tally(); } }"),
        ("a.py", "def tally(): pass\ndef f(x: int, tally: X = None):\n    tally()"),
        ("a.py", "def tally(): pass\ndef f(xs):\n    for tally in xs:\n        tally()"),
        ("a.py", "def tally(): pass\nf = lambda tally: tally()"),
        ("a.go", "package a\nfunc tally() {}\nfunc F() {\n\ttally := pick()\n\ttally()\n}"),
        ("a.go", "package a\nfunc tally() {}\nfunc F(xs []func()) {\n\tfor _, tally := range xs {\n\t\ttally()\n\t}\n}"),
        ("a.rs", "fn tally() {}\nfn f(x: X) { let (a, tally) = x; tally(); }"),
        ("a.rs", "fn tally() {}\nfn f(x: X) { if let Some(tally) = x { tally(); } }"),
        ("a.rs", "fn tally() {}\nfn f(x: X) { match x { X::A(tally) => tally(), _ => {} } }"),
        ("a.rs", "fn tally() {}\nfn f(x: X) { x.each(|tally| tally()); }"),
        ("a.c", "int tally(void) { return 1; }\nint f(int (*tally)(void)) { return tally(); }"),
        ("a.cs", "class A { void tally() {} void F(Action tally) { tally(); } }"),
        ("a.kt", "fun tally() {}\nfun f(tally: () -> Unit) { tally() }"),
        ("a.swift", "func tally() {}\nfunc f(tally: () -> Void) { tally() }"),
        ("a.R", "tally <- function() 1\nf <- function(tally) tally()"),
    ];
    for (path, text) in cases {
        assert_eq!(calls_from(&[(path, text)], path), [""; 0], "{text}");
        let (_dir, store) = index(&[(path, text)]);
        assert_eq!(store.unresolved_calls_to("tally").unwrap()[0].reason, OtherSymbol, "{text}");
    }
}

#[test]
fn a_name_is_only_hidden_where_the_variable_is_visible() {
    let cases: &[(&str, &str)] = &[
        ("a.rs", "fn tally() {}\nfn f() { let tally = tally(); }"),
        ("a.rs", "fn tally() {}\nfn f() { { let tally = 1; } tally(); }"),
        ("a.ts", "function tally() {}\nexport function g(tally) {}\nexport function f() { tally(); }"),
        ("a.go", "package a\nfunc tally() int { return 1 }\nfunc F() {\n\ttally := tally()\n\t_ = tally\n}"),
        ("a.py", "def tally(): pass\ndef g(tally): pass\ndef f(): tally()"),
        ("a.c", "int tally(void);\nint tally(void) { return 1; }\nint f(void) { return tally(); }"),
        // Methods and functions have names of their own here
        ("A.java", "class A { int tally() { return 1; } int f(int tally) { return tally(); } }"),
        ("a.php", "<?php function tally() {}\nfunction f($tally) { tally(); }"),
        ("a.rb", "def tally; end\ndef f(tally)\n  tally()\nend"),
    ];
    for (path, text) in cases {
        let found = calls_from(&[(path, text)], path);
        assert!(found.len() == 1 && found[0].ends_with("tally 0.95"), "{text}: {found:?}");
    }
}

#[test]
fn the_type_of_a_variable_tells_whose_method_is_called() {
    let cases: &[(&str, &str)] = &[
        ("b.ts", "import { Cart, Shop } from './a';\nexport function f(x: Cart) { x.save(); }"),
        ("b.ts", "import { Cart, Shop } from './a';\nexport function f() { const x = new Cart(); x.save(); }"),
        ("b.ts", "import { Cart, Shop } from './a';\nexport class S { private x: Cart | null; f() { this.x?.save(); } }"),
        ("b.ts", "import { Cart, Shop } from './a';\nexport class S { constructor(private readonly x: Cart) {}\n f() { this.x.save(); } }"),
        ("b.py", "from a import Cart, Shop\ndef f(x: Cart): x.save()"),
        ("b.py", "from a import Cart, Shop\nclass S:\n    def __init__(self):\n        self.x = Cart()\n    def f(self): self.x.save()"),
        ("src/b.rs", "use crate::a::{Cart, Shop};\nfn f(x: &mut Cart) { x.save(); }"),
        ("src/b.rs", "use crate::a::{Cart, Shop};\nfn f() { let x = Cart::open().unwrap(); x.save(); }"),
    ];
    let declared = [
        ("a.ts", "export class Cart { save() {} }\nexport class Shop { save() {} }"),
        ("a.py", "class Cart:\n    def save(self): pass\nclass Shop:\n    def save(self): pass"),
        ("src/a.rs", "pub struct Cart;\npub struct Shop;\nimpl Cart { pub fn open() -> Option<Cart> { None }\n pub fn save(&self) {} }\nimpl Shop { pub fn save(&self) {} }"),
    ];
    for (path, text) in cases {
        let files = [declared[0], declared[1], declared[2], (path, text)];
        let found = calls_from(&files, path);
        assert!(found.iter().any(|call| call.ends_with("Cart::save 0.90")), "{text}: {found:?}");
        assert!(!found.iter().any(|call| call.contains("Shop::save")), "{text}: {found:?}");
    }

    for (path, text) in [
        ("a.go", "package a\ntype Cart struct{}\nfunc (c *Cart) Save() {}\ntype Shop struct{}\nfunc (s Shop) Save() {}\nfunc F(x *Cart) { x.Save() }"),
        ("A.java", "class Cart { void Save() {} }\nclass Shop { void Save() {} }\nclass F { private Cart x; void f() { x.Save(); } }"),
        ("a.cs", "class Cart { void Save() {} }\nclass Shop { void Save() {} }\nclass F { void f() { var x = new Cart(); x.Save(); } }"),
        ("a.cpp", "class Cart { void Save() {} };\nclass Shop { void Save() {} };\nvoid f(Cart* x) { x->Save(); }"),
        ("a.kt", "class Cart {\n  fun Save() {}\n}\nclass Shop {\n  fun Save() {}\n}\nfun f() {\n  val x = Cart()\n  x.Save()\n}"),
        ("a.swift", "class Cart { func Save() {} }\nclass Shop { func Save() {} }\nfunc f(x: Cart) { x.Save() }"),
        ("a.php", "<?php class Cart { function Save() {} }\nclass Shop { function Save() {} }\nfunction f(Cart $x) { $x->Save(); }"),
    ] {
        let found = calls_from(&[(path, text)], path);
        assert!(found.iter().any(|call| call.ends_with("Cart::Save 0.95")), "{text}: {found:?}");
        assert!(!found.iter().any(|call| call.contains("Shop::Save")), "{text}: {found:?}");
    }
}

#[test]
fn an_import_is_followed_to_the_declaration() {
    let tally = |path| (path, "export function tally() {}");
    let cases: &[(Files, &str)] = &[
        (&[tally("a.ts"), ("index.ts", "export { tally } from './a';"), ("b.ts", "import { tally } from './index';\ntally();")], "a.ts::tally 0.90"),
        (&[tally("a.ts"), ("index.ts", "export * from './a';"), ("b.ts", "import { tally } from './index';\ntally();")], "a.ts::tally 0.90"),
        (&[("a.ts", "export default function tally() {}"), ("b.ts", "import tally from './a';\ntally();")], "a.ts::tally 0.90"),
        (&[("a.js", "function tally() {}\nmodule.exports = tally;"), ("b.js", "const tally = require('./a');\ntally();")], "a.js::tally 0.90"),
        (&[("p/a.py", "def tally(): pass"), ("p/__init__.py", "from .a import tally"), ("b.py", "from p import tally\ntally()")], "p/a.py::tally 0.90"),
        (&[("p/a.py", "def tally(): pass"), ("p/__init__.py", ""), ("b.py", "from p import a\na.tally()")], "p/a.py::tally 0.90"),
        (
            &[("one/src/lib.rs", "mod a;\npub use a::tally;"), ("one/src/a.rs", "pub fn tally() {}"), ("two/src/lib.rs", "use one::tally;\nfn b() { tally(); }")],
            "one/src/a.rs::tally 0.90",
        ),
        (&[("src/lib.rs", ""), ("src/a.rs", "pub fn tally() {}"), ("src/b/c.rs", "fn b() { crate::a::tally(); }")], "src/a.rs::tally 0.90"),
        // Names that start with a keyword are names
        (&[("src/lib.rs", ""), ("src/supervisor.rs", "pub fn tally() {}"), ("src/b.rs", "use super::supervisor::tally;\nfn b() { tally(); }")], "src/supervisor.rs::tally 0.90"),
        (&[("superb/src/lib.rs", "pub fn tally() {}"), ("b/src/lib.rs", "mod inner { use superb::tally;\nfn b() { tally(); } }")], "superb/src/lib.rs::tally 0.90"),
        (&[("a.ts", "export function tally() {}"), ("b.ts", "import a = require('./a');\na.tally();")], "a.ts::tally 0.90"),
        (&[("tests/t.rs", "mod common;\nfn b() { common::tally(); }"), ("tests/common/mod.rs", "pub fn tally() {}")], "tests/common/mod.rs::tally 0.90"),
    ];
    for (files, expected) in cases {
        let caller = files.iter().rev().find(|(_, text)| text.contains("tally()") && !text.contains("tally() {}") && !text.contains("def tally")).unwrap();
        assert_eq!(calls_from(files, caller.0), [*expected], "{files:?}");
    }

    // What has another name there is no link, because a reader wouldn't find it in the line
    let files: Files = &[("a.ts", "export function save() {}\nexport function tally() {}"), ("b.ts", "import { save as tally } from './a';\ntally();")];
    assert_not_linked(files, "save", OtherSymbol);
    assert!(links_to(&index(files).1, "tally").is_empty());
}

#[test]
fn an_inner_function_comes_before_an_outer_one() {
    let text = "function tally() {}\nexport function f() { function tally() {} tally(); }\nexport function g() { tally(); }";
    assert_eq!(calls_from(&[("a.ts", text)], "a.ts"), ["a.ts::f::tally 0.95", "a.ts::tally 0.95"]);
}

#[test]
fn a_name_that_can_mean_something_else_is_no_proof() {
    let cases: &[Files] = &[
        // A type parameter hides the class with its name
        &[("a.ts", "export class Item { tally() {} }\nexport function f<Item extends Other>(x: Item) { x.tally(); }")],
        &[("src/lib.rs", "pub struct Item;\nimpl Item { pub fn tally(&self) {} }\nfn f<Item: Other>(x: Item) { x.tally(); }")],
        &[("A.java", "class Item { void tally() {} }\nclass Box<Item> { void f(Item x) { x.tally(); } }")],
        // The name gets another value
        &[("a.ts", "class Cart {\n  constructor(o) { this.tally = o.tally; }\n  tally() {}\n  run() { this.tally(); }\n}")],
        &[("a.js", "function tally() {}\ntally = wrap(tally);\ntally();")],
        &[("b.py", "try:\n    from numpy import tally\nexcept ImportError:\n    from a import tally\ntally()"), ("a.py", "def tally(): pass")],
        &[("c.py", "from a import tally\nfrom b import *\ntally()"), ("a.py", "def tally(): pass"), ("b.py", "def tally(): pass")],
    ];
    for files in cases {
        let found = calls_from(files, files[0].0);
        assert!(!found.iter().any(|call| call.contains("tally 0.9")), "{files:?}: {found:?}");
    }
}

#[test]
fn a_guess_on_the_same_line_does_not_weaken_a_fact() {
    let files: Files = &[("a.ts", "export function tally() {}"), ("b.ts", "import * as a from './a';\na.tally(); z.tally();\nz.tally(); a.tally();")];
    assert_eq!(calls_from(files, "b.ts"), ["a.ts::tally 0.90", "a.ts::tally 0.90"]);
}

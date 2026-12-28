//! A type stands for its methods wherever they are written, and a constructor for what makes its class.

use crate::support::*;
use cartographer_store::EdgeKind;
use serde_json::{json, Value};
use std::collections::BTreeSet;

type Files = &'static [(&'static str, &'static str)];

fn names(data: &Value) -> BTreeSet<String> {
    ["affected_symbols", "tests_to_run"].iter().flat_map(|list| listed_field(&data[list], "name")).collect()
}

/// What `type_id` contains besides what stands in its own body
fn members(project: &mut Project, type_id: &str) -> BTreeSet<String> {
    let edges = project.store().list_edges().unwrap();
    edges.into_iter().filter(|e| e.kind == EdgeKind::Contains && e.src_id == type_id).map(|e| e.dst_id).collect()
}

#[test]
fn a_type_is_impacted_through_methods_outside_its_body() {
    let cases: &[(&str, Files)] = &[
        ("struct::src/store.rs::Store", &[
            ("src/lib.rs", "pub mod store;\npub mod app;\n"),
            ("src/store.rs", "pub struct Store;\nimpl Store {\n    pub fn put(&self) {}\n}\n"),
            ("src/app.rs", "use crate::store::Store;\npub fn user(store: &Store) { store.put(); }\n"),
        ]),
        // Generic, for a trait, in a module, and in another file of the crate
        ("struct::src/store.rs::Store", &[
            ("src/lib.rs", "pub mod store;\npub mod app;\n"),
            ("src/store.rs", "pub struct Store<T>(T);\nimpl<T: Clone> Store<T> {\n    pub fn put(&self) {}\n}\n"),
            ("src/app.rs", "use crate::store::Store;\npub fn user(store: &Store<u8>) { store.put(); }\n"),
        ]),
        ("struct::src/store.rs::Store", &[
            ("src/lib.rs", "pub mod store;\npub mod app;\n"),
            ("src/store.rs", "pub struct Store;\npub trait Put { fn put(&self); }\nimpl Put for Store {\n    fn put(&self) {}\n}\n"),
            ("src/app.rs", "use crate::store::Store;\npub fn user(store: &Store) { store.put(); }\n"),
        ]),
        ("struct::src/store.rs::Store", &[
            ("src/lib.rs", "pub mod store;\npub mod extra;\npub mod app;\n"),
            ("src/store.rs", "pub struct Store;\n"),
            ("src/extra.rs", "impl crate::store::Store {\n    pub fn put(&self) {}\n}\n"),
            ("src/app.rs", "use crate::store::Store;\npub fn user(store: &Store) { store.put(); }\n"),
        ]),
        ("struct::src/store.rs::Store", &[
            ("src/lib.rs", "pub mod store;\npub mod app;\n"),
            ("src/store.rs", "pub struct Store;\nmod more {\n    use super::Store;\n    impl Store {\n        pub fn put(&self) {}\n    }\n}\n"),
            ("src/app.rs", "use crate::store::Store;\npub fn user(store: &Store) { store.put(); }\n"),
        ]),
        ("struct::store/store.go::Store", &[
            ("store/store.go", "package store\n\ntype Store struct{}\n"),
            ("store/put.go", "package store\n\nfunc (s *Store) Put() {}\n\nfunc user(s *Store) { s.Put() }\n"),
        ]),
        ("struct::store/store.go::Store", &[
            ("store/store.go", "package store\n\ntype Store[T any] struct{}\n\nfunc (s *Store[T]) Put() {}\n\nfunc user(s *Store[int]) { s.Put() }\n"),
        ]),
        ("class::Store.swift::Store", &[
            ("Store.swift", "class Store {}\n"),
            ("More.swift", "extension Store {\n    func put() {}\n}\nfunc user(store: Store) { store.put() }\n"),
        ]),
        ("class::store.h::Store", &[
            ("store.h", "class Store {\npublic:\n  void put();\n};\n"),
            ("store.cpp", "#include \"store.h\"\nvoid Store::put() {}\n"),
            ("app.cpp", "#include \"store.h\"\nvoid user(Store& store) { store.put(); }\n"),
        ]),
    ];
    for (target, files) in cases {
        let mut project = Project::new(files);
        let data = project.data("impact_analysis", json!({ "targets": [target] }));
        assert!(names(&data).contains("user"), "{files:?}: {data}");
        assert!(data["members_included"].as_u64().is_some_and(|n| n > 0), "{files:?}: {data}");
    }
}

#[test]
fn a_method_without_a_certain_type_belongs_to_none() {
    let cases: &[(&str, Files)] = &[
        // Two packages with a type of that name
        ("struct::a/store.go::Store", &[
            ("a/store.go", "package a\n\ntype Store struct{}\n"),
            ("b/put.go", "package b\n\nfunc (s *Store) Put() {}\n"),
        ]),
        // Which of the two is built depends on the platform
        ("struct::src/lib.rs::Store", &[
            ("src/lib.rs", "#[cfg(unix)]\npub struct Store;\n#[cfg(windows)]\npub struct Store(u8);\nimpl Store {\n    pub fn put(&self) {}\n}\n"),
        ]),
        ("struct::src/store.rs::Store", &[
            ("src/lib.rs", "pub mod store;\npub mod other;\n"),
            ("src/store.rs", "pub struct Store;\n"),
            ("src/other.rs", "use elsewhere::Store;\nimpl Store {\n    pub fn put(&self) {}\n}\n"),
        ]),
        ("class::A.swift::Store", &[
            ("A.swift", "class Store {}\n"),
            ("B.swift", "class Store {}\n"),
            ("C.swift", "extension Store {\n    func put() {}\n}\n"),
        ]),
    ];
    for (target, files) in cases {
        let found = members(&mut Project::new(files), target);
        assert!(found.is_empty(), "{files:?}: {found:?}");
    }
}

#[test]
fn a_method_moves_with_its_type() {
    let mut project = Project::new(&[
        ("store/a.go", "package store\n\ntype Store struct{}\n"),
        ("store/put.go", "package store\n\nfunc (s *Store) Put() {}\n"),
    ]);
    assert_eq!(members(&mut project, "struct::store/a.go::Store").len(), 1);
    project.write("store/a.go", "package store\n");
    project.write("store/b.go", "package store\n\ntype Store struct{}\n");
    assert_eq!(members(&mut project, "struct::store/b.go::Store").len(), 1);
    project.write("store/put.go", "package store\n\nfunc Put() {}\n");
    assert!(members(&mut project, "struct::store/b.go::Store").is_empty());
}

#[test]
fn a_constructor_is_impacted_by_what_makes_its_class() {
    let cases: &[(&str, Files)] = &[
        ("constructor", &[("a.ts", "export class Cart {\n  constructor() {}\n}\nexport function testMake() { new Cart(); }\n")]),
        ("constructor", &[("a.js", "export class Cart {\n  constructor() {}\n}\nexport function testMake() { new Cart(); }\n")]),
        ("__init__", &[("cart.py", "class Cart:\n    def __init__(self):\n        pass\n\ndef testMake():\n    Cart()\n")]),
        ("method::A.java::Cart::Cart", &[("A.java", "class Cart {\n  Cart() {}\n}\nclass B {\n  void testMake() { new Cart(); }\n}\n")]),
        ("method::A.cs::Cart::Cart", &[("A.cs", "class Cart {\n  Cart() {}\n}\nclass B {\n  void testMake() { new Cart(); }\n}\n")]),
        ("method::cart.cpp::Cart::Cart", &[
            ("cart.h", "class Cart {\npublic:\n  Cart();\n};\n"),
            ("cart.cpp", "#include \"cart.h\"\nCart::Cart() {}\n"),
            ("app.cpp", "#include \"cart.h\"\nvoid testMake() { new Cart(); }\n"),
        ]),
        ("__construct", &[("a.php", "<?php\nclass Cart {\n  function __construct() {}\n}\nfunction testMake() { new Cart(); }\n")]),
        ("method::A.swift::Cart::init", &[("A.swift", "class Cart {\n  init() {}\n}\nfunc testMake() { Cart() }\n")]),
        ("initialize", &[("a.rb", "class Cart\n  def initialize\n  end\nend\n\ndef testMake\n  Cart.new\nend\n")]),
    ];
    for (target, files) in cases {
        let mut project = Project::new(files);
        let data = project.data("impact_analysis", json!({ "targets": [target] }));
        assert!(names(&data).contains("testMake"), "{files:?}: {data}");
        // Other methods are not run by it
        assert!(!names(&data).contains("Cart") || listed(&data["affected_symbols"]).iter().all(|s| s["name"] != "Cart" || s["via_kind"] == "CALLS"), "{data}");
    }
}

#[test]
fn a_class_that_only_has_a_constructor_is_no_entry_point() {
    let mut project = Project::new(&[
        ("a.ts", "export class Cart {\n  constructor() {}\n}\nexport function main() { new Cart(); }\n"),
    ]);
    let map = project.data("arch_map", json!({}));
    let entry_points = map["domains"][0]["entry_points"].to_string();
    assert!(entry_points.contains("main") && !entry_points.contains("Cart"), "{map}");
}

#[test]
fn a_type_implements_what_another_file_says() {
    for (child, files) in [
        ("struct::src/store.rs::Store", &[
            ("src/lib.rs", "pub mod store;\npub mod show;\npub trait Show {}\n"),
            ("src/store.rs", "pub struct Store;\n"),
            ("src/show.rs", "use crate::Show;\nimpl Show for crate::store::Store {}\n"),
        ] as &[_]),
        ("class::A.swift::Store", &[
            ("A.swift", "class Store {}\nprotocol Show {}\n"),
            ("B.swift", "extension Store: Show {}\n"),
        ]),
    ] {
        let edges = Project::new(files).store().list_edges().unwrap();
        assert!(edges.iter().any(|e| e.kind == EdgeKind::Implements && e.src_id == child), "{edges:?}");
    }
}

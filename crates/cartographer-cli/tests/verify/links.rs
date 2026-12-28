//! No invented links: what counts as certain (0.90 and above) must be true, however alike the names are.

use crate::support::*;
use serde_json::json;

type Files<'a> = &'a [(&'a str, &'a str)];

/// The links that are given as certain, without the imports
fn certain(files: Files) -> Vec<String> {
    let all = links(&Project::new(files).store());
    let is_certain = |link: &String| {
        let confidence: f64 = link.rsplit(' ').next().unwrap().parse().unwrap();
        confidence >= 0.90 && !link.starts_with("IMPORTS")
    };
    all.into_iter().filter(is_certain).collect()
}

/// No certain link may lead to `target`, which has the right name and is the wrong symbol.
fn check_refused(cases: &[(&str, Files, &str)]) {
    let wrong: Vec<String> = cases
        .iter()
        .flat_map(|(case, files, target)| {
            let to = format!("-> {target} ");
            certain(files).into_iter().filter(move |link| link.contains(&to)).map(move |link| format!("{case}: {link}"))
        })
        .collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn a_name_alone_is_not_a_certain_link() {
    check_refused(&[
        ("another language", &[("a.py", "def tally(): pass\n"), ("b.ts", "export function run() { tally(); }\n")], "function::a.py::tally"),
        ("text and comments", &[("a.ts", "export function save() {}\nexport function run() { /* save() */ return 'save()'; }\n")], "function::a.ts::save"),
        ("a commented import", &[("a.ts", "export function save() {}\n"), ("b.ts", "// import { save } from './a';\nexport function run() { save(); }\n")], "function::a.ts::save"),
        ("a private Go function of another package", &[("a/a.go", "package a\nfunc tally() {}\n"), ("b/b.go", "package b\nimport \"x.com/m/a\"\nfunc Run() { a.tally(); tally() }\n")], "function::a/a.go::tally"),
        ("a Rust function of another crate, not imported", &[("one/src/lib.rs", "pub(crate) fn tally() {}\n"), ("two/src/lib.rs", "fn run() { tally(); }\n")], "function::one/src/lib.rs::tally"),
        ("a private Python function, not imported", &[("pkg/a.py", "def _tally(): pass\n"), ("pkg/b.py", "def run(): _tally()\n")], "function::pkg/a.py::_tally"),
        ("a helper named like a library method", &[("a.ts", "function map() {}\nfunction get() {}\nexport function run(xs: any, m: any) { xs.map(1); m.get(1); }\n")], "function::a.ts::map"),
        ("a CommonJS function that is not exported", &[("a.js", "function save() {}\nfunction hidden() {}\nmodule.exports = { save };\n"), ("b.js", "const a = require('./a');\nfunction run() { a.hidden(); }\n")], "function::a.js::hidden"),
        ("the other file of that name", &[("one/util.ts", "export function tally() {}\n"), ("two/util.ts", "export function tally() {}\n"), ("b.ts", "import { tally } from './one/util';\nexport function run() { tally(); }\n")], "function::two/util.ts::tally"),
        ("the other Java class of that name", &[("a/Money.java", "package a;\npublic class Money { public static void tally() {} }\n"), ("b/Money.java", "package b;\npublic class Money { public static void tally() {} }\n"), ("c/Run.java", "package c;\nimport b.Money;\nclass Run { void go() { Money.tally(); } }\n")], "method::a/Money.java::Money::tally"),
    ]);
}

#[test]
fn certain_links_are_found() {
    let cases: &[(Files, &str)] = &[
        (&[("a.ts", "export function save() {}\n"), ("b.ts", "import { save } from './a';\nexport function run() { save(); }\n")], "-> function::a.ts::save AST_EXTRACTED 0.90"),
        (&[("shop.ts", "export class Cart { load() { this.save(); } save() {} }\nexport class Account { save() {} }\n")], "-> method::shop.ts::Cart::save AST_EXTRACTED 0.95"),
        (&[("two/util.py", "def tally(): pass\n"), ("two/b.py", "from two.util import tally\ndef run(): tally()\n")], "-> function::two/util.py::tally AST_EXTRACTED 0.90"),
    ];
    for (files, expected) in cases {
        let found = certain(files);
        assert!(found.iter().any(|link| link.contains(expected)), "{expected} is not in {found:?}");
    }
}

#[test]
fn a_local_name_hides_a_function() {
    check_refused(&[
        ("TypeScript parameter", &[("b.ts", "export function save() {}\nexport function run(save: () => void) { save(); }\n")], "function::b.ts::save"),
        ("over an import", &[("a.ts", "export function save() {}\n"), ("b.ts", "import { save } from './a';\nexport function run(save: () => void) { save(); }\n")], "function::a.ts::save"),
        ("local variable", &[("b.ts", "export function save() {}\nexport function run(o: any) { const save = o.x; save(); }\n")], "function::b.ts::save"),
        ("destructured parameter", &[("b.ts", "export function save() {}\nexport function run({ save }: any) { save(); }\n")], "function::b.ts::save"),
        ("Python parameter", &[("b.py", "def save(): pass\ndef run(save):\n    save()\n")], "function::b.py::save"),
        ("Go parameter", &[("b.go", "package b\nfunc save() {}\nfunc Run(save func()) { save() }\n")], "function::b.go::save"),
        ("Rust parameter", &[("src/b.rs", "fn save() {}\nfn run(save: impl Fn()) { save(); }\n")], "function::src/b.rs::save"),
    ]);
}

#[test]
fn only_imported_names_come_from_an_import() {
    let a = ("a.ts", "export function save() {}\nexport function load() {}\n");
    check_refused(&[
        ("a name that was not imported", &[a, ("b.ts", "import { load } from './a';\nexport function run() { save(); }\n")], "function::a.ts::save"),
        ("an alias equal to another export", &[a, ("b.ts", "import { save as load } from './a';\nexport function run() { load(); }\n")], "function::a.ts::load"),
        ("a default import named like another export", &[("a.js", "export function save() {}\nexport default function store() {}\n"), ("b.js", "import save from './a';\nexport function run() { save(); }\n")], "function::a.js::save"),
    ]);
}

#[test]
fn this_does_not_reach_another_class() {
    check_refused(&[
        ("another class", &[("a.ts", "export class A { load() { this.save(); } }\nexport class B { save() {} }\n")], "method::a.ts::B::save"),
        ("a plain function", &[("a.ts", "export function save() {}\nexport class A { load() { this.save(); } }\n")], "function::a.ts::save"),
        ("Python", &[("a.py", "class A:\n    def go(self):\n        self.save()\nclass B:\n    def save(self): pass\n")], "method::a.py::B::save"),
    ]);
}

#[test]
fn this_finds_its_own_class_in_a_file_of_that_name() {
    let found = links(&Project::new(&[("cart.ts", "export class Account { save() {} }\nexport class Cart { load() { this.save(); } save() {} }\n")]).store());
    assert!(found.iter().any(|link| link.contains("-> method::cart.ts::Cart::save")), "{found:?}");
}

#[test]
fn a_plain_call_does_not_reach_a_method() {
    check_refused(&[
        ("TypeScript", &[("a.ts", "export class A { save() {} }\nexport function run() { save(); }\n")], "method::a.ts::A::save"),
        ("Python", &[("a.py", "class A:\n    def save(self): pass\ndef run():\n    save()\n")], "method::a.py::A::save"),
    ]);
}

#[test]
fn a_method_of_an_unknown_object_is_not_a_function_in_scope() {
    check_refused(&[
        ("same file", &[("b.ts", "export function recordSale() {}\nexport function run(api: any) { api.recordSale(); }\n")], "function::b.ts::recordSale"),
        ("imported", &[("a.ts", "export function recordSale() {}\n"), ("b.ts", "import { recordSale } from './a';\nexport function run(api: any) { api.recordSale(); }\n")], "function::a.ts::recordSale"),
        ("computed receiver", &[("a.ts", "export function paint() {}\n"), ("b.ts", "import { paint } from './a';\nexport function run(m: any, k: string) { m[k].paint(); }\n")], "function::a.ts::paint"),
        ("Go", &[("b.go", "package b\nfunc Record() {}\nfunc Run(x X) { x.Record() }\n")], "function::b.go::Record"),
    ]);
}

#[test]
fn an_import_names_one_file() {
    let cases: &[(&str, Files, &str)] = &[
        ("Rust crate", &[("crates/one/src/util.rs", "pub fn tally() {}\n"), ("crates/two/src/util.rs", "pub fn tally() {}\n"), ("crates/two/src/api.rs", "use crate::util::tally;\npub fn run() { tally(); }\n")], "file::crates/one/src/util.rs"),
        ("path alias", &[("apps/web/src/util.ts", "export function tally() {}\n"), ("apps/admin/src/util.ts", "export function tally() {}\n"), ("apps/web/src/b.ts", "import { tally } from '@/util';\nexport function run() { tally(); }\n")], "file::apps/admin/src/util.ts"),
        ("file before folder", &[("src/util.ts", "export function tally() {}\n"), ("src/util/index.ts", "export function tally() {}\n"), ("src/b.ts", "import { tally } from './util';\nexport function run() { tally(); }\n")], "file::src/util/index.ts"),
    ];
    let is_wrong = |(_, files, wrong): &&(&str, Files, &str)| {
        links(&Project::new(files).store()).iter().any(|link| link.contains(&format!("-> {wrong} AST_EXTRACTED")))
    };
    let wrong: Vec<&str> = cases.iter().filter(is_wrong).map(|(case, ..)| *case).collect();
    assert!(wrong.is_empty(), "{wrong:?}");
}

#[test]
fn a_class_is_not_ambiguous_with_its_constructor() {
    for files in [
        &[("a.cs", "namespace N;\nclass Base { public Base() {} }\nclass Child : Base { }\n")],
        &[("a.hpp", "class Base { public: Base() {} };\nclass Child : public Base { };\n")],
        &[("Base.java", "class Base { Base() {} }\nclass Child extends Base { }\n")],
    ] as [Files; 3]
    {
        let found = certain(files);
        assert!(found.iter().any(|link| link.starts_with("EXTENDS")), "{files:?}: {found:?}");
    }
}

#[test]
fn a_call_by_another_name_is_reported_under_the_real_one() {
    for (path, files) in [
        ("a.ts", &[("store.ts", "export function save() {}\n"), ("a.ts", "import { save as tally } from './store';\nexport function run() { tally(); }\n")] as &[_]),
        ("a.ts", &[("store.ts", "export default function save() {}\n"), ("a.ts", "import tally from './store';\nexport function run() { tally(); }\n")]),
        // Renamed on the way, or where it is declared
        ("a.ts", &[
            ("store.ts", "export function save() {}\n"),
            ("index.ts", "export { save as tally } from './store';\n"),
            ("a.ts", "import { tally } from './index';\nexport function run() { tally(); }\n"),
        ]),
        ("a.ts", &[("store.ts", "function save() {}\nexport { save as tally };\n"), ("a.ts", "import { tally } from './store';\nexport function run() { tally(); }\n")]),
        // A function of that name elsewhere is not meant either
        ("a.ts", &[
            ("store.ts", "export function save() {}\n"),
            ("other.ts", "export function tally() {}\n"),
            ("a.ts", "import { save as tally } from './store';\nexport function run() { tally(); }\n"),
        ]),
        ("a.py", &[("store.py", "def save():\n    pass\n"), ("a.py", "from store import save as tally\ndef run(): tally()\n")]),
        ("src/a.rs", &[
            ("src/lib.rs", "pub mod store;\npub mod a;\n"),
            ("src/store.rs", "pub fn save() {}\n"),
            ("src/a.rs", "use crate::store::save as tally;\npub fn run() { tally(); }\n"),
        ]),
        ("a.php", &[("store.php", "<?php\nfunction save() {}\n"), ("a.php", "<?php use function store\\save as tally;\nfunction run() { tally(); }\n")]),
    ] {
        let mut project = Project::new(files);
        let data = project.data("impact_analysis", json!({ "targets": ["save"] }));
        let calls = &data["unresolved_calls"];
        assert_eq!((&data["status"], &calls["by_reason"]), (&json!("partial"), &json!({ "other_symbol": 1 })), "{files:?}: {data}");
        assert_eq!(calls["examples"], json!([format!("{path}:2 (as `tally`)")]), "{files:?}");
        assert_eq!(data["affected_symbols"], json!([]), "{files:?}: {data}");
        let known = project.data("capabilities", json!({}));
        assert!(known.to_string().contains("\"other_symbol\":1"), "{known}");
    }
}

#[test]
fn a_renamed_class_is_reported_too() {
    let mut project = Project::new(&[
        ("cart.ts", "export class Cart {}\n"),
        ("a.ts", "import { Cart as Basket } from './cart';\nexport function run() { new Basket(); }\n"),
    ]);
    let data = project.data("impact_analysis", json!({ "targets": ["class::cart.ts::Cart"] }));
    assert_eq!(data["unresolved_calls"]["examples"], json!(["a.ts:2 (as `Basket`)"]), "{data}");
}

#[test]
fn a_renamed_library_function_is_not_the_projects() {
    let mut project = Project::new(&[
        ("store.ts", "export function save() {}\n"),
        ("a.ts", "import { save as tally } from 'some-library';\nexport function run() { tally(); }\n"),
    ]);
    let data = project.data("impact_analysis", json!({ "targets": ["save"] }));
    assert_eq!(data["status"], "complete", "{data}");
}

#[test]
fn a_call_on_a_renamed_module_is_linked() {
    for files in [
        &[("store.ts", "export function save() {}\n"), ("a.ts", "import * as s from './store';\nexport function run() { s.save(); }\n")] as &[_],
        &[("m.py", "def save():\n    pass\n"), ("a.py", "import m as n\ndef run(): n.save()\n")],
        &[
            ("src/lib.rs", "pub mod store;\npub mod a;\n"),
            ("src/store.rs", "pub fn save() {}\n"),
            ("src/a.rs", "use crate::store as s;\npub fn run() { s::save(); }\n"),
        ],
    ] {
        let data = Project::new(files).data("impact_analysis", json!({ "targets": ["save"] }));
        assert_eq!((&data["status"], &listed(&data["affected_symbols"])[0]["name"]), (&json!("complete"), &json!("run")), "{files:?}: {data}");
    }
}

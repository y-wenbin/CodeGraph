//! Forward: however an index came about, it equals a new one of the same files.

use crate::support::*;
use cartographer_store::GraphStore;
use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::fs;

/// Name and columns
type Table = (&'static str, &'static str);

/// Every column that the sources determine. Left out are `files.mtime_ns`, `files.enriched_hash`
/// and `files.disk_stamp` (bookkeeping), `file_refs` (compared through the links made from them), and git's
/// churn (only a full index mines it).
const TABLES: [Table; 7] = [
    ("files", "path, lang, content_hash, loc"),
    (
        "nodes",
        "kind, id, name, qualified_name, file_path, start_line, end_line, signature, docstring, summary, content_hash, community_id, metrics_json",
    ),
    ("edges", "kind, src_id, dst_id, provenance, confidence, line, metadata_json"),
    ("unresolved_calls", "file_path, caller_id, target_name, line, reason"),
    ("communities", "id, parent_id, level, name, summary, cohesion, node_count"),
    ("nodes_fts", "id, name, qualified_name, signature, docstring, summary, file_path"),
    EXTERNAL_LINKS,
];

/// Without `updated_at`, which is a clock
const EXTERNAL_LINKS: Table =
    ("external_links", "id, node_id, provider, external_id, title, status, priority, epic, url, metadata_json");

fn dump_table(store: &GraphStore, (table, columns): Table) -> BTreeSet<String> {
    rows(store, &format!("SELECT '{table} ' || json_array({columns}) FROM {table}"))
}

pub fn dump(store: &GraphStore) -> BTreeSet<String> {
    TABLES.into_iter().flat_map(|table| dump_table(store, table)).collect()
}

/// What the updated index has (-) and a new one has (+), if they differ
pub fn drift(project: &mut Project, step: &str) -> Option<String> {
    let live = dump(&project.store());
    let fresh = dump(&fresh_index(&project.root));
    assert!(live.len() > 20, "{step}: nothing to compare");
    (live != fresh).then(|| format!("after `{step}`:\n{}", difference(&live, &fresh)))
}

/// `None` deletes the file
type Edit<'a> = (&'a str, &'a str, Option<&'a str>);

fn check_edits(fixture: &str, edits: &[Edit]) {
    let mut project = Project::fixture(fixture);
    let mut drifts: Vec<String> = drift(&mut project, "first index").into_iter().collect();
    for (step, path, text) in edits {
        match text {
            Some(text) => project.write(path, text),
            None => fs::remove_file(project.root.join(path)).unwrap(),
        }
        drifts.extend(drift(&mut project, step));
    }
    assert!(drifts.is_empty(), "{}", drifts.join("\n"));
}

fn read(path: &str) -> String {
    fs::read_to_string(workspace_root().join("fixtures").join(path)).unwrap()
}

#[test]
fn code_edits() {
    let checkout = read("polyglot/ts/src/checkout.ts");
    let models = read("polyglot/ts/src/models.ts");
    let repo = read("polyglot/python/app/repo.py");
    let new_file = "import { StripeGateway } from './models';\nexport function audit(r: StripeGateway) { r.charge(1); validateOrder({} as any); }\n";
    let without_import = checkout.lines().filter(|l| !l.starts_with("import")).collect::<Vec<_>>().join("\n");
    let unexported = checkout.replace("export function validateOrder", "function validateOrder");
    let renamed = checkout.replace("validateOrder", "isOrderComplete");
    let body = checkout.replace("return ", "/* edited */\n  return ");
    assert!([&without_import, &unexported, &renamed, &body].iter().all(|text| **text != checkout));
    check_edits(
        "polyglot",
        &[
            ("add a file", "ts/src/audit.ts", Some(new_file)),
            ("edit a body", "ts/src/checkout.ts", Some(&body)),
            ("remove an import", "ts/src/checkout.ts", Some(&without_import)),
            ("add it again", "ts/src/checkout.ts", Some(&checkout)),
            ("rename a symbol", "ts/src/checkout.ts", Some(&renamed)),
            ("un-export a symbol", "ts/src/checkout.ts", Some(&unexported)),
            ("break the syntax", "ts/src/checkout.ts", Some("export class {{{ (\nfunction calc")),
            ("fix it", "ts/src/checkout.ts", Some(&checkout)),
            ("touch without a change", "ts/src/checkout.ts", Some(&checkout)),
            ("move symbols: the new home", "ts/src/total.ts", Some(&checkout)),
            ("move symbols: the old home", "ts/src/checkout.ts", None),
            ("empty a file", "ts/src/models.ts", Some("")),
            ("fill it", "ts/src/models.ts", Some(&models)),
            ("delete a file", "python/app/repo.py", None),
            ("restore it elsewhere", "python/lib/repo.py", Some(&repo)),
            ("delete the last file of a language", "rust/src/scorer.rs", None),
            ("replace a file with binary", "ts/src/total.ts", Some("a\0b")),
        ],
    );
}

#[test]
fn product_edits() {
    let page = read("product-demo/web/CheckoutPage.tsx");
    let orders = read("product-demo/api/orders.ts");
    let manifest = read("product-demo/.cartographer/product.yaml");
    let artifact = read("product-demo/prototypes/checkout.artifact.html");
    let figma = read("product-demo/web/CheckoutPage.figma.tsx");
    check_edits(
        "product-demo",
        &[
            ("rename a table", "api/orders.ts", Some(&orders.replace("inventory", "stock"))),
            ("restore it", "api/orders.ts", Some(&orders)),
            ("move the route", "api/orders.ts", Some(&orders.replace("/api/", "/v2/"))),
            ("delete the handler", "api/orders.ts", None),
            ("bring it back", "api/orders.ts", Some(&orders)),
            ("move the page down", "web/CheckoutPage.tsx", Some(&format!("\n\n{page}"))),
            ("rename the button", "web/CheckoutPage.tsx", Some(&page.replace("Pay Now", "Buy Now"))),
            ("restore the page", "web/CheckoutPage.tsx", Some(&page)),
            ("remove the design mapping", "web/CheckoutPage.figma.tsx", None),
            ("add it again", "web/CheckoutPage.figma.tsx", Some(&figma)),
            ("remove the prototype", "prototypes/checkout.artifact.html", None),
            ("add it again", "prototypes/checkout.artifact.html", Some(&artifact)),
            ("remove the manifest", ".cartographer/product.yaml", None),
            ("add it again", ".cartographer/product.yaml", Some(&manifest)),
            ("remove the test", "tests/checkout.spec.ts", None),
        ],
    );
}

/// Versions of files that share routes, tables, tickets, designs and names with each other
const VARIANTS: [(&str, &[&str]); 12] = [
    ("api/a.ts", &[
        "export function register(app: any) { app.get('/api/x', list); }\nexport function list(db: any) { db.query('SELECT * FROM t1'); }\n",
        "// @ticket ENG-1 first\nexport function list(db: any) { db.query('INSERT INTO t1 VALUES (1)'); bus.emit('made'); }\n",
        "import { save } from './b';\nexport class Repo { load() { save(); } }\n",
    ]),
    ("api/b.ts", &[
        "export function save() {}\n",
        "function save() {}\nexport const other = () => save();\n",
        "// @ticket ENG-1 second\nexport function save(db: any) { db.query('SELECT * FROM t1'); }\nexport function list() { save(1); }\n",
    ]),
    ("api/c.ts", &[
        "import { Repo } from './a';\nexport class Special extends Repo { load() {} }\n",
        "export function register(app: any) { app.get('/api/x', other); app.get('/api/:id', other); bus.on('made', other); }\n",
    ]),
    ("lib/index.ts", &["export { save } from '../api/b';\n", "export * from '../api/a';\nexport function list() {}\n"]),
    ("web/Page.tsx", &[
        "import { save } from '../api/b';\n// https://www.figma.com/design/AbC123def/Shop?node-id=1-2\nexport function Page() { return <button data-testid=\"go\" onClick={save}>Go</button>; }\n",
        "export function Page() { const on = useFeatureFlag('beta'); return <button data-testid=\"go\" onClick={() => fetch('/api/x')}>Go</button>; }\n",
    ]),
    ("web/Other.tsx", &["export function Other() { return <button data-testid=\"go\" onClick={list}>Go on</button>; }\n"]),
    ("tests/page.spec.ts", &["test('go', async () => { await page.getByTestId('go').click(); });\n", "import { list } from '../api/a';\ntest('lists', () => { list(); });\n"]),
    ("py/m.py", &["from py.n import save\ndef run(): save()\n", "class Repo:\n    def load(self): self.save()\n    def save(self): pass\n"]),
    ("py/n.py", &["def save(): pass\n", "def save(): pass\n\ndef save(x): pass\n"]),
    ("db/schema.sql", &["CREATE TABLE t1 (id INT);\n", "CREATE TABLE t2 (id INT);\n"]),
    (".cartographer/product.yaml", &[
        "version: 1\nfeatures:\n  - id: f\n    name: F\n    tickets: [ENG-1]\n    flags: [beta]\n    selectors: { paths: ['api/a.ts'], ui_testids: ['go'], symbols: ['save'], routes: ['GET /api/x'] }\n",
        "version: 1\nfeatures: []\n",
    ]),
    ("prototypes/p.html", &["<title>Shop</title><button data-testid=\"go\">Go</button>\n", "<title>Shop 2</title>\n"]),
];

#[test]
fn random_edits() {
    let mut state: u64 = 11;
    // xorshift: the same edits in every run
    let mut pick = |n: usize| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state % n as u64) as usize
    };
    let first: Vec<(&str, &str)> = VARIANTS.iter().map(|(path, texts)| (*path, texts[0])).collect();
    let mut project = Project::new(&first);
    let mut done = Vec::new();
    for _ in 0..40 {
        for _ in 0..=pick(2) {
            let (path, texts) = VARIANTS[pick(VARIANTS.len())];
            let version = pick(texts.len() + 1);
            done.push(format!("{path}={version}"));
            match texts.get(version) {
                Some(text) => project.write(path, text),
                None => drop(fs::remove_file(project.root.join(path))),
            }
        }
        assert_eq!(drift(&mut project, &done.join(" ")), None);
    }
}

#[test]
fn external_links_go_with_their_file() {
    let mut project = Project::fixture("product-demo");
    project.sync();
    for file in ["web/CheckoutPage.figma.tsx", "prototypes/checkout.artifact.html"] {
        fs::remove_file(project.root.join(file)).unwrap();
    }
    let live = dump_table(&project.store(), EXTERNAL_LINKS);
    assert_eq!(difference(&dump_table(&fresh_index(&project.root), EXTERNAL_LINKS), &live), "");
}

#[test]
fn history_comes_back_with_its_file() {
    let mut project = Project::new(&[("a.ts", ""), ("b.ts", "")]);
    project.git(&["init", "-q"]);
    for i in 0..6 {
        project.write("a.ts", format!("export const a = {i};\n"));
        project.write("b.ts", format!("export const b = {i};\n"));
        project.commit("both");
    }
    let pairs = |project: &mut Project| rows(&project.store(), "SELECT src_id || ' ' || dst_id FROM edges WHERE kind = 'CO_CHANGES_WITH'");
    let before = pairs(&mut project);
    assert!(!before.is_empty());
    let text = fs::read(project.root.join("a.ts")).unwrap();
    fs::remove_file(project.root.join("a.ts")).unwrap();
    project.sync();
    fs::write(project.root.join("a.ts"), text).unwrap();
    assert_eq!(pairs(&mut project), before);
}

#[test]
fn git_settings_do_not_change_the_graph() {
    let mut project = Project::new(&[("a.ts", "export function run() {}\n")]);
    project.git(&["init", "-q"]);
    for (key, value) in [
        ("diff.noprefix", "true"),
        ("diff.mnemonicPrefix", "true"),
        ("color.ui", "always"),
        ("color.diff", "always"),
        ("log.showRoot", "false"),
        ("log.showSignature", "true"),
        ("core.quotepath", "true"),
    ] {
        project.git(&["config", key, value]);
    }
    project.commit("ENG-7 start");
    let tracked = rows(&project.store(), "SELECT src_id || ' ' || dst_id FROM edges WHERE kind = 'TRACKED_BY'");
    assert!(tracked.contains("function::a.ts::run ticket::ENG-7"), "{tracked:?}");
}

#[test]
fn two_new_indexes_are_equal() {
    for fixture in ["polyglot", "product-demo"] {
        let project = Project::fixture(fixture);
        assert_eq!(difference(&dump(&fresh_index(&project.root)), &dump(&fresh_index(&project.root))), "");
    }
    let root = workspace_root();
    assert_eq!(difference(&dump(&fresh_index(&root)), &dump(&fresh_index(&root))), "", "this repository");
}

#[test]
fn the_same_question_has_the_same_answer() {
    let without_clock = |mut response: Value| {
        let mut answer = answer(&response).unwrap_or_else(Value::String);
        if let Some(freshness) = answer["freshness"].as_object_mut() {
            freshness.remove("sync_ms");
        }
        response["result"]["content"][0]["text"] = json!(answer.to_string());
        response.to_string()
    };
    let mut project = Project::fixture("product-demo");
    let ids: Vec<String> = project.store().list_nodes().unwrap().into_iter().map(|n| n.id).collect();
    // Its hash seeds and its insertion order are its own
    let mut twin = Project::fixture("product-demo");
    twin.sync();
    let writes = ["annotate", "upsert_concept", "link_nodes", "list_repos"];
    for tool in tool_names().iter().filter(|t| !writes.contains(&t.as_str())) {
        for id in ids.iter().step_by(4) {
            let arguments = json!({ "target": id, "targets": [id], "entry_point": id, "query": id, "base_snapshot": "none" });
            let first = without_clock(project.call(tool, arguments.clone()));
            assert_eq!(first, without_clock(project.call(tool, arguments.clone())), "{tool} {id}");
            let elsewhere = without_clock(twin.call(tool, arguments));
            assert_eq!(context_free(&first), context_free(&elsewhere), "{tool} {id} in a second copy");
        }
    }
}

/// The answer without the path of the project, which differs between copies
fn context_free(response: &str) -> String {
    let response: Value = serde_json::from_str(response).unwrap();
    answer(&response).map_or_else(|error| error, |answer| answer["data"].to_string())
}

//! What code shares with the outside: routes, tables, events, designs and tickets.

use crate::support::*;
use cartographer_graph::{context_pack, extract_framework_boundaries, generate_deterministic_summaries, trace_flow, ContextIntent};
use cartographer_parser::index_repository;
use cartographer_store::{EdgeKind, GraphStore, NodeKind};
use serde_json::Value;
use std::collections::BTreeSet;
use tempfile::tempdir;

/// The files as a project, and its graph
fn graph_of(files: &[(&str, &str)]) -> (Project, GraphStore) {
    let project = Project::new(files);
    let store = fresh_index(&project.root);
    (project, store)
}

const HANDLER: &str = r#"
export function registerRoutes(app: any) {
  app.post("/api/orders", createOrder);
}
export function createOrder(db: any, bus: any) {
  db.query("INSERT INTO orders (id) VALUES (1)");
  bus.emit("order.created");
}
"#;

const RUST_TEST_WITH_FIXTURE: &str = r##"
#[test]
fn indexes_an_express_app() {
    let src = r#"
app.get("/api/ghost", handler);
app.post("/api/orders", handler);
fetch("/api/ghost-call");
db.query("SELECT id FROM ghost_table");
bus.emit("ghost.event");
"#;
    let inline = "app.delete(\"/api/ghost-inline\", handler);";
    // app.put("/api/ghost-comment", handler);
    assert!(!src.is_empty() && !inline.is_empty());
}
"##;

#[test]
fn quoted_source_in_test_fixtures_is_not_indexed_as_real_boundaries() {
    let (_project, store) = graph_of(&[
        ("api/orders.ts", HANDLER),
        ("a_tests/orders_test.rs", RUST_TEST_WITH_FIXTURE),
    ]);

    assert_eq!(names(&store, NodeKind::Route), set(&["POST /api/orders"]));
    assert_eq!(names(&store, NodeKind::Table), set(&["orders"]));
    assert_eq!(names(&store, NodeKind::Event), set(&["order.created"]));
    // `a_tests/` sorts first, but the route belongs to the file that serves it
    let route = store.list_nodes_by_kind(&NodeKind::Route).unwrap().remove(0);
    assert_eq!((route.file_path.as_str(), route.start_line), ("api/orders.ts", 3));
}

#[test]
fn a_test_client_calls_routes_and_does_not_serve_them() {
    let test = "import request from \"supertest\";\n\
        test(\"lists\", () => request(app).get(\"/api/orders\").expect(200));\n\
        test(\"unknown\", () => request(app).get(\"/api/missing\").expect(404));\n\
        app.get(\"/api/stub\", stubHandler);\n";
    let server = "export function register(app: any) {\n  app.get(\"/api/orders\", list);\n}\n";
    let (_project, store) = graph_of(&[("api/orders.ts", server), ("a_tests/orders.test.ts", test)]);

    let route_edges = rows(&store, "SELECT src_id || ' ' || kind || ' ' || dst_id FROM edges WHERE dst_id LIKE 'route::%'");
    assert_eq!(
        route_edges,
        set(&[
            "function::api/orders.ts::register EXPOSES_ROUTE route::GET /api/orders",
            "file::a_tests/orders.test.ts CALLS_ROUTE route::GET /api/orders",
            "file::a_tests/orders.test.ts CALLS_ROUTE route::GET /api/missing",
            "file::a_tests/orders.test.ts EXPOSES_ROUTE route::GET /api/stub",
        ])
    );
}

#[test]
fn sql_words_in_prose_and_imports_are_not_tables() {
    let (_project, store) = graph_of(&[(
        "web/list.ts",
        r#"
import { select } from "d3-selection";
export function load(db: any) {
  toast("Select a value from the list");
  db.query("SELECT id FROM public.users");
  db.query('UPDATE "carts" SET total = 1');
}
"#,
    )]);
    assert_eq!(names(&store, NodeKind::Table), set(&["carts", "users"]));
}

#[test]
fn truncate_writes_the_table() {
    let dir = tempdir().unwrap();
    write(dir.path(), "a.ts", "export function reset() { return db.query('TRUNCATE TABLE orders, carts'); }\n");
    let written = edges(&fresh_index(dir.path()), &[EdgeKind::WritesTable]);
    assert_eq!(written.len(), 2, "{written:?}");
}

#[test]
fn decorators_lead_to_their_function() {
    let dir = tempdir().unwrap();
    write(dir.path(), "a.py", r#"
@app.get(
    "/multi/{id}",
    response_model=dict,  # a ) in a comment
)
def multi(id): return {}

@app.get("/stacked")
@requires_auth
# why this is here
@cached(ttl=5)
def stacked(): return {}

def factory():
    @app.get("/nested")
    def nested(): return {}
    return nested
"#);
    write(dir.path(), "B.cs", "class B {\n  [Authorize]\n  [HttpGet(\"/cs\")]\n  [Produces(\"text/plain\")]\n  public string Cs() { return \"\"; }\n}\n");
    write(dir.path(), "C.java", "class C {\n  @Auth\n  @GetMapping(\"/java\")\n  @Cached\n  public String java() { return \"\"; }\n}\n");
    let found = edges(&fresh_index(dir.path()), &[EdgeKind::ExposesRoute]);
    for (handler, route) in [
        ("a.py::multi", "GET /multi/{id}"),
        ("a.py::stacked", "GET /stacked"),
        ("nested", "GET /nested"),
        ("Cs", "GET /cs"),
        ("java", "GET /java"),
    ] {
        assert!(
            found.iter().any(|e| e.ends_with(&format!("{handler} -> route::{route}"))),
            "{handler} for {route} in {found:#?}"
        );
    }
}

#[test]
fn next_js_routes_are_found_wherever_the_router_finds_them() {
    let dir = tempdir().unwrap();
    for (file, source) in [
        ("app/webhooks/stripe/route.ts", "export async function POST() {}\n"),
        ("app/api/docs/[[...slug]]/route.ts", "export function GET() {}\n"),
        ("apps/web/src/app/(shop)/@modal/cart/route.ts", "export const PUT = withAuth(async () => 1);\n"),
        ("app/api/auth/route.ts", "import { h } from './h';\nexport { h as GET, h as POST };\n"),
        ("app/api/v5/route.ts", "export const { GET, POST } = handlers;\n"),
        ("app/api/private/route.ts", "function DELETE() {}\nexport function helper() {}\n"),
        ("app/_lib/route.ts", "export function GET() {}\n"),
        ("src/route.ts", "export function GET() {}\n"),
        ("ui.ts", "export function load() {\n  fetch('/api/docs');\n  fetch('/api/docs/a/b');\n  fetch('/webhooks/stripe', { method: 'POST' });\n}\n"),
    ] {
        write(dir.path(), file, source);
    }
    let store = fresh_index(dir.path());
    let served: BTreeSet<String> = store
        .list_nodes_by_kind(&NodeKind::Route)
        .unwrap()
        .into_iter()
        .map(|n| n.name)
        .collect();
    let expected = [
        "GET /api/auth", "GET /api/docs/*slug?", "GET /api/v5", "POST /api/auth", "POST /api/v5",
        "POST /webhooks/stripe", "PUT /cart",
    ];
    assert_eq!(served, expected.map(String::from).into());
    let calls = store.list_edges_by_kind(&EdgeKind::CallsRoute).unwrap();
    let docs = calls.iter().filter(|e| e.dst_id == "route::GET /api/docs/*slug?").count();
    assert_eq!((calls.len(), docs), (3, 2));
}

#[test]
fn nest_js_and_pages_api_routes_lead_to_their_handlers() {
    let dir = tempdir().unwrap();
    for (file, source) in [
        ("src/orders.controller.ts", "import { Controller, Get, Post } from '@nestjs/common';\n\
            @Controller('orders')\nexport class OrdersController {\n\
            constructor(private readonly db: Db) {}\n\
            @Get(':id')\n  @UseGuards(Auth)\n  findOne() { return 1; }\n\
            @Post()\n  create() { return 2; }\n}\n"),
        ("src/users.controller.ts", "import { Controller, Post } from '@nestjs/common';\n\
            @Controller('users')\nexport class UsersController {\n  @Post()\n  create() {}\n}\n"),
        ("pages/api/carts/[id].ts", "async function handler(req, res) {}\nexport default withAuth(handler);\n"),
        ("pages/api/health.ts", "export default (req, res) => res.json({});\n"),
        ("pages/api/health.test.ts", "export default function t() {}\n"),
        ("ui.ts", "export function load() {\n  fetch('/orders/12');\n  fetch('/api/carts/7', { method: 'DELETE' });\n}\n"),
    ] {
        write(dir.path(), file, source);
    }
    let store = fresh_index(dir.path());
    let expected = [
        "file::pages/api/health.ts -> route::ANY /api/health",
        "function::pages/api/carts/[id].ts::handler -> route::ANY /api/carts/:id",
        "method::src/orders.controller.ts::OrdersController::create -> route::POST /orders",
        "method::src/orders.controller.ts::OrdersController::findOne -> route::GET /orders/:id",
        "method::src/users.controller.ts::UsersController::create -> route::POST /users",
    ];
    assert_eq!(edges(&store, &[EdgeKind::ExposesRoute]), expected.map(String::from).into());
    let calls = edges(&store, &[EdgeKind::CallsRoute]);
    assert!(calls.iter().any(|e| e.ends_with("route::GET /orders/:id")), "{calls:?}");
    assert!(calls.iter().any(|e| e.ends_with("route::ANY /api/carts/:id")), "{calls:?}");
}

// ---- A click on its way through the project

#[test]
fn a_request_leads_through_its_route_to_tables_and_events() {
    let (project, _) = graph_of(&[
        ("web/client.ts", "export async function submitOrder(payload: any) {\n  return axios.post(\"/api/orders\", payload);\n}\n"),
        (
            "api/orders.ts",
            r#"
export function saveOrderRecord(order: any) {
  const check = "SELECT id, stock FROM inventory WHERE sku = $1";
  const ins = "INSERT INTO orders (id, total) VALUES ($1, $2)";
  eventBus.publish("order.created", order);
  return { check, ins };
}

export function registerOrderRoutes(app: any) {
  app.post("/api/orders", (req: any) => {
    return saveOrderRecord(req.body);
  });
}

export function startWorkers(eventBus: any) {
  eventBus.subscribe("order.created", (evt: any) => evt);
}
"#,
        ),
    ]);
    let mut store = GraphStore::open_in_memory().unwrap();
    index_repository(&project.root, &mut store, false).unwrap();
    let found = extract_framework_boundaries(&project.root, &mut store).unwrap();
    assert_eq!((found.routes_found, found.tables_found, found.events_found), (1, 2, 1));
    assert!(found.framework_edges_added >= 6, "{found:?}");
    generate_deterministic_summaries(&mut store).unwrap();

    let links = rows(&store, "SELECT kind || ' ' || dst_id || ' ' || provenance FROM edges");
    for link in [
        "CALLS_ROUTE route::POST /api/orders",
        "EXPOSES_ROUTE route::POST /api/orders",
        "READS_TABLE table::inventory",
        "WRITES_TABLE table::orders",
        "PUBLISHES_EVENT event::order.created",
        "SUBSCRIBES_EVENT event::order.created",
    ] {
        assert!(links.contains(&format!("{link} FRAMEWORK_RULE")), "{link}: {links:#?}");
    }
    let flow = trace_flow(&store, "registerOrderRoutes", 5).unwrap();
    let reached: Vec<&str> = flow.steps.iter().map(|s| s.symbol.node_id.as_str()).collect();
    for step in ["route::POST /api/orders", "function::api/orders.ts::saveOrderRecord", "table::orders", "event::order.created"] {
        assert!(reached.contains(&step), "{step}: {reached:?}");
    }
    let pack = context_pack(&store, "saveOrderRecord", ContextIntent::Debug, 1500).unwrap();
    let summary = &pack.target.summary;
    assert!(summary.contains("reads table inventory") && summary.contains("writes table orders"), "{summary}");
    assert!(pack.framework_links.len() >= 3);
}

#[test]
fn the_fixtures_have_routes_and_tables() {
    for (folder, has_tables) in [("ts", false), ("python", true)] {
        let store = fresh_index(&workspace_root().join("fixtures/polyglot").join(folder));
        assert!(!store.locate("/api/", Some(&NodeKind::Route), 5).unwrap().is_empty(), "{folder}");
        assert!(!has_tables || !names(&store, NodeKind::Table).is_empty(), "{folder}");
    }
}

#[test]
fn routes_and_queries_over_several_lines_are_read() {
    let (_project, store) = graph_of(&[
        (
            "src/server.ts",
            r#"
export function registerRoutes(app: any, db: any) {
  app.post(
    "/api/v1/multiline-orders",
    createOrderHandler
  );
  db.query(`
    SELECT id, total
    FROM multiline_orders
    WHERE id = 1
  `);
  db.query(`
    UPDATE
      multiline_audit
    SET synced = 1
  `);
}
export function createOrderHandler() {}
"#,
        ),
        (
            "app/api/orders/[id]/route.ts",
            "export async function GET(req: Request) { return new Response('ok'); }\nexport async function DELETE(req: Request) { return new Response('deleted'); }\n",
        ),
        (
            "web/client.ts",
            "export const loadOrder = (m: Map<string,string>) => fetch(`/api/orders/${m.get(`id`)}`);\nexport const loadDetails = (m: Map<string,string>) => fetch(`/api/orders/${m.get(`id`)}/details`);\n",
        ),
    ]);
    let routes = names(&store, NodeKind::Route);
    for route in ["POST /api/v1/multiline-orders", "GET /api/orders/:id", "DELETE /api/orders/:id"] {
        assert!(routes.contains(route), "{route}: {routes:?}");
    }
    assert!(routes.iter().any(|route| route.ends_with("/details")), "the inner backticks do not end the URL: {routes:?}");
    let calls = edges(&store, &[EdgeKind::CallsRoute]);
    assert!(calls.iter().any(|call| call.contains("loadOrder -> route::GET /api/orders/:id")), "{calls:?}");
    let tables = names(&store, NodeKind::Table);
    assert!(tables.contains("multiline_orders") && tables.contains("multiline_audit"), "{tables:?}");
}

#[test]
fn only_a_router_serves_a_route_and_an_ambiguous_name_has_no_link() {
    let (project, _) = graph_of(&[
        (".cartographer/config.yaml", "index:\n  max_file_bytes: 512\ntickets:\n  diff_hunk_commits: 50\n"),
        ("mod_a/big.ts", &format!("export function hugeSkipped() {{ return \"{}\"; }}\n", "x".repeat(600))),
        ("mod_a/a.ts", "export function parse(s: string) { return s.trim(); }\n"),
        ("mod_b/b.ts", "export function parse(s: string) { return s.length; }\n"),
        (
            "mod_c/c.ts",
            r#"
export function runApi(app: any, cache: Map<string, any>, headers: any) {
  const v1 = cache.get("/internal/key");
  const v2 = headers.get("/x-token");
  const parsed = parse(v1);
  app.get("/api/orders", () => parsed + v2);
}
"#,
        ),
    ]);
    let mut store = GraphStore::open_in_memory().unwrap();
    index_repository(&project.root, &mut store, false).unwrap();
    assert_eq!(extract_framework_boundaries(&project.root, &mut store).unwrap().routes_found, 1);
    assert_eq!(names(&store, NodeKind::Route), set(&["GET /api/orders"]));
    assert!(store.locate("hugeSkipped", None, 5).unwrap().is_empty(), "larger than `index.max_file_bytes`");
    let calls = edges(&store, &[EdgeKind::Calls]);
    assert!(!calls.iter().any(|call| call.contains("runApi") && call.contains("::parse")), "{calls:?}");
}

/// Two files hold the links of one screen, so an edit of the screen must not drop those of the other file
#[test]
fn an_edit_keeps_the_design_the_route_and_the_table_of_a_screen() {
    let page = "export function submitOrder() {\n  return fetch(\"/api/orders\", { method: \"POST\" });\n}\n\nexport function CheckoutPage() {\n  return <button data-testid=\"pay-now-btn\" onClick={submitOrder}>Pay Now</button>;\n}\n";
    let project = Project::new(&[
        ("web/CheckoutPage.tsx", page),
        (
            "web/CheckoutPage.figma.tsx",
            "import figma from \"@figma/code-connect\";\nimport { CheckoutPage } from \"./CheckoutPage\";\nfigma.connect(CheckoutPage, \"https://www.figma.com/design/abc123XYZ/Shop?node-id=10-20\");\n",
        ),
        (
            "api/orders.ts",
            r#"export function handleOrder(app: any, db: any) {
  app.post("/api/orders", () => {
    // @ticket ENG-401
    return db.query("INSERT INTO orders VALUES (1)");
  });
}
export function tinyHelper() { return 1; }

// @ticket ENG-402
// Leading multi-line doc comment
export function refundOrder() {
  return true;
}
"#,
        ),
    ]);
    let run = |args: &[&str]| -> Value {
        let (code, out, err) = cartographer(&project.root, args, &[]);
        assert_eq!(code, 0, "{args:?}: {err}");
        serde_json::from_str(&out).unwrap()
    };
    run(&["index", "--no-git", "--compact"]);
    project.write("web/CheckoutPage.tsx", page.replace("  return fetch", "  // touched\n  return fetch"));

    let trace = run(&["trace-ux", "Pay Now", "--compact"]);
    let kinds = listed_field(&trace["steps"], "kind");
    assert!(["route", "table"].iter().all(|kind| kinds.iter().any(|k| k == kind)), "{trace}");
    let store = GraphStore::open(&project.root.join(".cartographer/graph.db")).unwrap();
    let designs = edges(&store, &[EdgeKind::DesignedIn]);
    assert_eq!(designs, set(&["ui_surface::web/CheckoutPage.tsx -> design_comp::figma::abc123XYZ:10:20"]));

    // A comment belongs to the function around it, or to the one below it
    let tickets = edges(&store, &[EdgeKind::TrackedBy]);
    let has = |link: &str| tickets.contains(&format!("function::api/orders.ts::{link}"));
    assert!(has("handleOrder -> ticket::ENG-401") && has("refundOrder -> ticket::ENG-402"), "{tickets:?}");
    assert!(!has("tinyHelper -> ticket::ENG-401"), "{tickets:?}");

    let note = run(&["annotate", "refundOrder", "--body", "Verify the idempotency key first", "--kind", "adr", "--compact"]);
    assert_eq!(note["target_id"], "function::api/orders.ts::refundOrder");
    let pack = run(&["context", "refundOrder", "--compact"]);
    assert_eq!(column(&pack, "annotations", "body"), ["Verify the idempotency key first"]);
}

use cartographer_store::{
    unix_now, Edge, EdgeKind, ExternalLink, GraphStore, Node, NodeKind, Provenance, SCHEMA_VERSION,
};
use tempfile::tempdir;

#[test]
fn phase_p1_backtest_v1_to_v2_lossless_schema_migration() {
    let dir = tempdir().unwrap();
    let db_path = dir.path().join("legacy_v1.db");

    // Seed a DB and simulate a pre-v2 schema (drop external_links + set schema_version='1').
    {
        let mut store = GraphStore::open(&db_path).unwrap();
        store
            .upsert_nodes(&[
                Node::new("client_base", NodeKind::Class, "BaseClient", "client::BaseClient", "client.py", 10, 35),
                Node::new("client_client", NodeKind::Class, "Client", "client::Client", "client.py", 40, 120),
                Node::new("models_request", NodeKind::Class, "Request", "models::Request", "models.py", 15, 45),
                Node::new("models_response", NodeKind::Class, "Response", "models::Response", "models.py", 55, 90),
                Node::new("transport_http", NodeKind::Class, "HTTPTransport", "transport::HTTPTransport", "transport.py", 25, 60),
                Node::new("config_timeout", NodeKind::Class, "Timeout", "config::Timeout", "config.py", 12, 30),
            ])
            .unwrap();
        store
            .upsert_edges(&[
                Edge::new("client_client", "client_base", EdgeKind::Extends, Provenance::AstExtracted, 1.0, 40),
                Edge::new("client_client", "models_request", EdgeKind::Calls, Provenance::AstExtracted, 1.0, 55),
                Edge::new("client_client", "models_response", EdgeKind::Calls, Provenance::AstExtracted, 1.0, 62),
                Edge::new("client_client", "transport_http", EdgeKind::Calls, Provenance::AstExtracted, 1.0, 70),
                Edge::new("client_client", "config_timeout", EdgeKind::Imports, Provenance::AstExtracted, 1.0, 42),
                Edge::new("transport_http", "models_response", EdgeKind::Calls, Provenance::AstExtracted, 1.0, 35),
            ])
            .unwrap();
        store.conn().execute("DROP TABLE external_links", []).unwrap();
        store.set_meta("schema_version", "1").unwrap();
        assert_eq!(store.get_meta("schema_version").unwrap().as_deref(), Some("1"));
    }

    // Reopening migrates transparently to the current schema.
    let store = GraphStore::open(&db_path).unwrap();
    assert_eq!(
        store.get_meta("schema_version").unwrap().as_deref(),
        Some(SCHEMA_VERSION.to_string().as_str())
    );
    let stats = store.stats().unwrap();
    assert_eq!(stats.nodes, 6);
    assert_eq!(stats.edges, 6);
    assert!(!store.locate("Client", None, 5).unwrap().is_empty());
    // Newly migrated external_links table is immediately queryable
    assert!(store.list_external_links(None).unwrap().is_empty());
}

#[test]
fn phase_p1_forward_provider_agnostic_product_design_and_ticket_ontology() {
    let mut store = GraphStore::open_in_memory().unwrap();

    let feat = Node::new(
        "feature::checkout-express",
        NodeKind::Feature,
        "Express Checkout",
        "feature::checkout-express",
        ".cartographer/product.yaml",
        1,
        1,
    );
    let mut btn = Node::new(
        "ui::button::pay-now-btn",
        NodeKind::UiElement,
        "Pay Now",
        "ui::CheckoutPage::Pay Now",
        "web/CheckoutPage.tsx",
        24,
        24,
    );
    btn.summary = "Primary checkout submit button".into();

    let proto_claude = Node::new(
        "proto::claude_artifact::prototypes/checkout.artifact.html",
        NodeKind::Prototype,
        "Checkout Claude Artifact",
        "proto::claude_artifact::checkout",
        "prototypes/checkout.artifact.html",
        1,
        80,
    );
    let mut ticket_lark = Node::new(
        "ticket::LARK-88",
        NodeKind::Ticket,
        "LARK-88",
        "ticket::lark_bitable::LARK-88",
        ".cartographer/tickets.json",
        0,
        0,
    );
    ticket_lark.docstring = "Ensure idempotent Stripe charge when Pay Now clicked twice".into();

    store
        .upsert_nodes(&[feat, btn, proto_claude, ticket_lark])
        .unwrap();
    store
        .upsert_edges(&[
            Edge::new(
                "ui::button::pay-now-btn",
                "feature::checkout-express",
                EdgeKind::ImplementsFeature,
                Provenance::ProductManifest,
                1.0,
                24,
            ),
            Edge::new(
                "ui::button::pay-now-btn",
                "proto::claude_artifact::prototypes/checkout.artifact.html",
                EdgeKind::DesignedIn,
                Provenance::DesignSync,
                0.95,
                24,
            ),
            Edge::new(
                "feature::checkout-express",
                "ticket::LARK-88",
                EdgeKind::TrackedBy,
                Provenance::TicketSync,
                1.0,
                1,
            ),
        ])
        .unwrap();

    // Store external_links for multiple providers (Lark Bitable, Framer, Figma Free)
    let now = unix_now();
    store
        .upsert_external_links(&[
            ExternalLink {
                id: "ext::lark::LARK-88".into(),
                node_id: "ticket::LARK-88".into(),
                provider: "lark_bitable".into(),
                external_id: "LARK-88".into(),
                title: "Double-click charge prevention".into(),
                status: "in_progress".into(),
                priority: "P0".into(),
                epic: "Checkout v2".into(),
                url: "https://example.larksuite.com/base/app123?record=rec88".into(),
                metadata_json: "{}".into(),
                updated_at: now,
            },
            ExternalLink {
                id: "ext::framer::checkout".into(),
                node_id: "ui::button::pay-now-btn".into(),
                provider: "framer".into(),
                external_id: "checkout-demo".into(),
                title: "Checkout Framer Prototype".into(),
                status: "active".into(),
                priority: String::new(),
                epic: String::new(),
                url: "https://checkout-demo.framer.website/pay".into(),
                metadata_json: "{}".into(),
                updated_at: now,
            },
        ])
        .unwrap();

    // FTS5 immediately searches across UI labels, prototype names, and Lark ticket descriptions
    assert!(!store.locate("Pay Now", Some(&NodeKind::UiElement), 5).unwrap().is_empty());
    assert!(!store.locate("idempotent Stripe", Some(&NodeKind::Ticket), 5).unwrap().is_empty());
    assert_eq!(store.list_external_links(Some("ticket::LARK-88")).unwrap()[0].external_id, "LARK-88");
    assert_eq!(store.list_external_links(Some("ui::button::pay-now-btn")).unwrap()[0].provider, "framer");
}

/// Tables and indexes with their columns, except for the search index, which has internal tables of its own.
fn layout(store: &GraphStore) -> Vec<String> {
    let sql = "SELECT format('%s %s.%s %s', s.type, s.name, c.name, coalesce(c.dflt_value, ''))
               FROM sqlite_schema s, pragma_table_xinfo(s.name) c WHERE s.type = 'table' AND s.name NOT LIKE '%fts%'
               UNION ALL SELECT format('%s %s %s', type, name, sql) FROM sqlite_schema WHERE type != 'table'
               ORDER BY 1";
    let mut stmt = store.conn().prepare(sql).unwrap();
    let rows = stmt.query_map([], |r| r.get(0)).unwrap();
    rows.collect::<Result<_, _>>().unwrap()
}

#[test]
fn the_released_schema_is_upgraded_in_one_step() {
    let dir = tempdir().unwrap();
    let db = dir.path().join("graph.db");
    let mut store = GraphStore::open(&db).unwrap();
    store.upsert_nodes(&[Node::new("fn::a", NodeKind::Function, "a", "a", "a.ts", 1, 1)]).unwrap();
    store
        .conn()
        .execute_batch(
            "ALTER TABLE files DROP COLUMN disk_stamp;
             DROP TABLE unresolved_calls;
             CREATE INDEX idx_nodes_community ON nodes(community_id);
             CREATE INDEX idx_ext_provider_id ON external_links(provider, external_id);
             UPDATE meta SET value = '3' WHERE key = 'schema_version';",
        )
        .unwrap();
    drop(store);

    let upgraded = GraphStore::open(&db).unwrap();
    assert_eq!(layout(&upgraded), layout(&GraphStore::open_in_memory().unwrap()));
    assert_eq!(upgraded.get_meta("schema_version").unwrap(), Some(SCHEMA_VERSION.to_string()));
    assert_eq!(upgraded.list_nodes().unwrap().len(), 1);
}

#[test]
fn a_newer_schema_keeps_its_number() {
    let dir = tempdir().unwrap();
    let db = dir.path().join("graph.db");
    let newer = (SCHEMA_VERSION + 1).to_string();
    GraphStore::open(&db).unwrap().set_meta("schema_version", &newer).unwrap();
    assert_eq!(GraphStore::open(&db).unwrap().get_meta("schema_version").unwrap(), Some(newer));
}

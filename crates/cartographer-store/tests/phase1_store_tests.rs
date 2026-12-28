use cartographer_store::{
    unix_now, Annotation, Community, Edge, EdgeKind, FileRecord, GraphStore, Node, NodeKind,
    Provenance,
};
use std::sync::{Arc, Barrier};
use std::thread;
use std::time::Instant;
use tempfile::tempdir;

#[test]
fn phase1_store_neighborhood_and_scale_latency() {
    // Verify WAL mode, FTS5 exact lookup, and 2-hop traversal on a small seeded graph.
    let dir = tempdir().unwrap();
    let mut store = GraphStore::open(&dir.path().join("neighborhood.db")).unwrap();

    let mut nodes = vec![
        Node::new("client_base", NodeKind::Class, "BaseClient", "client::BaseClient", "client.py", 10, 35),
        Node::new("client_client", NodeKind::Class, "Client", "client::Client", "client.py", 40, 120),
        Node::new("client_send", NodeKind::Method, "send", "client::Client::send", "client.py", 80, 110),
        Node::new("models_request", NodeKind::Class, "Request", "models::Request", "models.py", 15, 45),
        Node::new("models_response", NodeKind::Class, "Response", "models::Response", "models.py", 55, 90),
        Node::new("transport_base", NodeKind::Class, "BaseTransport", "transport::BaseTransport", "transport.py", 5, 20),
        Node::new("transport_http", NodeKind::Class, "HTTPTransport", "transport::HTTPTransport", "transport.py", 25, 60),
        Node::new("config_timeout", NodeKind::Class, "Timeout", "config::Timeout", "config.py", 12, 30),
    ];
    for (idx, n) in nodes.iter_mut().enumerate() {
        n.community_id = Some(if idx < 5 { "c0".into() } else { "c1".into() });
    }
    let edges = vec![
        Edge::new("client_client", "client_base", EdgeKind::Extends, Provenance::AstExtracted, 1.0, 40),
        Edge::new("client_client", "client_send", EdgeKind::Contains, Provenance::AstExtracted, 1.0, 80),
        Edge::new("client_send", "models_request", EdgeKind::Calls, Provenance::AstExtracted, 1.0, 85),
        Edge::new("client_send", "models_response", EdgeKind::Calls, Provenance::AstExtracted, 1.0, 92),
        Edge::new("client_send", "transport_http", EdgeKind::Calls, Provenance::AstExtracted, 1.0, 95),
        Edge::new("client_client", "config_timeout", EdgeKind::Imports, Provenance::AstExtracted, 1.0, 42),
        Edge::new("transport_http", "transport_base", EdgeKind::Extends, Provenance::AstExtracted, 1.0, 25),
        Edge::new("models_response", "models_request", EdgeKind::Calls, Provenance::AstExtracted, 1.0, 60),
        Edge::new("transport_http", "models_response", EdgeKind::Calls, Provenance::AstExtracted, 1.0, 35),
        Edge::new("client_base", "config_timeout", EdgeKind::Imports, Provenance::AstExtracted, 1.0, 18),
    ];
    store
        .replace_communities(&[
            Community { id: "c0".into(), parent_id: None, level: 0, name: "Client".into(), summary: String::new(), cohesion: 0.8, node_count: 5 },
            Community { id: "c1".into(), parent_id: None, level: 0, name: "Transport".into(), summary: String::new(), cohesion: 0.7, node_count: 3 },
        ])
        .unwrap();
    store.upsert_nodes(&nodes).unwrap();
    store.upsert_edges(&edges).unwrap();

    let stats = store.stats().unwrap();
    assert_eq!(stats.journal_mode.to_ascii_lowercase(), "wal");
    assert_eq!(stats.nodes, 8);
    assert_eq!(stats.edges, 10);
    assert_eq!(stats.communities, 2);

    let hits = store.locate("Client", None, 10).unwrap();
    assert!(
        hits.iter().any(|h| h.node.name == "Client"),
        "exact Client node missing from FTS5 hits"
    );
    let rev = store.traverse_reverse("client_client", 2).unwrap();
    let fwd = store.traverse_forward("client_client", 2).unwrap();
    assert!(
        rev.len() + fwd.len() >= 5,
        "Client should have a rich 2-hop neighborhood, got {}",
        rev.len() + fwd.len()
    );

    // Synthetic 1,800-node / 3,598-edge scale benchmark verifying WAL + FTS5 <50ms latency
    let mut scale_store = GraphStore::open(&dir.path().join("scale_1800.db")).unwrap();
    let mut nodes = Vec::with_capacity(1800);
    let mut edges = Vec::with_capacity(3600);
    for i in 0..1800usize {
        let fpath = format!("src/mod_{}.rs", i % 60);
        let name = if i == 42 {
            "ServiceHandler".to_string()
        } else {
            format!("symbol_{i}")
        };
        nodes.push(Node::new(
            format!("fn::{i}"),
            NodeKind::Function,
            name,
            format!("mod_{}::fn_{i}", i % 60),
            fpath,
            (i % 200) as i64 + 1,
            (i % 200) as i64 + 10,
        ));
        if i > 0 {
            edges.push(Edge::new(
                format!("fn::{i}"),
                format!("fn::{}", i - 1),
                EdgeKind::Calls,
                Provenance::AstExtracted,
                1.0,
                i as i64,
            ));
        }
        if i > 10 && i % 2 == 0 {
            edges.push(Edge::new(
                format!("fn::{i}"),
                format!("fn::{}", i % 43),
                EdgeKind::Calls,
                Provenance::AstExtracted,
                1.0,
                i as i64 + 1,
            ));
        }
    }

    let t0 = Instant::now();
    scale_store.upsert_nodes(&nodes).unwrap();
    scale_store.upsert_edges(&edges).unwrap();
    let import_ms = t0.elapsed().as_millis();

    let scale_stats = scale_store.stats().unwrap();
    assert_eq!(scale_stats.nodes, 1800);
    assert!(scale_stats.edges >= 2500);

    let q0 = Instant::now();
    let sh_hits = scale_store.locate("ServiceHandler", None, 10).unwrap();
    let q_us = q0.elapsed().as_micros();
    assert!(!sh_hits.is_empty());
    assert!(
        q_us < 50_000,
        "FTS5 locate on 1800-node graph should take <50ms, took {q_us}us"
    );
    let callers = scale_store.traverse_reverse("fn::42", 2).unwrap();
    assert!(callers.len() >= 10);
    eprintln!(
        "[BACKTEST scale-1800] nodes={} edges={} insert={}ms fts_locate={}us",
        scale_stats.nodes, scale_stats.edges, import_ms, q_us
    );
}

#[test]
fn phase1_forward_wal_concurrent_read_write_stress() {
    let dir = tempdir().unwrap();
    let db_path = dir.path().join("concurrent.db");

    {
        let mut store = GraphStore::open(&db_path).unwrap();
        let file = FileRecord {
            path: "src/seed.rs".into(),
            lang: "rust".into(),
            content_hash: "seed0".into(),
            mtime_ns: 1,
            loc: 20,
            git_churn: 1,
            last_modified_ts: 1,
        };
        let n1 = Node::new(
            "file::src/seed.rs",
            NodeKind::File,
            "seed.rs",
            "src/seed.rs",
            "src/seed.rs",
            1,
            20,
        );
        let n2 = Node::new(
            "fn::src/seed.rs::boot",
            NodeKind::Function,
            "boot",
            "seed::boot",
            "src/seed.rs",
            5,
            15,
        );
        let e = Edge::new(
            &n1.id,
            &n2.id,
            EdgeKind::Contains,
            Provenance::AstExtracted,
            1.0,
            5,
        );
        store.replace_file_graph(&file, &[n1, n2], &[e]).unwrap();
    }

    let barrier = Arc::new(Barrier::new(9));
    let mut handles = Vec::new();

    // 1 writer performing 25 atomic file delta replacements
    {
        let p = db_path.clone();
        let b = Arc::clone(&barrier);
        handles.push(thread::spawn(move || {
            let mut writer = GraphStore::open(&p).unwrap();
            b.wait();
            for i in 0..25 {
                let fpath = format!("src/mod_{}.rs", i % 5);
                let file = FileRecord {
                    path: fpath.clone(),
                    lang: "rust".into(),
                    content_hash: format!("h_{i}"),
                    mtime_ns: i as i64,
                    loc: 30,
                    git_churn: 0,
                    last_modified_ts: 0,
                };
                let fid = format!("file::{fpath}");
                let fn_id = format!("fn::{fpath}::handle_{i}");
                let n1 = Node::new(&fid, NodeKind::File, &fpath, &fpath, &fpath, 1, 30);
                let n2 = Node::new(
                    &fn_id,
                    NodeKind::Function,
                    format!("handle_{i}"),
                    format!("mod::handle_{i}"),
                    &fpath,
                    4,
                    12,
                );
                let e1 = Edge::new(&fid, &fn_id, EdgeKind::Contains, Provenance::AstExtracted, 1.0, 4);
                let e2 = Edge::new(
                    &fn_id,
                    "fn::src/seed.rs::boot",
                    EdgeKind::Calls,
                    Provenance::AstExtracted,
                    1.0,
                    8,
                );
                writer.replace_file_graph(&file, &[n1, n2], &[e1, e2]).unwrap();
            }
        }));
    }

    // 8 concurrent readers issuing FTS5 locate + recursive CTE reverse traversals
    for _ in 0..8 {
        let p = db_path.clone();
        let b = Arc::clone(&barrier);
        handles.push(thread::spawn(move || {
            let reader = GraphStore::open(&p).unwrap();
            b.wait();
            for _ in 0..30 {
                let hits = reader.locate("boot", None, 5).unwrap();
                assert!(!hits.is_empty());
                let _rev = reader.traverse_reverse("fn::src/seed.rs::boot", 2).unwrap();
            }
        }));
    }

    for h in handles {
        h.join().expect("thread panicked during WAL stress test");
    }

    let final_store = GraphStore::open(&db_path).unwrap();
    let stats = final_store.stats().unwrap();
    assert_eq!(stats.files, 6); // seed.rs + 5 rotating mod files
}

#[test]
fn phase1_forward_atomic_file_delta_edit_and_delete() {
    let mut store = GraphStore::open_in_memory().unwrap();
    let file_v1 = FileRecord {
        path: "src/pay.ts".into(),
        lang: "typescript".into(),
        content_hash: "v1".into(),
        mtime_ns: 100,
        loc: 40,
        git_churn: 0,
        last_modified_ts: 0,
    };
    let old_fn = Node::new(
        "fn::src/pay.ts::legacyCharge",
        NodeKind::Function,
        "legacyCharge",
        "pay::legacyCharge",
        "src/pay.ts",
        10,
        20,
    );
    store.replace_file_graph(&file_v1, &[old_fn], &[]).unwrap();
    assert!(!store.locate("legacyCharge", None, 5).unwrap().is_empty());

    // Edit file: rename symbol to modernCharge
    let file_v2 = FileRecord {
        content_hash: "v2".into(),
        mtime_ns: 200,
        ..file_v1.clone()
    };
    let new_fn = Node::new(
        "fn::src/pay.ts::modernCharge",
        NodeKind::Function,
        "modernCharge",
        "pay::modernCharge",
        "src/pay.ts",
        10,
        25,
    );
    store.replace_file_graph(&file_v2, &[new_fn], &[]).unwrap();

    // Old symbol must be gone from FTS5 immediately; new symbol must be searchable
    assert!(store.locate("legacyCharge", None, 5).unwrap().is_empty());
    assert_eq!(store.locate("modernCharge", None, 5).unwrap().len(), 1);

    // Delete file completely
    store.delete_file("src/pay.ts").unwrap();
    assert!(store.locate("modernCharge", None, 5).unwrap().is_empty());
    assert_eq!(store.stats().unwrap().files, 0);
}

#[test]
fn phase1_forward_snapshot_diff_and_yaml_annotations() {
    let dir = tempdir().unwrap();
    let mut store = GraphStore::open(&dir.path().join("g.db")).unwrap();

    let a = Node::new("a", NodeKind::Function, "a", "m::a", "m.py", 1, 5);
    let b = Node::new("b", NodeKind::Function, "b", "m::b", "m.py", 6, 10);
    let c = Node::new("c", NodeKind::Function, "c", "m::c", "m.py", 11, 15);
    store.upsert_nodes(&[a, b, c]).unwrap();
    store
        .upsert_edges(&[
            Edge::new("a", "b", EdgeKind::Calls, Provenance::AstExtracted, 1.0, 2),
            Edge::new("b", "c", EdgeKind::Calls, Provenance::AstExtracted, 1.0, 7),
        ])
        .unwrap();

    store.save_snapshot("v1", "deadbeef").unwrap();

    // Mutate: add direct shortcut a -> c and remove b -> c
    store
        .conn()
        .execute("DELETE FROM edges WHERE src_id = 'b' AND dst_id = 'c'", [])
        .unwrap();
    store
        .upsert_edges(&[Edge::new(
            "a",
            "c",
            EdgeKind::Calls,
            Provenance::AstExtracted,
            1.0,
            3,
        )])
        .unwrap();

    let diff = store.diff_snapshot_against_current("v1").unwrap();
    assert_eq!(diff.added_edges.len(), 1);
    assert_eq!(diff.added_edges[0].src_id, "a");
    assert_eq!(diff.added_edges[0].dst_id, "c");
    assert_eq!(diff.removed_edges.len(), 1);
    assert_eq!(diff.removed_edges[0].src_id, "b");
    assert_eq!(diff.removed_edges[0].dst_id, "c");

    let note = |id: &str| Annotation {
        id: id.into(),
        target_id: "a".into(),
        author: "architect".into(),
        kind: "adr".into(),
        body: "Critical billing entry point — never bypass idempotency key.".into(),
        updated_at: unix_now(),
        other: Default::default(),
    };
    store.replace_annotations(&[note("ann-1"), note("ann-2")], "first").unwrap();
    store.replace_annotations(&[note("ann-2")], "second").unwrap();
    let loaded = store.list_annotations(Some("a")).unwrap();
    assert_eq!((loaded.len(), loaded[0].id.as_str()), (1, "ann-2"));
    assert!(loaded[0].body.contains("idempotency"));
    assert_eq!(store.annotations_version().unwrap().as_deref(), Some("second"));
}

#[test]
fn a_walk_names_the_strongest_link() {
    let mut store = GraphStore::open_in_memory().unwrap();
    let edge = |src: &str, dst: &str, kind| Edge::new(src, dst, kind, Provenance::AstExtracted, 1.0, 1);
    store
        .upsert_edges(&[
            edge("test", "target", EdgeKind::Calls),
            edge("test", "target", EdgeKind::Tests),
            edge("caller", "target", EdgeKind::Contains),
            edge("caller", "target", EdgeKind::Calls),
            edge("target", "caller", EdgeKind::Calls),
            edge("far", "caller", EdgeKind::Uses),
        ])
        .unwrap();
    let reached = store.traverse_reverse("target", 2).unwrap();
    let names: Vec<_> = reached.iter().map(|t| (t.node_id.as_str(), t.depth, t.via_kind.as_str())).collect();
    assert_eq!(names, [("caller", 1, "CALLS"), ("test", 1, "TESTS"), ("far", 2, "USES")]);

    let from = |depth| store.traverse_reverse_from(&["target".into(), "caller".into()], depth).unwrap();
    assert_eq!(from(1).nodes.len(), 2, "members of the set are not their own dependents");
    assert!(!from(1).depth_limited && from(0).depth_limited);
}

#[test]
fn a_kind_is_searched_in_all_matches_and_all_are_counted() {
    let mut store = GraphStore::open_in_memory().unwrap();
    let mut nodes: Vec<Node> = (0..200)
        .map(|i| Node::new(format!("fn::{i:03}"), NodeKind::Function, format!("charge{i}"), "", "a.ts", 1, 1))
        .collect();
    let mut service = Node::new("class::1", NodeKind::Class, "PaymentService", "", "b.ts", 1, 1);
    service.docstring = "How to charge.".into();
    nodes.push(service);
    store.upsert_nodes(&nodes).unwrap();

    let classes = store.locate("charge", Some(&NodeKind::Class), 10).unwrap();
    assert_eq!(classes.iter().map(|h| h.node.id.as_str()).collect::<Vec<_>>(), ["class::1"]);
    for (kind, total) in [(None, 201), (Some(&NodeKind::Class), 1), (Some(&NodeKind::Table), 0)] {
        assert_eq!(store.count_matches("charge", kind).unwrap(), total);
        assert_eq!(store.locate("charge", kind, usize::MAX).unwrap().len(), total);
    }
    // One that only the substring search finds
    assert_eq!((store.count_matches("ayment", None).unwrap(), store.locate("ayment", None, 1).unwrap().len()), (1, 1));
}

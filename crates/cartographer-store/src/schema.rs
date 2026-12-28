use anyhow::Result;
use rusqlite::{Connection, ErrorCode, OptionalExtension, Transaction, TransactionBehavior};
use std::time::{Duration, Instant};

/// The released version before this one is 3. The numbers between were only used during development, and are not
/// given out again.
pub const SCHEMA_VERSION: u32 = 7;

const BUSY_TIMEOUT: Duration = Duration::from_secs(5);

pub fn configure_connection(conn: &mut Connection, is_memory: bool) -> Result<()> {
    conn.pragma_update(None, "foreign_keys", "ON")?;
    conn.busy_timeout(BUSY_TIMEOUT)?;
    // A transaction that reads first and writes later fails at once when another process wrote in
    // between. Taking the write lock at the start waits instead.
    conn.set_transaction_behavior(TransactionBehavior::Immediate);
    conn.pragma_update(None, "temp_store", "MEMORY")?;
    if !is_memory {
        enable_wal(conn)?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;
    }
    Ok(())
}

/// SQLite doesn't apply the busy timeout to this switch.
fn enable_wal(conn: &Connection) -> rusqlite::Result<()> {
    let start = Instant::now();
    loop {
        match conn.pragma_update(None, "journal_mode", "WAL") {
            Err(e) if e.sqlite_error_code() == Some(ErrorCode::DatabaseBusy) && start.elapsed() < BUSY_TIMEOUT => {
                std::thread::sleep(Duration::from_millis(20));
            }
            result => return result,
        }
    }
}

fn stored_schema_version(conn: &Connection) -> Option<u32> {
    let version: Option<String> = conn
        .query_row("SELECT value FROM meta WHERE key = 'schema_version'", [], |r| r.get(0))
        .optional()
        .ok()?;
    version?.parse().ok()
}

/// Creates the schema or upgrades an older one in place. A database that a newer version made is used as it is,
/// because versions so far only add to the schema.
pub fn initialize_schema(conn: &mut Connection) -> Result<()> {
    if stored_schema_version(conn).is_some_and(|version| version >= SCHEMA_VERSION) {
        return Ok(());
    }
    let tx = conn.transaction()?;
    create_schema(&tx)?;
    tx.commit()?;
    Ok(())
}

fn create_schema(conn: &Transaction<'_>) -> Result<()> {
    conn.execute_batch(
        r#"
        CREATE TABLE IF NOT EXISTS meta (
            key TEXT PRIMARY KEY,
            value TEXT NOT NULL
        );

        CREATE TABLE IF NOT EXISTS files (
            path TEXT PRIMARY KEY,
            lang TEXT NOT NULL,
            content_hash TEXT NOT NULL,
            mtime_ns INTEGER NOT NULL DEFAULT 0,
            loc INTEGER NOT NULL DEFAULT 0,
            git_churn INTEGER NOT NULL DEFAULT 0,
            last_modified_ts INTEGER NOT NULL DEFAULT 0,
            enriched_hash TEXT NOT NULL DEFAULT '',
            disk_stamp TEXT NOT NULL DEFAULT ''
        );

        CREATE TABLE IF NOT EXISTS file_refs (
            file_path TEXT NOT NULL,
            ref_kind TEXT NOT NULL,
            src_id TEXT NOT NULL,
            target_name TEXT NOT NULL,
            extra TEXT NOT NULL DEFAULT '',
            line INTEGER NOT NULL DEFAULT 0,
            flags INTEGER NOT NULL DEFAULT 0
        );
        CREATE INDEX IF NOT EXISTS idx_file_refs_file ON file_refs(file_path);
        CREATE INDEX IF NOT EXISTS idx_file_refs_kind ON file_refs(ref_kind);

        CREATE TABLE IF NOT EXISTS unresolved_calls (
            file_path TEXT NOT NULL,
            caller_id TEXT NOT NULL,
            target_name TEXT NOT NULL,
            line INTEGER NOT NULL,
            reason TEXT NOT NULL,
            declared_as TEXT
        );
        CREATE INDEX IF NOT EXISTS idx_unresolved_file ON unresolved_calls(file_path);
        CREATE INDEX IF NOT EXISTS idx_unresolved_target ON unresolved_calls(COALESCE(declared_as, target_name));

        CREATE TABLE IF NOT EXISTS communities (
            id TEXT PRIMARY KEY,
            parent_id TEXT,
            level INTEGER NOT NULL DEFAULT 0,
            name TEXT NOT NULL,
            summary TEXT NOT NULL DEFAULT '',
            cohesion REAL NOT NULL DEFAULT 0.0,
            node_count INTEGER NOT NULL DEFAULT 0
        );

        CREATE TABLE IF NOT EXISTS nodes (
            id TEXT PRIMARY KEY,
            kind TEXT NOT NULL,
            name TEXT NOT NULL,
            qualified_name TEXT NOT NULL,
            file_path TEXT NOT NULL,
            start_line INTEGER NOT NULL DEFAULT 0,
            end_line INTEGER NOT NULL DEFAULT 0,
            signature TEXT NOT NULL DEFAULT '',
            docstring TEXT NOT NULL DEFAULT '',
            summary TEXT NOT NULL DEFAULT '',
            content_hash TEXT NOT NULL DEFAULT '',
            community_id TEXT,
            metrics_json TEXT NOT NULL DEFAULT '{}'
        );

        CREATE INDEX IF NOT EXISTS idx_nodes_file ON nodes(file_path);
        CREATE INDEX IF NOT EXISTS idx_nodes_name ON nodes(name);
        CREATE INDEX IF NOT EXISTS idx_nodes_kind ON nodes(kind);

        CREATE TABLE IF NOT EXISTS edges (
            src_id TEXT NOT NULL,
            dst_id TEXT NOT NULL,
            kind TEXT NOT NULL,
            provenance TEXT NOT NULL,
            confidence REAL NOT NULL DEFAULT 1.0,
            line INTEGER NOT NULL DEFAULT 0,
            metadata_json TEXT NOT NULL DEFAULT '{}',
            PRIMARY KEY (src_id, dst_id, kind, line)
        );

        CREATE INDEX IF NOT EXISTS idx_edges_src_kind ON edges(src_id, kind);
        CREATE INDEX IF NOT EXISTS idx_edges_dst_kind ON edges(dst_id, kind);
        CREATE INDEX IF NOT EXISTS idx_edges_provenance ON edges(provenance);

        CREATE TABLE IF NOT EXISTS snapshots (
            name TEXT PRIMARY KEY,
            git_head TEXT NOT NULL DEFAULT '',
            created_at INTEGER NOT NULL DEFAULT 0
        );

        CREATE TABLE IF NOT EXISTS snapshot_edges (
            snapshot_name TEXT NOT NULL,
            src_id TEXT NOT NULL,
            dst_id TEXT NOT NULL,
            kind TEXT NOT NULL,
            provenance TEXT NOT NULL,
            PRIMARY KEY (snapshot_name, src_id, dst_id, kind),
            FOREIGN KEY (snapshot_name) REFERENCES snapshots(name) ON DELETE CASCADE
        );

        CREATE TABLE IF NOT EXISTS annotations (
            id TEXT PRIMARY KEY,
            target_id TEXT NOT NULL,
            author TEXT NOT NULL DEFAULT 'human',
            kind TEXT NOT NULL DEFAULT 'note',
            body TEXT NOT NULL,
            updated_at INTEGER NOT NULL DEFAULT 0
        );
        CREATE INDEX IF NOT EXISTS idx_annotations_target ON annotations(target_id);

        CREATE TABLE IF NOT EXISTS external_links (
            id TEXT PRIMARY KEY,
            node_id TEXT NOT NULL,
            provider TEXT NOT NULL,
            external_id TEXT NOT NULL,
            title TEXT NOT NULL DEFAULT '',
            status TEXT NOT NULL DEFAULT '',
            priority TEXT NOT NULL DEFAULT '',
            epic TEXT NOT NULL DEFAULT '',
            url TEXT NOT NULL DEFAULT '',
            metadata_json TEXT NOT NULL DEFAULT '{}',
            updated_at INTEGER NOT NULL DEFAULT 0
        );
        CREATE INDEX IF NOT EXISTS idx_ext_node ON external_links(node_id);

        CREATE VIRTUAL TABLE IF NOT EXISTS nodes_fts USING fts5(
            id UNINDEXED,
            name,
            qualified_name,
            signature,
            docstring,
            summary,
            file_path,
            tokenize = "unicode61 tokenchars '_.'"
        );

        CREATE TRIGGER IF NOT EXISTS nodes_ai AFTER INSERT ON nodes BEGIN
            INSERT INTO nodes_fts(rowid, id, name, qualified_name, signature, docstring, summary, file_path)
            VALUES (new.rowid, new.id, new.name, new.qualified_name, new.signature, new.docstring, new.summary, new.file_path);
        END;

        CREATE TRIGGER IF NOT EXISTS nodes_ad AFTER DELETE ON nodes BEGIN
            DELETE FROM nodes_fts WHERE rowid = old.rowid;
        END;

        CREATE TRIGGER IF NOT EXISTS nodes_au AFTER UPDATE ON nodes BEGIN
            DELETE FROM nodes_fts WHERE rowid = old.rowid;
            INSERT INTO nodes_fts(rowid, id, name, qualified_name, signature, docstring, summary, file_path)
            VALUES (new.rowid, new.id, new.name, new.qualified_name, new.signature, new.docstring, new.summary, new.file_path);
        END;
        "#,
    )?;

    // What `CREATE ... IF NOT EXISTS` leaves out in an older database: version 3 has no `disk_stamp`, those before
    // it no `enriched_hash` either
    for column in ["enriched_hash", "disk_stamp"] {
        let mut known = conn.prepare("SELECT 1 FROM pragma_table_info('files') WHERE name = ?1")?;
        if !known.exists([column])? {
            conn.execute(&format!("ALTER TABLE files ADD COLUMN {column} TEXT NOT NULL DEFAULT ''"), [])?;
        }
    }
    // Version 3 had these two, which no query uses
    conn.execute_batch("DROP INDEX IF EXISTS idx_nodes_community; DROP INDEX IF EXISTS idx_ext_provider_id;")?;

    conn.execute(
        "INSERT OR REPLACE INTO meta(key, value) VALUES ('schema_version', ?1)",
        [SCHEMA_VERSION.to_string()],
    )?;
    Ok(())
}

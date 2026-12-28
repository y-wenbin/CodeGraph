//! The notes of `.cartographer/annotations.yaml`, as a copy for queries.

use super::{pending, set_meta_in, GraphStore};
use crate::models::Annotation;
use anyhow::Result;
use rusqlite::{params, Row};

const ANNOTATIONS_VERSION: &str = "annotations_version";
const ANNOTATION_COLUMNS: &str = "id, target_id, author, kind, body, updated_at";

impl GraphStore {
    /// Makes `notes` the only annotations, and remembers `version`, the state of the file they come from.
    pub fn replace_annotations(&mut self, notes: &[Annotation], version: &str) -> Result<()> {
        self.transact(|tx| {
            tx.execute("DELETE FROM annotations", [])?;
            let mut insert = tx.prepare(&format!(
                "INSERT OR REPLACE INTO annotations({ANNOTATION_COLUMNS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6)"
            ))?;
            for note in notes {
                insert.execute(params![note.id, note.target_id, note.author, note.kind, note.body, note.updated_at])?;
            }
            set_meta_in(tx, ANNOTATIONS_VERSION, version)?;
            pending::flag_change(tx)
        })
    }

    /// See [`GraphStore::replace_annotations`]
    pub fn annotations_version(&self) -> Result<Option<String>> {
        self.get_meta(ANNOTATIONS_VERSION)
    }

    /// All of them, or those of one node or community.
    pub fn list_annotations(&self, target_id: Option<&str>) -> Result<Vec<Annotation>> {
        let select = format!("SELECT {ANNOTATION_COLUMNS} FROM annotations");
        match target_id {
            Some(id) => self.query(&format!("{select} WHERE target_id = ?1 ORDER BY updated_at DESC"), [id], row_to_annotation),
            None => self.query(&format!("{select} ORDER BY target_id, updated_at DESC"), [], row_to_annotation),
        }
    }
}

fn row_to_annotation(r: &Row<'_>) -> rusqlite::Result<Annotation> {
    Ok(Annotation {
        id: r.get(0)?,
        target_id: r.get(1)?,
        author: r.get(2)?,
        kind: r.get(3)?,
        body: r.get(4)?,
        updated_at: r.get(5)?,
        other: Default::default(),
    })
}

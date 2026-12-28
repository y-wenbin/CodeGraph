//! What a parsed file says about others, as rows that the index keeps. An update resolves the rows of all
//! files again and parses only the files that changed.

use crate::extract::{file_node_id, ParsedFile};
use cartographer_store::FileRefRecord;

/// The rows of one kind
pub(crate) fn of_kind<'a>(refs: &'a [FileRefRecord], kind: &'static str) -> impl Iterator<Item = &'a FileRefRecord> {
    refs.iter().filter(move |r| r.ref_kind == kind)
}

/// Turns a parsed file's references and private symbols into rows.
pub fn parsed_file_to_refs(pf: &ParsedFile) -> Vec<FileRefRecord> {
    let row = |ref_kind: &str, src_id: &str, target_name: &str, extra: &str, line: i64, flags: i64| FileRefRecord {
        file_path: pf.file.path.clone(),
        ref_kind: ref_kind.to_string(),
        src_id: src_id.to_string(),
        target_name: target_name.to_string(),
        extra: extra.to_string(),
        line,
        flags,
    };
    let imports = pf.imports.iter().map(|i| row("import", &i.scope_id, &i.specifier, &i.bindings.join(","), i.line, 0));
    let heritage =
        pf.heritage.iter().map(|h| row("heritage", &h.child_id, &h.parent_name, "", h.line, h.relation as i64));
    let calls = pf.calls.iter().map(|c| {
        let flags = i64::from(c.is_from_test) | if c.is_local { FileRefRecord::LOCAL } else { 0 };
        row("call", &c.caller_id, &c.callee_name, c.receiver.as_deref().unwrap_or(""), c.line, flags)
    });
    let members = pf.members.iter().map(|m| row("member", &m.id, &m.type_path, "", m.line, 0));
    let facts = pf.facts.iter().map(|f| row(f.kind.as_str(), &f.id, "", &f.type_path, f.line, 0));
    let fields = pf.fields.iter().map(|f| {
        let type_path = f.type_path.as_deref().unwrap_or("");
        row("field", &f.owner_id, &f.name, type_path, f.line, i64::from(f.is_declared))
    });
    let private = pf.private_symbols.iter().map(|p| row("private", &p.id, &p.name, &p.within, p.line, 0));
    let default = pf.default_export.iter().map(|(name, line)| row("default", &file_node_id(&pf.file.path), name, "", *line, 0));
    imports.chain(heritage).chain(calls).chain(members).chain(facts).chain(fields).chain(private).chain(default).collect()
}

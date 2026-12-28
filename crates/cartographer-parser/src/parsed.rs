//! What is read from one file, before anything is known about the others.

use crate::heritage::Relation;
use cartographer_store::{Edge, FileRecord, Node, NodeKind, UnreadLines};

#[derive(Debug, Clone)]
pub struct RawImport {
    /// What the import is written in: the file, or a function or module in it
    pub scope_id: String,
    pub specifier: String,
    /// What the file calls the things it imports: `name`, `n=name` for a renamed one, `n=default`, `n=*`
    /// for the module as a whole, and `*` for everything in it
    pub bindings: Vec<String>,
    pub line: i64,
}

#[derive(Debug, Clone)]
pub struct RawCall {
    pub caller_id: String,
    pub callee_name: String,
    /// `assert.strict` for `assert.strict.equal()`, see [`crate::callee`]. A variable comes with its type where
    /// the code names it: `cart:Cart` for `cart.save()`.
    pub receiver: Option<String>,
    /// A parameter or variable has the name that the call starts with
    pub is_local: bool,
    pub line: i64,
    pub is_from_test: bool,
}

#[derive(Debug, Clone)]
pub struct RawHeritage {
    pub child_id: String,
    pub parent_name: String,
    pub relation: Relation,
    pub line: i64,
}

/// A symbol that belongs to a type, but is written outside of its body: in an `impl` or an extension, with a
/// receiver, or as `Type::method`.
#[derive(Debug, Clone)]
pub struct RawMember {
    pub id: String,
    /// The type as the source names it: `Cart` or `crate::cart::Cart`
    pub type_path: String,
    pub line: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FactKind {
    /// It is a function in a property of an object, a module or a class, which code can change
    Property,
    /// It belongs to its class, and not to the objects of that
    Static,
    /// It returns the type `type_path`
    Returns,
}

impl FactKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Property => "property",
            Self::Static => "static",
            Self::Returns => "returns",
        }
    }
}

/// Something about a symbol that decides which calls can mean it.
#[derive(Debug, Clone)]
pub struct RawFact {
    pub id: String,
    pub kind: FactKind,
    pub type_path: String,
    pub line: i64,
}

/// What the values of a type hold.
#[derive(Debug, Clone)]
pub struct RawField {
    /// The type, or the method that gives it the field
    pub owner_id: String,
    pub name: String,
    /// `None` if the code does not say it
    pub type_path: Option<String>,
    /// The type is stated, and not only that of a value that the field gets
    pub is_declared: bool,
    pub line: i64,
}

/// A symbol that files outside `within` can't use. An empty `within` stands for all other files.
#[derive(Debug, Clone)]
pub struct PrivateSymbol {
    pub id: String,
    pub name: String,
    pub line: i64,
    pub within: String,
}

#[derive(Debug, Clone)]
pub struct ParsedFile {
    pub file: FileRecord,
    pub nodes: Vec<Node>,
    pub local_edges: Vec<Edge>,
    pub imports: Vec<RawImport>,
    pub calls: Vec<RawCall>,
    pub heritage: Vec<RawHeritage>,
    pub members: Vec<RawMember>,
    pub facts: Vec<RawFact>,
    pub fields: Vec<RawField>,
    pub private_symbols: Vec<PrivateSymbol>,
    /// The name and line of what a JavaScript or TypeScript module exports by default
    pub default_export: Option<(String, i64)>,
    pub unread: Option<UnreadLines>,
}

pub fn file_node_id(rel_path: &str) -> String {
    format!("file::{rel_path}")
}

pub fn symbol_node_id(rel_path: &str, scope: &[String], name: &str, kind: &NodeKind) -> String {
    if scope.is_empty() {
        format!("{}::{rel_path}::{name}", kind.as_str())
    } else {
        format!("{}::{rel_path}::{}::{name}", kind.as_str(), scope.join("::"))
    }
}

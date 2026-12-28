//! Links without proof: what a name probably means, and when it is too common to tell.

use crate::lang::Language;
use crate::symbols::{parent_folder, strip_ext, Symbol};
use cartographer_store::{FileRefRecord, UnresolvedReason};

/// Confidence of links without proof: the symbol is named like the receiver, is in this file or a guessed
/// import, is in the same folder, only has the right name, or is one of several.
const NAMED_LIKE_RECEIVER: f64 = 0.72;
pub(crate) const WEAK_EVIDENCE: f64 = 0.70;
const SAME_FOLDER: f64 = 0.65;
const ONLY_ONE_WITH_NAME: f64 = 0.60;
pub(crate) const ONE_OF_SEVERAL: f64 = 0.40;

/// The candidate that `r` probably means and how probable that is. The best one has to pass [`Symbol::refusal`].
/// If it doesn't, there is no link: the second best is no better founded.
pub(crate) fn guess<'a>(
    r: &FileRefRecord,
    receiver: Option<&str>,
    candidates: &[Symbol<'a>],
) -> Result<(Symbol<'a>, f64), UnresolvedReason> {
    let (src_file, name) = (r.file_path.as_str(), r.target_name.as_str());
    let accept = |symbol: &Symbol<'a>, confidence| match symbol.refusal(src_file) {
        Some(reason) => Err(reason),
        None => Ok((*symbol, confidence)),
    };

    if let Some(recv) = receiver {
        if let Some(symbol) = only(candidates, |s| belongs_to(s, recv)) {
            return accept(symbol, NAMED_LIKE_RECEIVER);
        }
        if is_builtin_method(name) {
            return Err(UnresolvedReason::BuiltinMethod);
        }
        // One or two letters are part of almost every path
        let recv_lower = recv.to_ascii_lowercase();
        let mentions = |s: &Symbol| s.id.to_ascii_lowercase().contains(&recv_lower);
        if let Some(symbol) = only(candidates, |s| recv.len() > 2 && mentions(s)) {
            return accept(symbol, NAMED_LIKE_RECEIVER);
        }
        if is_common_name(name) {
            return Err(UnresolvedReason::CommonName);
        }
    }

    let folder = parent_folder(src_file);
    if let Some(symbol) = only(candidates, |s| !folder.is_empty() && parent_folder(s.file) == folder) {
        return accept(symbol, SAME_FOLDER);
    }
    match candidates {
        [symbol] => match accept(symbol, ONLY_ONE_WITH_NAME) {
            Ok(_) if r.ref_kind == "call" && is_common_name(name) => Err(UnresolvedReason::CommonName),
            result => result,
        },
        _ => Err(UnresolvedReason::Ambiguous),
    }
}

/// Whether `owner` names the type or file that holds the symbol: `GraphStore`, `graph_store` and `store` for
/// `method::src/store.rs::GraphStore::open`.
pub(crate) fn belongs_to(symbol: &Symbol, owner: &str) -> bool {
    let file = symbol.file.rsplit('/').next().unwrap_or("");
    symbol.scope.path.split("::").chain([strip_ext(file)]).any(|part| letters(part).eq(letters(owner)))
}

/// Without the differences between `graph_store` and `GraphStore`
fn letters(name: &str) -> impl Iterator<Item = char> + '_ {
    name.chars().filter(|c| *c != '_').flat_map(char::to_lowercase)
}

/// Whether `receiver` ends like the type that holds the symbol: `gateway` for `PaymentGateway` and `userCart`
/// for `Cart`, but not `source` for `SourceText`
pub(crate) fn is_named_like(symbol: &Symbol, receiver: &str) -> bool {
    let (owner, receiver) = (words(symbol.scope.last()), words(receiver));
    let fits = |long: &[String], short: &[String]| short.concat().len() > 2 && long.ends_with(short);
    fits(&owner, &receiver) || fits(&receiver, &owner)
}

/// The one symbol that fits, or `None` if several do.
fn only<'s, 'a>(symbols: &'s [Symbol<'a>], fits: impl Fn(&Symbol<'a>) -> bool) -> Option<&'s Symbol<'a>> {
    let mut fitting = symbols.iter().filter(|s| fits(s));
    let first = fitting.next()?;
    fitting.next().is_none().then_some(first)
}

/// `payment`, `gateway` for `PaymentGateway`, `paymentGateway` and `payment_gateway`.
fn words(name: &str) -> Vec<String> {
    let mut words: Vec<String> = Vec::new();
    let mut is_inside = false;
    for c in name.chars() {
        if !c.is_alphanumeric() {
            is_inside = false;
            continue;
        }
        if c.is_uppercase() || !is_inside {
            words.push(String::new());
        }
        is_inside = true;
        if let Some(word) = words.last_mut() {
            word.extend(c.to_lowercase());
        }
    }
    words
}

/// `Connection` in `Connection::open()`, but not `store`, `CACHE` or `T`. In the other languages such a
/// name can also be an object or a module.
pub(crate) fn names_a_type(family: Option<Language>, receiver: &str) -> bool {
    matches!(
        family,
        Some(Language::Rust | Language::C | Language::Java | Language::CSharp | Language::Php | Language::Swift)
    ) && receiver.starts_with(char::is_uppercase)
        && receiver.contains(char::is_lowercase)
}

/// Methods that strings, collections, iterators and the like have in most languages.
pub(crate) fn is_builtin_method(name: &str) -> bool {
    matches!(
        name.to_ascii_lowercase().as_str(),
        "addall" | "append" | "apply" | "as_str" | "bind" | "call" | "catch" | "clear" | "clone"
            | "collect" | "concat" | "contains" | "containskey" | "count" | "endswith" | "eq"
            | "equals" | "every" | "expect" | "extend" | "filter" | "finally" | "find" | "flatmap"
            | "foreach" | "hash" | "hashcode" | "includes" | "indexof" | "is_empty" | "items"
            | "iter" | "join" | "keys" | "len" | "length" | "lower" | "map" | "next" | "pop"
            | "push" | "reduce" | "replace" | "reverse" | "shift" | "size" | "slice" | "some"
            | "sort" | "splice" | "split" | "startswith" | "strip" | "then" | "to_string"
            | "tolowercase" | "tostring" | "touppercase" | "trim" | "unshift" | "unwrap" | "upper"
            | "values"
    )
}

/// Names that so many projects and libraries use that being the only one here proves nothing.
fn is_common_name(name: &str) -> bool {
    is_builtin_method(name)
        || matches!(
            name.to_ascii_lowercase().as_str(),
            "add" | "assert" | "bool" | "build" | "check" | "close" | "create" | "debug" | "decode"
                | "default" | "delete" | "deserialize" | "dict" | "drop" | "encode" | "err" | "error"
                | "eval" | "exec" | "float" | "fmt" | "format" | "from" | "get" | "handle" | "has"
                | "index" | "info" | "init" | "insert" | "int" | "into" | "list" | "load" | "log"
                | "main" | "mean" | "new" | "ok" | "open" | "parse" | "print" | "println" | "read"
                | "recv" | "remove" | "render" | "require" | "reset" | "run" | "save" | "send"
                | "serialize" | "set" | "setup" | "start" | "stop" | "str" | "sum" | "test" | "tuple"
                | "update" | "validate" | "warn" | "write"
        )
}


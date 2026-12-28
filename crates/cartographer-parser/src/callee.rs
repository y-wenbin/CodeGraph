//! What a call names, read from the syntax tree: `store.cart.save::<T>()` calls `save` on `store.cart`.
//!
//! A receiver is written the same way for every language. `this` is the object around the call, `Self` its type
//! and `super` its parent. Dots go from a value to what it holds, and `::` from a module or type to what is in it,
//! at the end too: `Cart::` in `Cart::open()`. `)` stands for a value that has no name, and `):Cart` for one whose
//! type the code says.

use crate::lang::Language;
use crate::scope::type_of_value;
use crate::tree::{children, last_named_child, line_of, named_children};
use tree_sitter::Node as TsNode;

const UNNAMED: &str = ")";

#[derive(Debug)]
pub(crate) struct Callee<'a> {
    pub name: &'a str,
    pub receiver: Option<String>,
    /// Where the name is. In a chain over several lines, that is not where the call starts.
    pub line: i64,
    /// The name is that of a variable, whatever functions there are: PHP's `$save()`
    pub is_variable: bool,
}

/// The call that `node` is. `None` for other nodes, and for calls of something without a name, such as
/// `handlers[0]()`.
pub(crate) fn callee<'a>(lang: Language, node: TsNode<'a>, source: &'a str) -> Option<Callee<'a>> {
    let field = |name| node.child_by_field_name(name);
    let reader = Reader { lang, source };
    match node.kind() {
        "call" if lang == Language::Ruby => {
            let receiver = field("receiver");
            // `Shop::Cart.new` makes a `Cart`, as `new Cart()` does in other languages
            let class = receiver.filter(|n| matches!(n.kind(), "constant" | "scope_resolution"));
            match (field("method"), class) {
                (Some(method), Some(class)) if reader.text(method) == "new" => reader.named(class),
                (Some(method), _) => Some(reader.call(method, receiver.map(|n| reader.receiver(n)))),
                // `save.()`
                (None, _) => None,
            }
        }
        "call_expression" | "call" | "function_call_expression" | "invocation_expression" => {
            reader.named(field("function").or_else(|| node.named_child(0))?)
        }
        // MATLAB has the call inside of the member
        "function_call" => {
            let owner = node.parent().filter(|parent| parent.kind() == "field_expression").and_then(|p| p.child_by_field_name("object"));
            Some(Callee { receiver: owner.map(|n| reader.receiver(n)), ..reader.named(field("name")?)? })
        }
        "member_call_expression" | "nullsafe_member_call_expression" | "method_invocation" => {
            Some(reader.call(name_in(field("name")?)?, field("object").map(|n| reader.receiver(n))))
        }
        "scoped_call_expression" => Some(reader.call(name_in(field("name")?)?, Some(reader.path(field("scope")?)))),
        "new_expression" | "object_creation_expression" => {
            reader.named(field("constructor").or_else(|| field("type")).or_else(|| node.named_child(0))?)
        }
        "constructor_expression" => reader.named(field("constructed_type")?),
        // `super(...)` in Java and `: base(...)` in C#
        "explicit_constructor_invocation" => Some(reader.call(field("constructor").filter(|n| n.kind() == "super")?, None)),
        _ => None,
    }
}

/// An `identifier` in Ruby that is not a variable calls a method, also without brackets and arguments.
pub(crate) fn bare_ruby_call<'a>(node: TsNode<'a>, source: &'a str) -> Option<Callee<'a>> {
    let parent = node.parent()?;
    let is_part = |fields: &[&str]| fields.iter().any(|field| parent.child_by_field_name(field) == Some(node));
    let is_name = match parent.kind() {
        "call" => is_part(&["method"]),
        "assignment" | "operator_assignment" => is_part(&["left"]),
        "for" => is_part(&["pattern"]),
        "optional_parameter" | "keyword_parameter" | "method" | "singleton_method" => is_part(&["name"]),
        kind => kind.ends_with("parameters") || kind.ends_with("parameter") || kind.contains("pattern")
            || matches!(kind, "left_assignment_list" | "exception_variable" | "alias" | "undef" | "rest_assignment"),
    };
    (!is_name).then(|| Reader { lang: Language::Ruby, source }.call(node, None))
}

struct Reader<'a> {
    lang: Language,
    source: &'a str,
}

impl<'a> Reader<'a> {
    fn text(&self, node: TsNode<'a>) -> &'a str {
        &self.source[node.byte_range()]
    }

    fn call(&self, name: TsNode<'a>, receiver: Option<String>) -> Callee<'a> {
        let is_variable = name.kind() == "variable_name";
        Callee { name: self.text(name).trim_start_matches('$'), receiver, line: line_of(name), is_variable }
    }

    /// `target` as the name and the receiver of a call.
    fn named(&self, target: TsNode<'a>) -> Option<Callee<'a>> {
        let target = unwrap(target);
        let Some((owner, name, is_path)) = split(self.lang, target) else {
            return Some(self.call(name_in(target)?, None));
        };
        let receiver = match owner {
            Some(owner) if is_path => self.path(owner),
            Some(owner) => self.receiver(owner),
            // `::save()`, and C#'s `this.Save()`, whose receiver is no node of its own
            None if is_path => return Some(self.call(name_in(name)?, None)),
            None => self.keyword_before(target),
        };
        // `a::b::save()` nests to the right in C++
        if is_path && name.child_by_field_name("scope").is_some() {
            let inner = self.named(name)?;
            return Some(Callee { receiver: Some(format!("{receiver}{}", inner.receiver.unwrap_or_default())), ..inner });
        }
        Some(self.call(name_in(name)?, Some(receiver)))
    }

    /// `this` and `base` before a dot
    fn keyword_before(&self, node: TsNode<'a>) -> String {
        match self.text(node).split(['.', '?']).next().unwrap_or("").trim() {
            "this" => "this".to_string(),
            "base" => "super".to_string(),
            _ => UNNAMED.to_string(),
        }
    }

    /// A module or type before `::`
    fn path(&self, node: TsNode<'a>) -> String {
        let path = match (self.lang, self.text(node)) {
            (Language::Php, "parent") => return "super".to_string(),
            (Language::Php, "self" | "static") => return "Self".to_string(),
            (Language::Php, "$this") => return "this".to_string(),
            _ => self.path_steps(node),
        };
        path.map_or_else(|| self.receiver(node), |steps| format!("{}::", steps.join("::")))
    }

    fn path_steps(&self, node: TsNode<'a>) -> Option<Vec<&'a str>> {
        let node = unwrap(node);
        if let Some((owner, name, true)) = split(self.lang, node) {
            let mut steps = owner.map_or(Some(Vec::new()), |owner| self.path_steps(owner))?;
            steps.extend(self.path_steps(name)?);
            return Some(steps);
        }
        match node.kind() {
            "qualified_name" | "name" | "namespace_name" => {
                Some(self.text(node).split('\\').filter(|step| !step.is_empty()).collect())
            }
            "self" | "super" | "crate" | "metavariable" => Some(vec![self.text(node)]),
            _ => name_in(node).filter(|name| name.kind() != "variable_name").map(|name| vec![self.text(name)]),
        }
    }

    /// What a method is called on.
    fn receiver(&self, node: TsNode<'a>) -> String {
        if let Some(type_path) = type_of_value(self.lang, node, self.source) {
            return format!("{UNNAMED}:{type_path}");
        }
        let node = unwrap(node);
        if let Some(word) = self.keyword(node) {
            return word.to_string();
        }
        if let Some((owner, name, is_path)) = split(self.lang, node) {
            let name = name_in(name).map(|name| self.text(name));
            return match (owner, name) {
                (Some(_), Some(_)) if is_path => self.path_steps(node).map_or(UNNAMED.to_string(), |steps| steps.join("::")),
                (Some(owner), Some(name)) => format!("{}.{name}", self.receiver(owner)),
                (None, Some(name)) if !is_path => format!("{}.{name}", self.keyword_before(node)),
                _ => UNNAMED.to_string(),
            };
        }
        name_in(node).map_or(UNNAMED, |name| self.text(name).trim_start_matches(['$', '@'])).to_string()
    }

    fn keyword(&self, node: TsNode<'a>) -> Option<&'static str> {
        match (self.lang.family(), self.text(node)) {
            (Language::TypeScript | Language::Java | Language::C | Language::CSharp, "this") | (Language::Php, "$this") => Some("this"),
            (Language::Python | Language::Rust | Language::Ruby | Language::Swift, "self") => Some("this"),
            (Language::Python, "cls") | (Language::Swift, "Self") => Some("Self"),
            (_, "super") | (Language::CSharp, "base") => Some("super"),
            // `super().save()` and `super(Cart, self).save()`
            (Language::Python, text) if node.kind() == "call" && text.starts_with("super(") => Some("super"),
            _ => None,
        }
    }
}

/// Without brackets, assertions, dereferences and type arguments, which change nothing about the name.
fn unwrap(mut node: TsNode<'_>) -> TsNode<'_> {
    loop {
        let inner = match node.kind() {
            "parenthesized_expression" | "non_null_expression" | "postfix_unary_expression" | "try_expression"
            | "await_expression" | "await" | "reference_expression" | "pointer_expression" | "as_expression"
            | "satisfies_expression" | "force_unwrap_expression" | "postfix_expression" => node.named_child(0),
            "unary_expression" if node.child(0).is_some_and(|sign| matches!(sign.kind(), "*" | "&")) => node.named_child(0),
            "generic_function" | "instantiation_expression" => node.child_by_field_name("function").or_else(|| node.named_child(0)),
            "generic_type" | "template_type" | "template_function" | "template_method" => {
                node.child_by_field_name("type").or_else(|| node.child_by_field_name("name")).or_else(|| node.named_child(0))
            }
            _ => None,
        };
        match inner {
            Some(inner) => node = inner,
            None => return node,
        }
    }
}

/// `a.b` and `a::b` as `a`, `b` and whether it is a path. The first part is missing in `::b` and where a keyword
/// of the grammar stands for it.
fn split(lang: Language, node: TsNode<'_>) -> Option<(Option<TsNode<'_>>, TsNode<'_>, bool)> {
    let field = |name| node.child_by_field_name(name);
    Some(match node.kind() {
        "member_expression" => (field("object"), field("property")?, false),
        "attribute" => (field("object"), field("attribute")?, false),
        "field_access" => (field("object"), field("field")?, false),
        "field_expression" => (field("value").or_else(|| field("argument")).or_else(|| field("object")), field("field")?, false),
        "selector_expression" => (field("operand"), field("field")?, false),
        "member_access_expression" | "nullsafe_member_access_expression" => {
            (field("expression").or_else(|| field("object")), field("name")?, false)
        }
        "conditional_access_expression" => (field("condition"), last_named_child(node)?.child_by_field_name("name")?, false),
        "navigation_expression" => (field("target").or_else(|| node.named_child(0)), field("suffix").or_else(|| last_named_child(node))?, false),
        "extract_operator" => (field("lhs"), field("rhs")?, false),
        "namespace_operator" => (field("lhs"), field("rhs")?, true),
        "scoped_identifier" | "scoped_type_identifier" if lang.family() == Language::Rust => (field("path"), field("name")?, true),
        // Java's `Outer.Inner` has no fields
        "scoped_type_identifier" | "scoped_identifier" => (node.named_child(0), last_named_child(node)?, true),
        "nested_type_identifier" => (field("module"), field("name")?, true),
        "qualified_identifier" | "scope_resolution" => (field("scope"), field("name")?, true),
        "qualified_name" if lang == Language::CSharp => (field("qualifier"), field("name")?, true),
        "qualified_type" => (field("package"), field("name")?, true),
        _ => return None,
    })
}

/// The node with the name in it, or `None` for a value without one.
fn name_in(node: TsNode<'_>) -> Option<TsNode<'_>> {
    let node = unwrap(node);
    match node.kind() {
        "identifier" | "simple_identifier" | "type_identifier" | "field_identifier" | "property_identifier"
        | "private_property_identifier" | "namespace_identifier" | "package_identifier" | "constant" | "name" | "variable_name" | "instance_variable"
        | "primitive_type" | "super" | "operator" | "dependent_name" => Some(node),
        "generic_name" | "navigation_suffix" | "function_call" | "dependent_type" => {
            let name = ["suffix", "name"].iter().find_map(|field| node.child_by_field_name(field));
            name.or_else(|| named_children(node).next()).and_then(name_in)
        }
        "qualified_name" | "namespace_name" | "user_type" => named_children(node).filter_map(name_in).next_back(),
        _ => None,
    }
}

/// The calls in a Rust macro, whose arguments are plain tokens to the parser: `total(price())` in
/// `println!("{}", total(price()))`.
pub(crate) fn calls_in_macro<'a>(invocation: TsNode<'a>, source: &'a str) -> Vec<Callee<'a>> {
    let mut calls = Vec::new();
    // `Some(x)` in `matches!(value, Some(x))` is a pattern
    let name = invocation.child_by_field_name("macro").map_or("", |name| &source[name.byte_range()]);
    let has_patterns = name.ends_with("matches");
    let mut groups: Vec<TsNode> = children(invocation).filter(|n| n.kind() == "token_tree").collect();
    while let Some(group) = groups.pop() {
        let tokens: Vec<TsNode> = children(group).collect();
        groups.extend(tokens.iter().filter(|token| token.kind() == "token_tree"));
        let text = |i: usize| &source[tokens[i].byte_range()];
        for (i, token) in tokens.iter().enumerate().filter(|(_, token)| token.kind() == "identifier") {
            let arguments = after_type_arguments(&tokens, i + 1);
            let is_called = tokens.get(arguments).is_some_and(|next| next.kind() == "token_tree" && source[next.byte_range()].starts_with('('));
            let is_pattern = has_patterns && text(i).starts_with(char::is_uppercase);
            if is_called && !is_pattern && !(i > 0 && text(i - 1) == "fn") {
                calls.push(Callee {
                    name: text(i),
                    receiver: receiver_in_tokens(&tokens, i, source),
                    line: line_of(*token),
                    is_variable: false,
                });
            }
        }
    }
    calls
}

/// The index after `::<T>`, if that is at `i`, and otherwise `i`.
fn after_type_arguments(tokens: &[TsNode<'_>], i: usize) -> usize {
    let is = |i: usize, kind: &str| tokens.get(i).is_some_and(|token| token.kind() == kind);
    if !is(i, "::") || !is(i + 1, "<") {
        return i;
    }
    let mut open = 0;
    for (at, token) in tokens.iter().enumerate().skip(i + 1) {
        open += angle_brackets(token.kind());
        if open <= 0 {
            return at + 1;
        }
    }
    i
}

fn angle_brackets(token: &str) -> i32 {
    match token {
        "<" => 1,
        "<<" => 2,
        ">" => -1,
        ">>" => -2,
        _ => 0,
    }
}

/// What stands before the called name at `end`, in the form of [`Reader::receiver`].
fn receiver_in_tokens(tokens: &[TsNode<'_>], end: usize, source: &str) -> Option<String> {
    let mut parts: Vec<&str> = Vec::new();
    let mut at = end;
    while let Some(separator) = at.checked_sub(1).map(|i| tokens[i].kind()).filter(|kind| matches!(*kind, "." | "::")) {
        parts.push(separator);
        at -= 1;
        if at > 0 && matches!(tokens[at - 1].kind(), ">" | ">>") {
            // `Vec::<String>::new()`
            let mut open = 0;
            while at > 0 {
                at -= 1;
                open += angle_brackets(tokens[at].kind());
                if open >= 0 {
                    break;
                }
            }
            if at > 0 && tokens[at - 1].kind() == "::" {
                at -= 1;
            }
        }
        let name = at.checked_sub(1).map(|i| &tokens[i]);
        match name {
            Some(name) if matches!(name.kind(), "identifier" | "self" | "super" | "crate" | "primitive_type") => {
                parts.push(&source[name.byte_range()]);
                at -= 1;
            }
            // `::std::fs::copy()`
            None if separator == "::" => break,
            Some(before) if separator == "::" && !matches!(before.kind(), "token_tree" | ">" | ">>") => break,
            _ => {
                parts.push(UNNAMED);
                break;
            }
        }
    }
    parts.reverse();
    if parts.first() == Some(&"::") {
        parts.remove(0);
    }
    if parts.first() == Some(&"self") && parts.get(1) == Some(&".") {
        parts[0] = "this";
    }
    let path = parts.concat();
    (!path.is_empty()).then(|| path.strip_suffix('.').map_or(path.clone(), str::to_string))
}

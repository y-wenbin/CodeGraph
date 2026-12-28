//! What parameters and variables are called, and which type the code says they have.

use crate::lang::Language;
use crate::symbols::last_step;
use crate::tree::{children, first_field, last_named_child, named_children};
use tree_sitter::Node as TsNode;

#[derive(Debug)]
pub(crate) struct Local<'a> {
    pub name: &'a str,
    /// See [`type_path`]
    pub type_path: Option<String>,
    /// The code states the type, so another value does not change it
    is_declared: bool,
    /// Holds nothing yet
    is_empty: bool,
}

/// The parameters and variables that are visible at one place of a file, the innermost last.
#[derive(Debug, Default)]
pub(crate) struct Locals<'a> {
    all: Vec<Local<'a>>,
    /// Where those of the current function start
    function_start: usize,
    /// Variables that lost their type, because they got a value of another one
    pub changed: Vec<usize>,
    /// Names that are no variables and get a value: `save = debounce(save)` after `function save() {}`
    pub replaced: Vec<&'a str>,
}

/// What to go back to at the end of a node
pub(crate) struct Outer {
    len: usize,
    function_start: usize,
}

impl<'a> Locals<'a> {
    pub fn find(&self, name: &str) -> Option<(usize, &Local<'a>)> {
        self.all.iter().enumerate().rev().find(|(_, local)| local.name == name)
    }

    pub fn enter(&mut self, lang: Language, node: TsNode<'_>) -> Outer {
        let outer = Outer { len: self.all.len(), function_start: self.function_start };
        if is_scope(lang, node.kind()) && !is_block(node.kind()) {
            self.function_start = self.all.len();
        }
        outer
    }

    /// Ends what was declared in `node` since `outer`, and returns how many are left.
    pub fn leave(&mut self, lang: Language, node: TsNode<'_>, outer: &Outer) -> usize {
        self.function_start = outer.function_start;
        // The names in a type's body are not variables that its methods see
        if is_scope(lang, node.kind()) || is_member_declaration(lang, node) {
            self.all.truncate(outer.len);
        }
        self.all.len()
    }

    fn add(&mut self, name: &'a str, type_path: Option<String>, is_declared: bool) {
        self.all.push(Local { name, type_path, is_declared, is_empty: false });
    }

    /// `name = value`. In a language without fixed types, that can give a variable another type in one branch or
    /// for the next round of a loop, so after two different values its type is unknown everywhere.
    fn assign(&mut self, name: &'a str, value: Option<TsNode<'a>>, type_path: Option<String>, is_own: bool) {
        let is_empty = value.is_some_and(|value| matches!(value.kind(), "none" | "null" | "undefined" | "nil"));
        let known = self.find(name).map(|(i, _)| i).filter(|i| !is_own || *i >= self.function_start);
        let Some(i) = known else {
            // JavaScript and TypeScript declare variables with a word
            if is_own {
                self.all.push(Local { name, type_path, is_declared: false, is_empty });
            } else {
                self.replaced.push(name);
            }
            return;
        };
        let local = &mut self.all[i];
        if local.is_empty && !is_empty {
            (local.type_path, local.is_empty) = (type_path, false);
        } else if !local.is_declared && !is_empty && local.type_path != type_path && local.type_path.take().is_some() {
            self.changed.push(i);
        }
    }
}

/// Something that the values of a type hold: `cart` in `this.cart.save()`.
#[derive(Debug)]
pub(crate) struct Field<'a> {
    pub name: &'a str,
    pub type_path: Option<String>,
    pub is_declared: bool,
}

/// Whether what is declared inside `node` ends with it.
fn is_scope(lang: Language, kind: &str) -> bool {
    match kind {
        "function_declaration" | "function_definition" | "function_item" | "function_expression" | "arrow_function"
        | "generator_function" | "generator_function_declaration" | "local_function_statement" | "func_literal"
        | "closure_expression" | "lambda" | "lambda_expression" | "lambda_literal" | "anonymous_function"
        | "method_definition" | "method_declaration" | "method" | "singleton_method" | "constructor_declaration"
        | "init_declaration" | "secondary_constructor" | "class" | "class_declaration" | "class_definition"
        | "class_specifier" | "struct_specifier" | "struct_declaration" | "interface_declaration"
        | "list_comprehension" | "set_comprehension" | "dictionary_comprehension" | "generator_expression" => true,
        "block" | "do_block" if lang == Language::Ruby => true,
        _ if is_block(kind) => {
            !matches!(lang, Language::Python | Language::Php | Language::Ruby | Language::R | Language::Matlab)
        }
        _ => false,
    }
}

/// A part of a function
fn is_block(kind: &str) -> bool {
    matches!(
        kind,
        "block" | "do_block" | "statement_block" | "compound_statement" | "match_arm" | "if_expression" | "while_expression"
            | "for_expression" | "if_statement" | "for_statement" | "for_in_statement" | "for_range_loop"
            | "enhanced_for_statement" | "foreach_statement" | "catch_clause"
            | "list_comprehension" | "set_comprehension" | "dictionary_comprehension" | "generator_expression"
    )
}

/// A declaration in the body of a type, whose names are fields: `private Cart cart;`
fn is_member_declaration(lang: Language, node: TsNode<'_>) -> bool {
    match node.kind() {
        "field_declaration" | "public_field_definition" | "field_definition" | "property_signature" => true,
        "property_declaration" => match lang {
            Language::Kotlin | Language::Swift => node.parent().is_some_and(|body| body.kind().ends_with("_body")),
            _ => true,
        },
        _ => false,
    }
}

/// Whether `this` in `node` is an object of the innermost type that has a name. `None` if `node` changes nothing.
pub(crate) fn this_inside(lang: Language, node: TsNode<'_>) -> Option<bool> {
    let parent_is = |kinds: &[&str]| node.parent().is_some_and(|parent| kinds.contains(&parent.kind()));
    match node.kind() {
        "class" | "class_declaration" | "abstract_class_declaration" if lang.family() == Language::TypeScript => {
            Some(node.child_by_field_name("name").is_some())
        }
        // An arrow function keeps the `this` around it, and these get their own from the caller
        "function_declaration" | "function_expression" | "generator_function" | "generator_function_declaration"
            if lang.family() == Language::TypeScript =>
        {
            Some(false)
        }
        "method_definition" if parent_is(&["object"]) => Some(false),
        "class_body" | "declaration_list" if parent_is(&["object_creation_expression", "anonymous_class"]) => Some(false),
        // Kotlin's `object : Runnable { }`, and `with(cart) { this.save() }`
        "object_literal" | "lambda_literal" if lang == Language::Kotlin => Some(false),
        "class" | "class_declaration" | "class_definition" | "class_specifier" | "object_declaration" | "enum_declaration" => Some(true),
        _ => None,
    }
}

/// Whether a variable can stand between a call `save()` and the function `save`. In the other languages
/// functions have names of their own.
pub(crate) fn variables_hide_functions(lang: Language) -> bool {
    !matches!(lang, Language::Java | Language::Php | Language::Ruby)
}

/// Loop variables and the like, which the rest of `node` already sees.
pub(crate) fn declare_before<'a>(node: TsNode<'a>, source: &'a str, locals: &mut Locals<'a>) {
    let fields: &[&str] = match node.kind() {
        "for_statement" | "for_in_statement" | "foreach_statement" => &["left", "variable"],
        "for_expression" | "for" => &["pattern"],
        "enhanced_for_statement" => &["name"],
        "for_range_loop" => &["declarator"],
        "arrow_function" | "catch_clause" => &["parameter"],
        "lambda_expression" => &["parameters"],
        // The body comes first in the text: `[save() for save in xs]`
        "list_comprehension" | "set_comprehension" | "dictionary_comprehension" | "generator_expression" => {
            let clauses = named_children(node).filter(|n| n.kind() == "for_in_clause");
            for pattern in clauses.filter_map(|clause| clause.child_by_field_name("left")) {
                declare(pattern, &Stated::default(), source, locals);
            }
            return;
        }
        _ => return,
    };
    if let Some(pattern) = first_field(node, fields) {
        declare(pattern, &declared_type(node, source).unwrap_or_default(), source, locals);
    }
}

/// Parameters and variables, which are visible after `node`: in `let save = save();` the call is still
/// to the function.
pub(crate) fn declare_after<'a>(lang: Language, node: TsNode<'a>, source: &'a str, locals: &mut Locals<'a>) {
    let value = || first_field(node, &["value", "right"]);
    match node.kind() {
        // Assigning to a variable declares it in these languages
        "assignment" | "named_expression" | "assignment_expression" | "operator_assignment"
            if matches!(lang.family(), Language::Python | Language::Php | Language::Ruby | Language::TypeScript)
                && node.child_by_field_name("type").is_none() =>
        {
            if let Some(target) = first_field(node, &["left", "name"]) {
                let value = value();
                let type_path = value.and_then(|value| type_of_value(lang, value, source));
                let is_own = lang.family() != Language::TypeScript;
                match target.kind() {
                    "identifier" | "variable_name" => {
                        let name = source[target.byte_range()].trim_start_matches('$');
                        locals.assign(name, value, type_path, is_own);
                    }
                    kind if kind.contains("pattern") || kind.ends_with("_list") => {
                        let mut parts = Locals::default();
                        declare(target, &Stated::default(), source, &mut parts);
                        parts.all.iter().for_each(|part| locals.assign(part.name, None, None, is_own));
                    }
                    _ => {}
                }
            }
        }
        // R: `save <- pick()`
        "binary_operator" if lang == Language::R => {
            let is_assignment = node.child_by_field_name("operator").is_some_and(|op| matches!(op.kind(), "<-" | "<<-" | "="));
            if let Some(name) = node.child_by_field_name("lhs").filter(|_| is_assignment) {
                declare(name, &Stated::default(), source, locals);
            }
        }
        "let_declaration" | "let_condition" | "parameter" | "class_parameter" | "required_parameter"
        | "optional_parameter" | "typed_parameter" | "default_parameter" | "typed_default_parameter"
        | "simple_parameter" | "property_promotion_parameter" | "formal_parameter" | "catch_formal_parameter"
        | "variable_declarator" | "variable_declaration" | "property_declaration" | "assignment"
        | "short_var_declaration" | "resource" | "keyword_parameter" | "splat_parameter" | "hash_splat_parameter"
        | "block_parameter" => {
            if let Some(pattern) = pattern_of(lang, node) {
                declare(pattern, &stated_type(lang, node, source), source, locals);
            }
        }
        // One type for several names
        "parameter_declaration" | "variadic_parameter_declaration" | "var_spec" | "declaration" => {
            let stated = declared_type(node, source).unwrap_or_else(|| Stated::by_value(lang, value(), source));
            for field in ["name", "declarator"] {
                let mut cursor = node.walk();
                for pattern in node.children_by_field_name(field, &mut cursor) {
                    declare(pattern, &stated, source, locals);
                }
            }
        }
        "match_pattern" | "range_clause" | "for_in_clause" | "as_pattern_target" => {
            declare(node.child_by_field_name("left").unwrap_or(node), &Stated::default(), source, locals);
        }
        "formal_parameters" | "parameters" | "lambda_parameters" | "closure_parameters" | "inferred_parameters"
        | "function_arguments" | "method_parameters" | "block_parameters" | "destructured_parameter" | "exception_variable" => {
            // The parameters with a type are nodes of their own
            for pattern in named_children(node).filter(|n| n.kind() == "identifier" || n.kind().ends_with("pattern")) {
                declare(pattern, &Stated::default(), source, locals);
            }
        }
        _ => {}
    }
}

/// The fields that `node` gives to the type around it.
pub(crate) fn fields_of<'a>(lang: Language, node: TsNode<'a>, source: &'a str) -> Vec<Field<'a>> {
    let field = |name: TsNode<'a>, stated: &Stated| Field {
        name: source[name.byte_range()].trim_start_matches('$'),
        type_path: stated.path.clone(),
        is_declared: stated.is_declared,
    };
    let has_word = |words: &[&str]| children(node).any(|n| words.contains(&n.kind()));
    let one = |name: Option<TsNode<'a>>| name.map(|name| field(name, &stated_type(lang, node, source))).into_iter().collect();
    match node.kind() {
        // One type for several names, which C# keeps one level down
        "field_declaration" => {
            let owner = named_children(node).find(|n| n.kind() == "variable_declaration").unwrap_or(node);
            let stated = declared_type(owner, source).unwrap_or_default();
            let names = named_children(owner).filter_map(|n| match n.kind() {
                "variable_declarator" => n.child_by_field_name("name"),
                "field_identifier" => Some(n),
                "pointer_declarator" | "reference_declarator" => named_children(n).find(|n| n.kind() == "field_identifier"),
                _ => None,
            });
            names.map(|name| field(name, &stated)).collect()
        }
        "property_signature" if node.parent().and_then(|body| body.parent()).is_none_or(|owner| owner.kind() != "interface_declaration") => {
            Vec::new()
        }
        "public_field_definition" | "field_definition" | "property_signature" => one(first_field(node, &["name", "property"])),
        "property_declaration" if is_member_declaration(lang, node) => {
            if lang == Language::Php {
                let stated = declared_type(node, source).unwrap_or_default();
                let elements = named_children(node).filter(|n| n.kind() == "property_element");
                return elements.filter_map(|n| n.named_child(0)).map(|name| field(name, &stated)).collect();
            }
            one(pattern_of(lang, node))
        }
        // `constructor(private cart: Cart)`, `class Shop(val cart: Cart)`
        "required_parameter" | "optional_parameter" | "property_promotion_parameter" | "class_parameter"
            if has_word(&["accessibility_modifier", "readonly", "visibility_modifier", "val", "var"])
                || named_children(node).any(|n| n.kind() == "readonly_modifier") =>
        {
            one(pattern_of(lang, node))
        }
        // `self.cart = Cart()`, and `cart: Cart` in the body of a Python class
        "assignment" | "assignment_expression" => {
            let Some(target) = node.child_by_field_name("left") else { return Vec::new() };
            let is_empty = node.child_by_field_name("right").is_some_and(|value| matches!(value.kind(), "none" | "null" | "undefined"));
            let is_in_class = || {
                let body = node.parent().and_then(|statement| statement.parent());
                body.and_then(|body| body.parent()).is_some_and(|class| class.kind() == "class_definition")
            };
            let name = field_of_this(target, source).or_else(|| Some(target).filter(|t| t.kind() == "identifier" && is_in_class()));
            one(name.filter(|_| !is_empty || node.child_by_field_name("type").is_some()))
        }
        _ => Vec::new(),
    }
}

/// What the code says about the type of a name
#[derive(Debug, Clone, Default)]
struct Stated {
    path: Option<String>,
    is_declared: bool,
}

impl Stated {
    fn by_value(lang: Language, value: Option<TsNode<'_>>, source: &str) -> Self {
        Self { path: value.and_then(|value| type_of_value(lang, value, source)), is_declared: false }
    }
}

fn stated_type(lang: Language, node: TsNode<'_>, source: &str) -> Stated {
    let value = || first_field(node, &["value", "right"]).or_else(|| last_named_child(node));
    declared_type(node, source).unwrap_or_else(|| Stated::by_value(lang, value(), source))
}

/// The part of a declaration with the name.
fn pattern_of(lang: Language, node: TsNode<'_>) -> Option<TsNode<'_>> {
    first_field(node, &["pattern", "name", "left"]).or_else(|| {
        // Kotlin has no fields at all, and Python none for a name with a type
        let has_no_fields = matches!(lang, Language::Kotlin | Language::Python);
        let first = named_children(node).filter(|_| has_no_fields).find_map(|n| match n.kind() {
            "identifier" => Some(n),
            "variable_declaration" => n.named_child(0),
            _ => None,
        });
        first.filter(|n| n.kind() == "identifier")
    })
}

fn declare<'a>(pattern: TsNode<'a>, stated: &Stated, source: &'a str, locals: &mut Locals<'a>) {
    match pattern.kind() {
        "identifier" | "simple_identifier" | "shorthand_property_identifier_pattern" | "shorthand_field_identifier"
        | "variable_name" | "implicit_parameter" => {
            let name = source[pattern.byte_range()].trim_start_matches('$');
            if !matches!(name, "self" | "this" | "cls") {
                locals.add(name, stated.path.clone(), stated.is_declared);
            }
        }
        // The rest of these is a value or a size, not a name
        "init_declarator" | "array_declarator" | "assignment_pattern" | "object_assignment_pattern" => {
            if let Some(name) = first_field(pattern, &["declarator", "left"]) {
                declare(name, stated, source, locals);
            }
        }
        // `int save(void);` announces a function, `int (*save)(void);` is a variable
        "function_declarator" => {
            if let Some(name) = pattern.child_by_field_name("declarator").filter(|d| d.kind() == "parenthesized_declarator") {
                declare(name, &Stated::default(), source, locals);
            }
        }
        "pattern" | "pointer_declarator" | "reference_declarator" | "mut_pattern" | "ref_pattern" | "reference_pattern" => {
            named_children(pattern).for_each(|child| declare(child, stated, source, locals));
        }
        // What is taken out of a value has another type than the value
        kind if kind.ends_with("pattern") || kind.ends_with("_list") || matches!(kind, "parenthesized_declarator" | "as_pattern_target") => {
            let skipped = first_field(pattern, &["type", "condition"]);
            let parts = named_children(pattern).filter(|part| Some(*part) != skipped);
            // `store := Open()` has a list of one
            let is_one = kind == "expression_list" && pattern.named_child_count() == 1;
            let stated = if is_one { stated.clone() } else { Stated::default() };
            parts.for_each(|part| declare(part, &stated, source, locals));
        }
        _ => {}
    }
}

/// `repo` for `self.repo`, `this.repo` and `$this->repo`.
fn field_of_this<'a>(node: TsNode<'a>, source: &str) -> Option<TsNode<'a>> {
    let is_member = matches!(node.kind(), "attribute" | "member_expression" | "member_access_expression");
    let object = first_field(node, &["object"]).filter(|_| is_member)?;
    first_field(node, &["attribute", "property", "name"]).filter(|_| matches!(&source[object.byte_range()], "self" | "this" | "$this"))
}

/// The type that a declaration names. C# writes it once around all of its declarators, like Java.
fn declared_type(node: TsNode<'_>, source: &str) -> Option<Stated> {
    let owner = Some(node).filter(|n| n.kind() != "variable_declarator" || n.child_by_field_name("type").is_some());
    let owner = owner.or_else(|| node.parent())?;
    let declared = owner.child_by_field_name("type").or_else(|| {
        named_children(owner).find(|n| matches!(n.kind(), "user_type" | "nullable_type" | "type_annotation"))
    })?;
    let text = &source[declared.byte_range()];
    (!matches!(text, "var" | "auto" | "val" | "let")).then(|| Stated { path: type_path(text), is_declared: true })
}

/// `shop::Cart` for `&'a mut shop::Cart`, `*shop.Cart`, `shop.Cart<T>` and `shop.Cart | null`. A pointer with
/// methods of its own, such as `Arc<Cart>`, is marked: `*Cart`. `None` for lists and functions.
pub(crate) fn type_path(text: &str) -> Option<String> {
    type_inside(text, &["Box<", "Rc<", "Arc<"])
}

/// The type that a call gives, if it succeeds: `*Cart` for `Result<Cart>`.
pub(crate) fn returned_type_path(text: &str) -> Option<String> {
    type_inside(text, &["Box<", "Rc<", "Arc<", "Result<", "anyhow::Result<", "Option<"])
}

fn type_inside(text: &str, wrappers: &[&str]) -> Option<String> {
    let mut rest = text;
    let mut mark = "";
    loop {
        rest = rest.trim_start_matches(|c: char| c.is_whitespace() || matches!(c, ':' | '&' | '*' | '?' | '\\'));
        if let Some(lifetime) = rest.strip_prefix('\'') {
            rest = lifetime.trim_start_matches(|c: char| c.is_alphanumeric() || c == '_');
        } else if let Some(inner) = ["mut ", "dyn ", "impl ", "const ", "struct ", "Optional["].iter().find_map(|word| rest.strip_prefix(word)) {
            rest = inner;
        } else if let Some(inner) = wrappers.iter().find_map(|wrapper| rest.strip_prefix(wrapper)) {
            (rest, mark) = (inner, "*");
        } else {
            break;
        }
    }
    let end = rest.find(|c: char| !(c.is_alphanumeric() || matches!(c, '_' | '.' | ':' | '\\'))).unwrap_or(rest.len());
    let (path, after) = rest.split_at(end);
    let after = after.trim_start();
    let is_other = after.starts_with("[]")
        || ["->", "=>", "("].iter().any(|function| after.starts_with(function))
        || after.strip_prefix('&').is_some_and(|other| other.trim_start().starts_with(char::is_alphanumeric))
        || after.strip_prefix('|').is_some_and(|or| !matches!(or.trim(), "null" | "undefined" | "None"));
    let steps: Vec<&str> = path.split(['.', ':', '\\']).filter(|step| !step.is_empty()).collect();
    (!is_other && !steps.is_empty()).then(|| format!("{mark}{}", steps.join("::")))
}

/// The type of a value that says so itself: `new Cart()`, `Cart {}`. For `Cart::open(path)?` it is `Cart::open()`,
/// which stands for whatever that returns.
pub(crate) fn type_of_value(lang: Language, value: TsNode<'_>, source: &str) -> Option<String> {
    let text = |node: TsNode<'_>| &source[node.byte_range()];
    let last_is_upper = |path: &String| last_step(path).starts_with(char::is_uppercase);
    let named = |node: TsNode<'_>| type_path(text(node)).filter(last_is_upper);
    match value.kind() {
        "await_expression" | "await" | "try_expression" | "parenthesized_expression" | "non_null_expression"
        | "reference_expression" | "unary_expression" => type_of_value(lang, last_named_child(value)?, source),
        "expression_list" if value.named_child_count() == 1 => type_of_value(lang, value.named_child(0)?, source),
        "as_expression" => type_path(text(last_named_child(value)?)),
        "new_expression" | "object_creation_expression" | "struct_expression" | "composite_literal" | "constructor_expression" => {
            type_path(text(first_field(value, &["constructor", "type", "name", "constructed_type"]).or_else(|| value.named_child(0))?))
        }
        // `Mode::Local`, but `Mode::DEFAULT_NAME` can be anything
        "scoped_identifier" => {
            let name = text(value.child_by_field_name("name")?);
            let is_variant = name.starts_with(char::is_uppercase) && (name.len() == 1 || name.contains(char::is_lowercase));
            named(value.child_by_field_name("path").filter(|_| is_variant)?)
        }
        "call_expression" | "call" => {
            let function = value.child_by_field_name("function").or_else(|| value.named_child(0))?;
            match function.kind() {
                "scoped_identifier" => {
                    let path = named(function.child_by_field_name("path")?)?;
                    let name = text(function.child_by_field_name("name")?);
                    // `Mode::Named(name)` makes a value like a type does
                    Some(if name.starts_with(char::is_uppercase) { path } else { format!("{path}::{name}()") })
                }
                // These give what they are called on, or what is in it
                "field_expression" => {
                    let method = text(function.child_by_field_name("field")?);
                    let is_same = matches!(method, "unwrap" | "expect" | "unwrap_or_default" | "clone" | "to_owned");
                    type_of_value(lang, function.child_by_field_name("value").filter(|_| is_same)?, source)
                }
                // Without `new`, a capital letter is all that tells a type from a function
                "identifier" | "simple_identifier" | "attribute" | "navigation_expression"
                    if matches!(lang, Language::Python | Language::Kotlin | Language::Swift) =>
                {
                    named(function)
                }
                _ => None,
            }
        }
        _ => None,
    }
}

pub(crate) fn is_type_parameter_list(node: TsNode<'_>) -> bool {
    node.kind().starts_with("type_parameter") || node.kind() == "template_parameter_list"
}

/// `K`, `V` in `<K extends Key, V>`
pub(crate) fn type_parameters<'a>(list: TsNode<'a>, source: &'a str) -> impl Iterator<Item = &'a str> {
    named_children(list).filter_map(|parameter| {
        // Bounds come after the name
        let mut inside = Some(parameter);
        while let Some(node) = inside.filter(|n| !matches!(n.kind(), "identifier" | "type_identifier")) {
            inside = named_children(node).find(|n| !n.kind().ends_with("modifiers"));
        }
        inside.map(|name| &source[name.byte_range()])
    })
}

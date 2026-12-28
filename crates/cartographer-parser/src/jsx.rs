//! Reads the elements that a user can act on, and the routes, from JSX.

use crate::guess::is_builtin_method;
use crate::lang::Language;
use crate::resolve::is_language_global;
use crate::tree::{children, first_field, line_of, named_children, parse};
use std::collections::{HashMap, HashSet};
use tree_sitter::Node as TsNode;

pub(crate) struct Element<'a> {
    pub tag: &'a str,
    pub label: Option<String>,
    pub aria_label: Option<&'a str>,
    pub testid: Option<&'a str>,
    pub data_feature: Option<&'a str>,
    /// The last event with a handler, or empty
    pub event: &'static str,
    /// The functions that its events call, without the setters of a component's state and what every program has:
    /// they say nothing about what the element is for
    pub handlers: Vec<&'a str>,
    pub line: i64,
    pub end_line: i64,
}

impl Element<'_> {
    /// What a reader sees, or else the best other name
    pub fn display_label(&self) -> &str {
        self.label.as_deref().or(self.aria_label).or(self.testid).unwrap_or(self.tag)
    }

    fn says_something(&self) -> bool {
        self.testid.is_some() || self.aria_label.is_some() || self.label.is_some() || !self.handlers.is_empty()
    }
}

pub(crate) struct Route<'a> {
    pub path: &'a str,
    pub component: Option<&'a str>,
    pub line: i64,
}

#[derive(Default)]
pub(crate) struct Jsx<'a> {
    pub elements: Vec<Element<'a>>,
    pub routes: Vec<Route<'a>>,
}

pub(crate) fn read_jsx(lang: Language, source: &str) -> Jsx<'_> {
    let mut jsx = Jsx::default();
    let Some(tree) = parse(lang, source) else { return jsx };
    let mut setters = HashSet::new();
    let mut to_visit = vec![tree.root_node()];
    while let Some(node) = to_visit.pop() {
        match node.kind() {
            "jsx_element" => {
                if let Some(opening) = first_field(node, &["open_tag"]).or_else(|| node.named_child(0)) {
                    jsx.read(node, opening, source);
                }
            }
            "jsx_self_closing_element" => jsx.read(node, node, source),
            "variable_declarator" => setters.extend(state_setter(node, source)),
            _ => {}
        }
        to_visit.extend(named_children(node).rev());
    }
    jsx.elements.iter_mut().for_each(|element| element.handlers.retain(|name| !setters.contains(name)));
    jsx.elements.retain(Element::says_something);
    jsx
}

impl<'a> Jsx<'a> {
    fn read(&mut self, node: TsNode<'_>, opening: TsNode<'_>, source: &'a str) {
        let Some(tag) = tag_name(opening, source) else { return };
        let attributes = attributes(opening, source);
        let attribute = |names: &[&str]| names.iter().find_map(|name| attributes.get(name)).copied();
        let line = line_of(node);
        if tag == "Route" {
            if let Some(path) = attribute(&["path"]) {
                let component = attribute(&["element", "component"]).and_then(component_name);
                self.routes.push(Route { path, component, line });
            }
            return;
        }
        if !is_interactive(tag) {
            return;
        }
        let mut event = "";
        let mut handlers = Vec::new();
        for name in ["onClick", "onSubmit", "onChange", "onPress", "onSelect"] {
            if let Some(code) = attribute(&[name]) {
                event = name;
                collect_handlers(code, &mut handlers);
            }
        }
        let testid = attribute(&["data-testid", "id"]);
        let aria_label = attribute(&["aria-label", "placeholder"]);
        // What is in a self-closing tag is an attribute
        let label = if node == opening { None } else { visible_text(node, source) };
        let data_feature = attribute(&["data-feature"]);
        let end_line = node.end_position().row as i64 + 1;
        self.elements.push(Element { tag, label, aria_label, testid, data_feature, event, handlers, line, end_line });
    }
}

/// `setOpen` in `const [open, setOpen] = useState(false)`
fn state_setter<'a>(declarator: TsNode<'_>, source: &'a str) -> Option<&'a str> {
    let call = declarator.child_by_field_name("value").filter(|value| value.kind() == "call_expression")?;
    let hook = &source[call.child_by_field_name("function")?.byte_range()];
    let names = declarator.child_by_field_name("name").filter(|name| name.kind() == "array_pattern")?;
    let setter = named_children(names).last().filter(|_| matches!(hook, "useState" | "React.useState"))?;
    Some(&source[setter.byte_range()])
}

fn is_interactive(tag: &str) -> bool {
    const TAGS: [&str; 7] = ["button", "form", "a", "input", "select", "textarea", "dialog"];
    const COMPONENTS: [&str; 9] = ["Button", "Btn", "Form", "Modal", "Dialog", "Tab", "MenuItem", "Switch", "Toggle"];
    TAGS.iter().any(|name| tag.eq_ignore_ascii_case(name)) || COMPONENTS.iter().any(|end| tag.ends_with(end))
}

fn tag_name<'a>(opening: TsNode<'_>, source: &'a str) -> Option<&'a str> {
    let is_name = |n: &TsNode<'_>| matches!(n.kind(), "identifier" | "member_expression" | "jsx_namespace_name");
    let names = first_field(opening, &["name"]).into_iter().chain(children(opening).filter(is_name));
    names.map(|name| source[name.byte_range()].trim()).find(|name| !name.is_empty())
}

/// The attributes of a tag, without the quotes or braces around their values.
fn attributes<'a>(opening: TsNode<'_>, source: &'a str) -> HashMap<&'a str, &'a str> {
    let text = |node: TsNode<'_>| source[node.byte_range()].trim();
    let attributes = children(opening).filter(|n| n.kind() == "jsx_attribute").filter_map(|attribute| {
        let value = attribute.named_child(1).map_or("", text).trim_matches('"').trim_matches('\'');
        Some((text(attribute.named_child(0)?), value.trim_start_matches('{').trim_end_matches('}').trim()))
    });
    attributes.filter(|(name, _)| !name.is_empty()).collect()
}

fn visible_text(element: TsNode<'_>, source: &str) -> Option<String> {
    let mut parts = Vec::new();
    for child in children(element) {
        let text = &source[child.byte_range()];
        match child.kind() {
            "jsx_text" => parts.push(text.trim()),
            // `{saving ? "Saving..." : "Pin Annotation"}`
            "jsx_expression" => {
                let quoted = text.split('"').skip(1).step_by(2).map(str::trim);
                parts.extend(quoted.filter(|text| !text.ends_with("...") && text.len() <= 40));
            }
            _ => {}
        }
    }
    parts.retain(|part| !part.is_empty());
    (!parts.is_empty()).then(|| parts.join(" ").chars().take(64).collect())
}

/// `save` in `onClick={save}`, or the functions called in `() => save(cart.id)` and `() => api.save()`.
fn collect_handlers<'a>(code: &'a str, handlers: &mut Vec<&'a str>) {
    let is_name_char = |c: char| c.is_ascii_alphanumeric() || c == '_';
    if !code.is_empty() && code.chars().all(is_name_char) {
        handlers.push(code);
        return;
    }
    for (bracket, _) in code.match_indices('(') {
        let before = code[..bracket].trim_end_matches(|c: char| c.is_ascii_whitespace());
        let name = &before[before.trim_end_matches(is_name_char).len()..];
        let name = name.trim_start_matches(|c: char| c.is_ascii_digit());
        let is_method = before[..before.len() - name.len()].ends_with('.');
        let is_builtin = if is_method { is_builtin_method(name) } else { is_language_global(Some(Language::TypeScript), name) };
        if !name.is_empty() && !is_builtin && !handlers.contains(&name) {
            handlers.push(name);
        }
    }
}

/// `Checkout` for `<Checkout />`
fn component_name(value: &str) -> Option<&str> {
    let name = value.trim_start_matches('<');
    let end = name.find(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).unwrap_or(name.len());
    Some(&name[..end]).filter(|name| !name.is_empty())
}

//! Finds designs in the text of sources, prototypes and token files.

use crate::design_extract::CustomDesignPattern;

/// The component, the URL and the line of `figma.connect(Component, "https://...")`.
pub(crate) fn code_connect(content: &str) -> Option<(&str, &str, i64)> {
    const CALL: &str = "figma.connect(";
    for (at, _) in content.match_indices(CALL) {
        let arguments = &content[at + CALL.len()..];
        let component = arguments.split(',').next()?.trim().trim_end_matches(".self");
        let url = urls_in(arguments).next()?;
        if !component.is_empty() {
            return Some((component, url, content[..at].matches('\n').count() as i64 + 1));
        }
    }
    None
}

/// `Cart` for a Storybook file with `component: Cart`
pub(crate) fn story_component(content: &str) -> Option<&str> {
    let named = content.lines().filter_map(|line| line.trim().strip_prefix("component:"));
    let mut names = named.map(|rest| {
        let name = rest.trim();
        &name[..name.find(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).unwrap_or(name.len())]
    });
    names.find(|name| !name.is_empty())
}

pub(crate) fn urls_in(text: &str) -> impl Iterator<Item = &str> {
    const START: &str = "https://";
    let is_end = |c: char| c.is_whitespace() || matches!(c, '"' | '\'' | '`' | ')' | ']' | '>' | ',' | ';');
    let mut rest = text;
    let urls = std::iter::from_fn(move || {
        let from = &rest[rest.find(START)?..];
        let (url, after) = from.split_at(from.find(is_end).unwrap_or(from.len()));
        rest = after;
        Some(url)
    });
    urls.filter(|url| url.len() > START.len())
}

/// The tool that a URL leads to, if that is one for designs.
pub(crate) fn design_provider<'a>(url: &str, custom: &'a [CustomDesignPattern]) -> Option<&'a str> {
    const KNOWN: [(&str, &[&str]); 4] = [
        ("figma", &["figma.com/design/", "figma.com/file/", "figma.com/proto/"]),
        ("framer", &["framer.com/projects/", ".framer.website", "framer.link/"]),
        ("claude_artifact", &["claude.ai/artifacts/", "claude.site/artifacts/"]),
        ("penpot", &["penpot.app/"]),
    ];
    let url = url.to_ascii_lowercase();
    let known = KNOWN.iter().find(|(_, parts)| parts.iter().any(|part| url.contains(part))).map(|(provider, _)| *provider);
    known.or_else(|| {
        let configured = custom.iter().find(|c| url.contains(&c.host_contains.to_ascii_lowercase()));
        configured.map(|c| c.provider.as_str())
    })
}

/// The id and the label of the design behind a URL. In Figma, they name the frame in the file.
pub(crate) fn design_id_and_label(provider: &str, url: &str) -> (String, String) {
    if provider == "figma" {
        let mut parts = url.split('/').skip(4);
        let file = parts.next().unwrap_or("file");
        let title = parts.next().unwrap_or("frame").split('?').next().unwrap_or("frame");
        let node = url.split("node-id=").nth(1).and_then(|rest| rest.split('&').next());
        let node = node.map_or("root".to_string(), |node| node.replace('-', ":"));
        return (format!("{file}:{node}"), format!("{title} ({node})"));
    }
    let address = url.trim_start_matches("https://").trim_end_matches('/');
    let address = address.split('?').next().unwrap_or(address);
    let is_plain = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_';
    let id = address.chars().map(|c| if is_plain(c) { c } else { '_' }).take(64).collect();
    let label = address.rsplit('/').next().filter(|last| !last.is_empty()).unwrap_or(address);
    (id, label.to_string())
}

pub(crate) fn html_title(html: &str) -> Option<&str> {
    let lowercase = html.to_ascii_lowercase();
    let start = lowercase.find("<title>")? + "<title>".len();
    let end = lowercase[start..].find("</title>")? + start;
    Some(html[start..end].trim()).filter(|title| !title.is_empty())
}

pub(crate) fn html_testids(html: &str) -> impl Iterator<Item = &str> {
    html.split("data-testid=").skip(1).filter_map(|after| {
        let quote = after.chars().next().filter(|c| matches!(c, '"' | '\''))?;
        after[1..].split_once(quote).map(|(testid, _)| testid)
    })
}

/// The texts of buttons that are short and have no markup.
pub(crate) fn html_button_labels(html: &str) -> Vec<&str> {
    const END: &str = "</button>";
    let lowercase = html.to_ascii_lowercase();
    let mut labels = Vec::new();
    let mut at = 0;
    let find = |from: usize, text: &str| lowercase[from..].find(text).map(|i| from + i);
    while let Some(start) = find(at, "<button").and_then(|tag| find(tag, ">")).map(|end| end + 1) {
        let Some(end) = find(start, END) else { break };
        let label = html[start..end].trim();
        if !label.is_empty() && !label.contains('<') && label.len() <= 48 {
            labels.push(label);
        }
        at = end + END.len();
    }
    labels
}

/// `color.red` for `{"color": {"red": {"value": "#f00"}}}`
pub(crate) fn collect_token_paths(tokens: &serde_json::Value, prefix: &str, paths: &mut Vec<String>) {
    let Some(object) = tokens.as_object() else { return };
    if object.contains_key("value") || object.contains_key("$value") {
        if !prefix.is_empty() {
            paths.push(prefix.to_string());
        }
        return;
    }
    for (key, value) in object {
        let path = if prefix.is_empty() { key.clone() } else { format!("{prefix}.{key}") };
        collect_token_paths(value, &path, paths);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn code_connect_is_found_with_any_line_ends() {
        for end in ["\n", "\r\n"] {
            let source = ["// é", "import figma from 'f';", "figma.connect(Cart, 'https://figma.com/design/K', {});"].join(end);
            assert_eq!(code_connect(&source), Some(("Cart", "https://figma.com/design/K", 3)), "{source:?}");
        }
    }
}

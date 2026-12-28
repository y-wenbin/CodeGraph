//! Finds the handler that serves a called path: `GET /orders/123` is served by `GET /orders/:id`.

/// One `/`-separated part of a handler's path.
#[derive(Debug, PartialEq)]
enum Part {
    Fixed(String),
    Param { accepts: Accepts, optional: bool },
    /// Takes everything that is left: `*`, `{*path}`, `<path:p>`. Optional for `*path?`
    Rest { optional: bool },
}

/// What a parameter's declared type lets through.
#[derive(Debug, PartialEq)]
enum Accepts {
    Anything,
    Digits,
    Uuid,
}

/// One part of a called path. `${...}` stands for a value that is only known at run time.
#[derive(Debug, PartialEq)]
enum Called {
    Text(String),
    Value,
    /// `order-${id}`, or `orders${query}` with the text before the value at the end of the path
    Mixed { text_before_end: Option<String> },
}

const VALUE: char = '\u{0}';

pub struct Handler {
    /// `GET /orders/:id`
    pub name: String,
    method: String,
    parts: Vec<Part>,
}

impl Handler {
    /// `None` for paths with a syntax we can't match reliably, such as `/files/{name}.pdf`.
    pub fn parse(name: &str) -> Option<Self> {
        let (method, path) = name.split_once(' ')?;
        let parts = split_path(path).into_iter().map(parse_part).collect::<Option<Vec<_>>>()?;
        Some(Self { name: name.to_string(), method: method.to_string(), parts })
    }
}

/// The handler a router would choose for `called` (`GET /orders/123`): fixed parts beat parameters, and
/// parameters beat catch-alls, from left to right. `None` when two fit equally well, because which one
/// answers then depends on the order they are registered in.
pub fn find_handler<'a>(handlers: &'a [Handler], called: &str) -> Option<&'a Handler> {
    let (method, path) = called.split_once(' ')?;
    let called_parts = parse_called(path);
    let mut fitting: Vec<_> = handlers
        .iter()
        .filter(|h| h.method == method || h.method == "ANY")
        .filter_map(|h| {
            let rank = match_parts(&h.parts, &called_parts)?;
            // `/:slug` fits every short path, and is often mounted under a prefix that we don't see
            rank.contains(&FIXED).then_some(((rank, h.method == "ANY"), h))
        })
        .collect();
    fitting.sort_by(|(a, _), (b, _)| a.cmp(b));
    match fitting.as_slice() {
        [(best, _), (next, _), ..] if best == next => None,
        fitting => fitting.first().map(|(_, h)| *h),
    }
}

const FIXED: u8 = 0;
const PARAM: u8 = 1;
const REST: u8 = 2;

fn match_parts(parts: &[Part], called: &[Called]) -> Option<Vec<u8>> {
    let mut rank = Vec::with_capacity(parts.len());
    let mut called = called.iter();
    for part in parts {
        let value = called.next();
        match (part, value) {
            (Part::Rest { .. }, Some(_)) => {
                rank.push(REST);
                return Some(rank);
            }
            (Part::Fixed(text), Some(value)) if is_fixed_match(text, value) => rank.push(FIXED),
            (Part::Param { accepts, .. }, Some(value)) if accepts.fits(value) => rank.push(PARAM),
            (Part::Param { optional: true, .. } | Part::Rest { optional: true }, None) => {}
            _ => return None,
        }
    }
    called.next().is_none().then_some(rank)
}

fn is_fixed_match(text: &str, called: &Called) -> bool {
    match called {
        Called::Text(t) => t == text,
        // `/orders${query}`: what is added to a complete name at the end is a query string
        Called::Mixed { text_before_end: Some(t) } => t == text,
        Called::Mixed { .. } | Called::Value => false,
    }
}

impl Accepts {
    fn parse(declared: &str) -> Self {
        let declared = declared.to_ascii_lowercase();
        if declared.contains("int") || declared.contains(r"\d") || declared.contains("[0-9]") {
            Self::Digits
        } else if declared.contains("uuid") || declared.contains("guid") {
            Self::Uuid
        } else {
            Self::Anything
        }
    }

    fn fits(&self, called: &Called) -> bool {
        match (self, called) {
            (Self::Anything, _) | (_, Called::Value) => true,
            (Self::Digits, Called::Text(t)) => t.bytes().all(|b| b.is_ascii_digit()),
            (Self::Uuid, Called::Text(t)) => {
                t.len() == 36 && t.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-')
            }
            (_, Called::Mixed { .. }) => false,
        }
    }
}

/// Understands `:id`, `{id}`, `<id>` and `*`, with optional types: `:id(\d+)`, `{id:int}`, `<int:id>`.
fn parse_part(part: &str) -> Option<Part> {
    let inside = |open, close| part.strip_prefix(open).and_then(|p| p.strip_suffix(close));
    if part.starts_with('*') {
        return Some(Part::Rest { optional: part.ends_with('?') });
    }
    if let Some(body) = part.strip_prefix(':') {
        let name_len = body.find(|c: char| !c.is_alphanumeric() && c != '_').unwrap_or(body.len());
        let (declared, suffix) = match body[name_len..].rsplit_once(')') {
            Some((declared, suffix)) => (declared, suffix),
            None => ("", &body[name_len..]),
        };
        return match suffix {
            "" | "?" => {
                Some(Part::Param { accepts: Accepts::parse(declared), optional: suffix == "?" })
            }
            "*" | "+" => Some(Part::Rest { optional: suffix == "*" }),
            _ => None,
        };
    }
    if let Some(body) = inside('{', '}') {
        let (name, declared) = body.split_once(':').unwrap_or((body, ""));
        if name.starts_with('*') || declared == "path" {
            return Some(Part::Rest { optional: false });
        }
        let optional = body.ends_with('?');
        return Some(Part::Param { accepts: Accepts::parse(declared), optional });
    }
    if let Some(body) = inside('<', '>') {
        let declared = body.split_once(':').map_or("", |(declared, _)| declared);
        if declared == "path" {
            return Some(Part::Rest { optional: false });
        }
        return Some(Part::Param { accepts: Accepts::parse(declared), optional: false });
    }
    (!part.contains(['{', '<', '*'])).then(|| Part::Fixed(part.to_string()))
}

fn parse_called(path: &str) -> Vec<Called> {
    let mut plain = String::with_capacity(path.len());
    let mut rest = path;
    while let Some((before, after)) = rest.split_once("${") {
        plain.push_str(before);
        plain.push(VALUE);
        let mut depth = 1;
        let end = after.find(|c| {
            depth += i32::from(c == '{') - i32::from(c == '}');
            depth == 0
        });
        rest = end.map_or("", |end| &after[end + 1..]);
    }
    plain.push_str(rest);

    let without_query = plain.split(['?', '#']).next().unwrap_or("");
    let parts: Vec<&str> = without_query.split('/').filter(|p| !p.is_empty()).collect();
    let last = parts.len().saturating_sub(1);
    let ends_path = !without_query.ends_with('/');
    let parse = |(i, part): (usize, &&str)| match part.find(VALUE) {
        None => Called::Text(part.to_string()),
        Some(0) if part.len() == 1 => Called::Value,
        Some(at) => Called::Mixed {
            text_before_end: (i == last && ends_path && at > 0 && at + 1 == part.len())
                .then(|| part[..at].to_string()),
        },
    };
    parts.iter().enumerate().map(parse).collect()
}

/// Splits at `/`, but not inside `{id:[^/]+}` or `:id(a/b)`.
fn split_path(path: &str) -> Vec<&str> {
    let mut depth = 0;
    path.split(|c| {
        match c {
            '{' | '(' | '<' | '[' => depth += 1,
            '}' | ')' | '>' | ']' => depth -= 1,
            _ => {}
        }
        c == '/' && depth == 0
    })
    .filter(|p| !p.is_empty())
    .collect()
}

/// Reads the path at the start of a call's arguments. Joined strings become a template, so
/// `"/orders/" + id + "/items"` gives `/orders/${id}/items`.
pub fn read_called_path(args: &str) -> Option<String> {
    let (mut path, mut rest) = read_string(args)?;
    while let Some(next) = rest.trim_start().strip_prefix('+') {
        if let Some((text, after)) = read_string(next) {
            path.push_str(&text);
            rest = after;
        } else {
            let end = end_of_expression(next, &['+', ',', ';']);
            path.push_str(&format!("${{{}}}", next[..end].trim()));
            rest = &next[end..];
        }
    }
    Some(path)
}

/// The last argument of a call, if it is a plain name: `save` in `app.post("/orders", auth, save)`.
pub fn read_named_handler(args: &str) -> Option<&str> {
    let args = &args[..end_of_expression(args, &[])];
    let mut last = "";
    let mut rest = args;
    while !rest.trim().is_empty() {
        let end = end_of_expression(rest, &[',']);
        last = rest[..end].trim();
        rest = rest[end..].strip_prefix(',').unwrap_or("");
    }
    let is_name = last.starts_with(|c: char| c.is_alphabetic() || c == '_' || c == '$')
        && last.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '$');
    is_name.then_some(last)
}

/// The method a `fetch` call asks for in its options: `{ method: "DELETE" }`.
pub fn read_fetch_method(args: &str) -> Option<&'static str> {
    let args = &args[..end_of_expression(args, &[])];
    let options = &args[end_of_expression(args, &[','])..];
    let named = options.match_indices("method").find_map(|(at, word)| {
        let value = options[at + word.len()..].trim_start_matches(['"', '\'']).trim_start();
        let (text, _) = read_string(value.strip_prefix([':', '='])?)?;
        ["GET", "POST", "PUT", "PATCH", "DELETE", "HEAD", "OPTIONS"]
            .into_iter()
            .find(|m| m.eq_ignore_ascii_case(&text))
    });
    // `fetch("/orders", postOptions(body))`
    named.or_else(|| options.to_ascii_lowercase().contains("post").then_some("POST"))
}

fn read_string(s: &str) -> Option<(String, &str)> {
    let s = s.trim_start();
    let quote = s.chars().next().filter(|c| matches!(c, '"' | '\'' | '`'))?;
    let bytes = s.as_bytes();
    let mut i = 1usize;
    let mut escaped = false;
    while i < bytes.len() {
        let b = bytes[i];
        if escaped {
            escaped = false;
            i += 1;
            continue;
        }
        if b == b'\\' {
            escaped = true;
            i += 1;
            continue;
        }
        // Inside JS/TS template strings, skip `${ ... }` expressions (including nested backticks)
        if quote == '`' && b == b'$' && bytes.get(i + 1) == Some(&b'{') {
            let expr_len = end_of_expression(&s[i + 2..], &[]);
            let close_brace = i + 2 + expr_len;
            if close_brace < bytes.len() && bytes[close_brace] == b'}' {
                i = close_brace + 1;
                continue;
            }
            return None;
        }
        if b == quote as u8 {
            return Some((s[1..i].to_string(), &s[i + 1..]));
        }
        i += 1;
    }
    None
}

/// Where the expression at the start of `s` ends: at one of `stops`, or at the bracket that closes the
/// surrounding call. Brackets and strings inside the expression are skipped.
fn end_of_expression(s: &str, stops: &[char]) -> usize {
    let mut depth = 0;
    let mut quote = None;
    let mut escaped = false;
    for (at, c) in s.char_indices() {
        if let Some(q) = quote {
            if !escaped && c == q {
                quote = None;
            }
            escaped = c == '\\' && !escaped;
            continue;
        }
        match c {
            '"' | '\'' | '`' => quote = Some(c),
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' if depth == 0 => return at,
            ')' | ']' | '}' => depth -= 1,
            _ if depth == 0 && stops.contains(&c) => return at,
            _ => {}
        }
    }
    s.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn served_by(handlers: &[&str], called: &str) -> Option<String> {
        let handlers: Vec<Handler> = handlers.iter().filter_map(|h| Handler::parse(h)).collect();
        find_handler(&handlers, called).map(|h| h.name.clone())
    }

    #[test]
    fn every_framework_syntax_matches_a_real_value() {
        for pattern in [
            "/orders/:id", "/orders/:id?", r"/orders/:id(\d+)", "/orders/{id}", "/orders/{id:int}",
            "/orders/{id:[^/]+}", "/orders/<id>", "/orders/<int:id>", "/orders/*", "/orders/{*rest}",
            "/orders/<path:rest>", "/orders/{rest:path}",
        ] {
            let handler = format!("GET {pattern}");
            for called in ["/orders/123", "/orders/${id}", "/orders/123?full=1", "/orders/${f({ a: 1 })}/"] {
                assert_eq!(served_by(&[&handler], &format!("GET {called}")).as_ref(), Some(&handler), "{called}");
            }
            assert_eq!(served_by(&[&handler], "GET /invoices/123"), None, "{pattern}");
            assert_eq!(served_by(&[&handler], "POST /orders/123"), None, "{pattern}");
        }
    }

    #[test]
    fn the_most_specific_handler_wins_whatever_the_order() {
        let mut handlers = ["GET /orders/*", "GET /orders/:id", "ANY /orders/:id", "GET /orders/new", "GET /:a/new"];
        for _ in 0..2 {
            assert_eq!(served_by(&handlers, "GET /orders/new").unwrap(), "GET /orders/new");
            assert_eq!(served_by(&handlers, "GET /orders/7").unwrap(), "GET /orders/:id");
            assert_eq!(served_by(&handlers, "PUT /orders/7").unwrap(), "ANY /orders/:id");
            assert_eq!(served_by(&handlers, "GET /orders/7/items").unwrap(), "GET /orders/*");
            handlers.reverse();
        }
    }

    #[test]
    fn a_doubtful_match_is_no_match() {
        assert_eq!(served_by(&["GET /orders/:id", "GET /orders/:slug"], "GET /orders/7"), None);
        assert_eq!(served_by(&["GET /orders/:id", "GET /orders/{id}", "GET /orders/7"], "GET /orders/7").as_deref(), Some("GET /orders/7"));
        assert_eq!(served_by(&["GET /:slug", "GET /*"], "GET /login"), None);
        assert_eq!(served_by(&["GET /orders/{id:int}"], "GET /orders/new"), None);
        assert_eq!(served_by(&["GET /orders/{id:guid}"], "GET /orders/new"), None);
        assert_eq!(served_by(&["GET /orders/:id"], "GET /orders/1/items"), None);
        assert_eq!(served_by(&["GET /orders"], "GET /orders/1"), None);
        assert_eq!(served_by(&["GET /files/{name}.pdf"], "GET /files/a.pdf"), None);
        assert_eq!(served_by(&["GET /api/orders"], "GET /api/${kind}"), None);
        assert_eq!(served_by(&["GET /orders/:id?"], "GET /orders").as_deref(), Some("GET /orders/:id?"));
        assert_eq!(served_by(&["GET /orders", "GET /:x"], "GET /orders${query}").as_deref(), Some("GET /orders"));
    }

    #[test]
    fn called_paths_and_methods_are_read_from_the_source() {
        for (args, path) in [
            (r#""/orders/" + id)"#, "/orders/${id}"),
            (r#""/orders/" + encodeURIComponent(o.id) + "/items", {})"#, "/orders/${encodeURIComponent(o.id)}/items"),
            (r#"`/orders/${id}`)"#, "/orders/${id}"),
            (r#"'/orders', { a: b + c })"#, "/orders"),
        ] {
            assert_eq!(read_called_path(args).as_deref(), Some(path));
        }
        for (args, method) in [
            (r#""/posts/7")"#, None),
            (r#""/x", { method: "DELETE" }); fetch("/y", { method: "PUT" })"#, Some("DELETE")),
            ("`/x`, {\n  headers: h(),\n  method: 'patch',\n})", Some("PATCH")),
            (r#""/x", { body: JSON.stringify({ method: "card" }), method: "PUT" })"#, Some("PUT")),
            (r#""/x", postOptions(body))"#, Some("POST")),
            (r#""/x"); post()"#, None),
        ] {
            assert_eq!(read_fetch_method(args), method, "{args}");
        }
    }
}

//! Names and titles come from code, tickets and designs. In generated Markdown they stay texts: on one line,
//! without links, images, HTML or a heading of their own.

pub fn markdown_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in one_line(text).chars() {
        if matches!(c, '\\' | '`' | '*' | '_' | '~' | '|' | '&' | '[' | ']' | '<' | '>') {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// Code between backticks, as many as it takes to be longer than those inside.
pub fn markdown_code(text: &str) -> String {
    let text = one_line(text);
    let longest = text.split(|c| c != '`').map(str::len).max().unwrap_or(0);
    let (fence, pad) = ("`".repeat(longest + 1), if longest > 0 { " " } else { "" });
    format!("{fence}{pad}{text}{pad}{fence}")
}

/// The text of a Mermaid node, between double quotes. Mermaid has its own character codes.
pub(crate) fn mermaid_label(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in one_line(text).chars() {
        match c {
            '"' | '#' | '&' | '%' | '<' | '>' | '`' | ';' => out.push_str(&format!("#{};", c as u32)),
            _ => out.push(c),
        }
    }
    out
}

fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn texts_can_not_become_markup() {
        assert_eq!(markdown_text("a\n# b <img src=x> [c](d) `e`"), r"a # b \<img src=x\> \[c\](d) \`e\`");
        assert_eq!(markdown_text("a|b _c_ ~~d~~ &lt;"), r"a\|b \_c\_ \~\~d\~\~ \&lt;");
        assert_eq!(markdown_code("a.ts"), "`a.ts`");
        assert_eq!(markdown_code("a`\n<b>"), "`` a` <b> ``");
        assert_eq!(mermaid_label("a\"]\nclick a \"javascript:x\""), "a#34;] click a #34;javascript:x#34;");
        assert_eq!(mermaid_label("%%{init: {}}%% <b>"), "#37;#37;{init: {}}#37;#37; #60;b#62;");
    }
}

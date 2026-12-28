//! Finds the tables that SQL statements in string literals read and write.

use cartographer_parser::{SourceText, RUNTIME_VALUE};
use std::collections::HashMap;
use std::ops::Range;

#[derive(Debug, PartialEq, Eq)]
pub struct TableUse {
    pub table: String,
    pub is_write: bool,
    /// Byte offset of the table name in the source file
    pub offset: usize,
}

/// Table uses in the statements that this file runs. SQL that is quoted inside other source code, as in
/// `"db.query('SELECT ...')"`, does not start its literal and is left out.
pub fn find_table_uses(text: &SourceText<'_>) -> Vec<TableUse> {
    text.joined_strings().iter().flat_map(|s| parse_statements(&s.text, s.offset)).collect()
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Token<'a> {
    Word(&'a str),
    Quoted(&'a str),
    Symbol(char),
}

impl<'a> Token<'a> {
    fn is(self, keyword: &str) -> bool {
        matches!(self, Token::Word(w) if w.eq_ignore_ascii_case(keyword))
    }

    fn is_any(self, keywords: &[&str]) -> bool {
        keywords.iter().any(|k| self.is(k))
    }

    /// Written with small letters only.
    fn is_lowercase(self) -> bool {
        matches!(self, Token::Word(w) if !w.contains(|c: char| c.is_ascii_uppercase()))
    }

    fn is_uppercase(self) -> bool {
        matches!(self, Token::Word(w) if !w.contains(|c: char| c.is_ascii_lowercase()))
    }
}

/// `trim(x FROM y)`: here `FROM` does not name a table.
const FUNCTIONS_WITH_FROM: &[&str] = &["EXTRACT", "SUBSTRING", "TRIM", "OVERLAY", "POSITION"];

/// Words before `UPDATE` that make it part of another clause, such as `ON CONFLICT DO UPDATE`.
const NOT_AN_UPDATE_AFTER: &[&str] = &["DO", "KEY", "FOR", "ON", "OR", "BEFORE", "AFTER", "THEN", "OF"];

/// Words between a verb or clause and its table.
const BEFORE_TABLE: &[&str] =
    &["ONLY", "LATERAL", "TABLE", "IGNORE", "QUICK", "LOW_PRIORITY", "HIGH_PRIORITY", "DELAYED"];

const ENDS_FROM_CLAUSE: &[&str] = &[
    "WHERE", "GROUP", "ORDER", "HAVING", "LIMIT", "SET", "WINDOW", "UNION", "EXCEPT", "INTERSECT",
    "RETURNING", "SELECT", "FETCH", "OFFSET", "VALUES", "CLUSTER", "DISTRIBUTE", "SORT", "START",
    "CONNECT", "QUALIFY",
];

const SCHEMA_OBJECTS: &[&str] = &[
    "TABLE", "VIEW", "INDEX", "TRIGGER", "FUNCTION", "PROCEDURE", "SCHEMA", "DATABASE", "SEQUENCE",
    "TEMP", "TEMPORARY", "UNIQUE", "MATERIALIZED", "VIRTUAL", "GLOBAL", "LOCAL", "UNLOGGED", "EXTERNAL",
];

/// What applies inside one pair of parentheses.
#[derive(Clone, Copy, Default)]
struct Scope {
    is_function_with_from: bool,
    in_from_clause: bool,
}

/// The tokens of one literal, with what would otherwise be searched again and again.
struct Statements<'a> {
    tokens: Vec<(Token<'a>, usize)>,
    /// The `)` for each `(`
    closing: Vec<usize>,
    /// Whether `SET` follows in the same statement
    has_set_after: Vec<bool>,
}

impl<'a> Statements<'a> {
    fn new(sql: &'a str) -> Self {
        let tokens = tokenize(sql);
        let mut closing = vec![usize::MAX; tokens.len()];
        let mut has_set_after = vec![false; tokens.len()];
        let mut open = Vec::new();
        for (i, (token, _)) in tokens.iter().enumerate() {
            match token {
                Token::Symbol('(') => open.push(i),
                Token::Symbol(')') => {
                    if let Some(start) = open.pop() {
                        closing[start] = i;
                    }
                }
                _ => {}
            }
        }
        let mut has_set = false;
        for (i, (token, _)) in tokens.iter().enumerate().rev() {
            has_set_after[i] = has_set;
            has_set = (has_set || token.is("SET")) && *token != Token::Symbol(';');
        }
        Self { tokens, closing, has_set_after }
    }

    /// Past the end, everything looks like the end of a statement.
    fn token(&self, at: usize) -> Token<'a> {
        self.tokens.get(at).map_or(Token::Symbol(';'), |(t, _)| *t)
    }

    fn skip_modifiers(&self, mut at: usize) -> usize {
        loop {
            match self.token(at) {
                // `UPDATE OR IGNORE orders`
                t if t.is("OR") => at += 2,
                t if t.is("TOP") && self.token(at + 1) == Token::Symbol('(') => {
                    at = self.closing[at + 1].saturating_add(1);
                }
                t if t.is_any(BEFORE_TABLE) => at += 1,
                _ => return at,
            }
        }
    }

    /// Any of its statements starts like SQL. One word is not enough: labels and messages start with
    /// `select`, `update` and `delete` too.
    fn is_sql(&self) -> bool {
        let mut is_start = true;
        for i in 0..self.tokens.len() {
            match self.token(i) {
                Token::Symbol(';') => is_start = true,
                Token::Symbol('(') if is_start => {}
                _ if is_start && self.starts_statement(i) => return true,
                _ => is_start = false,
            }
        }
        false
    }

    fn starts_statement(&self, at: usize) -> bool {
        let verb = self.token(at);
        let next = self.token(at + 1);
        // `Delete from favorites` is a label, `Delete From Orders` is a statement
        let fits = |keyword: Token<'_>| verb.is_lowercase() || verb.is_uppercase() || !keyword.is_lowercase();
        if verb.is("SELECT") {
            return verb.is_uppercase() || self.is_column_list(at + 1, !verb.is_lowercase());
        }
        if verb.is_any(&["INSERT", "REPLACE", "MERGE"]) {
            let into = self.token(self.skip_modifiers(at + 1));
            return into.is("INTO") && fits(into);
        }
        if verb.is("DELETE") {
            let from = self.token(self.skip_modifiers(at + 1));
            return from.is("FROM") && fits(from) || !self.deleted_aliases(at).is_empty();
        }
        if verb.is("UPDATE") {
            return self.has_set_after[at] && (verb.is_uppercase() || self.is_update_target(at + 1, &fits));
        }
        if verb.is("WITH") {
            let name = if next.is("RECURSIVE") { at + 2 } else { at + 1 };
            return self.end_of_cte_head(name).is_some();
        }
        if verb.is_any(&["CREATE", "ALTER", "DROP", "TRUNCATE"]) {
            let object = if next.is("OR") { self.token(at + 3) } else { next };
            return object.is_any(SCHEMA_OBJECTS) && fits(object);
        }
        if verb.is("EXPLAIN") || verb.is("BEGIN") {
            return (at + 1..at + 5).any(|i| self.token(i).is_any(&["SELECT", "INSERT", "UPDATE", "DELETE", "WITH"])
                && self.starts_statement(i));
        }
        // Statements that hold others: `DECLARE c CURSOR FOR SELECT`, `COPY (SELECT ...) TO`
        verb.is_uppercase()
            && (verb.is_any(&["DECLARE", "DO", "PRAGMA"])
                || verb.is("IF") && next.is_any(&["EXISTS", "NOT"])
                || verb.is("COPY") && next == Token::Symbol('('))
    }

    /// `id, o.total sum, count(*) n FROM`, but not `an option FROM`: columns are never two plain words.
    fn is_column_list(&self, start: usize, needs_more: bool) -> bool {
        let mut at = start;
        let mut is_plain = true;
        let mut has_words = false;
        let mut has_sign = false;
        if self.token(at).is("DISTINCT") {
            at += 1;
        }
        loop {
            let token = self.token(at);
            if token == Token::Symbol(';') {
                return has_sign;
            }
            if token.is("CASE") {
                return true;
            }
            if token.is("FROM") || token == Token::Symbol(',') {
                if has_words && is_plain {
                    return false;
                }
                has_sign |= token == Token::Symbol(',');
                (is_plain, has_words) = (true, false);
                if token.is("FROM") {
                    break;
                }
            } else if matches!(token, Token::Word(_)) {
                let next = self.token(at + 1);
                has_words |= matches!(next, Token::Word(_)) && !next.is_any(&["FROM", "AS"]) && !token.is("AS");
            } else {
                has_sign |= matches!(token, Token::Symbol('*' | '.' | '('));
                is_plain = false;
            }
            at = match self.closing.get(at) {
                Some(&end) if end != usize::MAX => end + 1,
                _ => at + 1,
            };
        }
        // `Select item from menu` could be either
        let has_clause = || {
            (at..self.tokens.len())
                .map(|i| self.token(i))
                .take_while(|t| *t != Token::Symbol(';'))
                .any(|t| t.is_any(&["WHERE", "JOIN", "ORDER"]))
        };
        !needs_more || has_sign || has_clause()
    }

    /// `orders SET`, `orders AS o SET`, `orders o JOIN`, but not `profile and set`.
    fn is_update_target(&self, at: usize, fits: &dyn Fn(Token<'_>) -> bool) -> bool {
        let mut at = self.skip_modifiers(at);
        while self.token(at + 1) == Token::Symbol('.') {
            at += 2;
        }
        if matches!(self.token(at), Token::Word(name) if is_reserved(name)) {
            return false;
        }
        at += 1;
        if self.token(at).is("AS") {
            at += 1;
        }
        if matches!(self.token(at), Token::Word(alias) if !is_reserved(alias)) && !self.token(at).is("JOIN") {
            at += 1;
        }
        let next = self.token(at);
        next.is("SET") && fits(next) || next.is("JOIN") || next == Token::Symbol(',')
    }

    /// `o` in `DELETE o FROM orders o JOIN ...`. The name comes back after `FROM`; in `delete files
    /// from folder` it does not.
    fn deleted_aliases(&self, delete: usize) -> Vec<&'a str> {
        let mut aliases = Vec::new();
        let mut at = delete + 1;
        while let Token::Word(name) = self.token(at) {
            if name.eq_ignore_ascii_case("FROM") {
                break;
            }
            aliases.push(name);
            at += if self.token(at + 1) == Token::Symbol(',') { 2 } else { 1 };
        }
        let is_used_again = |alias: &&str| {
            (at + 1..self.tokens.len())
                .map(|i| self.token(i))
                .take_while(|t| *t != Token::Symbol(';'))
                .any(|t| t.is(alias))
        };
        if !self.token(at).is("FROM") || aliases.len() > 8 || !aliases.iter().all(is_used_again) {
            aliases.clear();
        }
        aliases
    }

    /// The `(` in `recent (id) AS MATERIALIZED (`, when a common table expression starts at `at`.
    fn end_of_cte_head(&self, at: usize) -> Option<usize> {
        if !matches!(self.token(at), Token::Word(_) | Token::Quoted(_)) {
            return None;
        }
        let mut next = at + 1;
        if self.token(next) == Token::Symbol('(') {
            next = self.closing[next].checked_add(1)?;
        }
        if !self.token(next).is("AS") {
            return None;
        }
        next += 1;
        while self.token(next).is_any(&["NOT", "MATERIALIZED"]) {
            next += 1;
        }
        (self.token(next) == Token::Symbol('(')).then_some(next)
    }

    /// Where each common table expression can be used, as token positions by name.
    fn common_tables(&self) -> HashMap<String, Vec<Range<usize>>> {
        let mut tables: HashMap<String, Vec<Range<usize>>> = HashMap::new();
        if !self.tokens.iter().any(|(t, _)| t.is("WITH")) {
            return tables;
        }
        let unions: Vec<usize> =
            (0..self.tokens.len()).filter(|i| self.token(*i).is("UNION")).collect();
        let has_union = |body: Range<usize>| {
            unions.get(unions.partition_point(|i| *i < body.start)).is_some_and(|i| *i < body.end)
        };
        let mut open: Vec<(String, usize)> = Vec::new();
        let mut is_recursive = false;
        for i in 0..=self.tokens.len() {
            let token = self.token(i);
            if token == Token::Symbol(';') {
                for (name, start) in open.drain(..) {
                    tables.entry(name).or_default().push(start..i);
                }
                is_recursive = false;
            }
            is_recursive |= token.is("RECURSIVE");
            let (Token::Word(name) | Token::Quoted(name)) = token else {
                continue;
            };
            let Some(body) = self.end_of_cte_head(i) else {
                continue;
            };
            let end = self.closing[body].min(self.tokens.len());
            // `WITH orders AS (SELECT * FROM orders)` reads the real table. Some databases leave out
            // `RECURSIVE`, but recursion always needs a `UNION`.
            let is_recursive = is_recursive || has_union(body..end);
            open.push((name.to_ascii_lowercase(), if is_recursive { i } else { end }));
        }
        tables
    }
}

fn parse_statements(sql: &str, base: usize) -> Vec<TableUse> {
    let sql = Statements::new(sql);
    if !sql.is_sql() {
        return Vec::new();
    }
    let common_tables = sql.common_tables();
    let mut uses = Vec::new();
    let mut scopes = vec![Scope::default()];
    let mut verb = Token::Symbol(';');
    let mut deleted: Vec<&str> = Vec::new();
    // Set where a table name has to follow, to whether that table is written
    let mut expected: Option<bool> = None;
    let mut at = 0;
    while at < sql.tokens.len() {
        let token = sql.token(at);
        if let Some(is_write) = expected.take() {
            if token == Token::Symbol('(') && !is_write {
                scopes.push(Scope { in_from_clause: true, ..Scope::default() });
                expected = Some(false);
                at += 1;
                continue;
            }
            if let Some(found) = read_table_name(&sql, at, is_write) {
                let is_common = || {
                    let ranges = common_tables.get(&found.name.to_ascii_lowercase());
                    !found.is_qualified && ranges.is_some_and(|r| r.iter().any(|r| r.contains(&at)))
                };
                let alias = sql.token(found.end + usize::from(sql.token(found.end).is("AS")));
                let is_deleted = deleted.iter().any(|d| d.eq_ignore_ascii_case(found.name) || alias.is(d));
                if is_write || is_deleted || !is_common() {
                    uses.push(TableUse {
                        table: found.name.to_ascii_lowercase(),
                        is_write: is_write || is_deleted,
                        offset: base + found.offset,
                    });
                }
                at = found.end;
                continue;
            }
        }

        let previous = if at == 0 { Token::Symbol(';') } else { sql.token(at - 1) };
        let depth = scopes.len();
        let mut next = at + 1;
        let scope = &mut scopes[depth - 1];
        match token {
            Token::Symbol('(') => {
                let is_function_with_from = previous.is_any(FUNCTIONS_WITH_FROM);
                scopes.push(Scope { is_function_with_from, in_from_clause: false });
            }
            Token::Symbol(')') if depth > 1 => {
                scopes.pop();
            }
            Token::Symbol(';') => {
                scopes = vec![Scope::default()];
                verb = token;
                deleted.clear();
            }
            Token::Symbol(',') if scope.in_from_clause => expected = Some(false),
            // `a IS DISTINCT FROM b` compares two values
            t if t.is("FROM") && !scope.is_function_with_from && !previous.is("DISTINCT") => {
                scope.in_from_clause = true;
                next = sql.skip_modifiers(next);
                expected = Some(false);
            }
            t if t.is("JOIN") => {
                scope.in_from_clause = true;
                next = sql.skip_modifiers(next);
                expected = Some(false);
            }
            t if t.is("USING") && verb.is_any(&["MERGE", "DELETE"]) => {
                if verb.is("MERGE") || sql.token(next) != Token::Symbol('(') {
                    scope.in_from_clause = true;
                    expected = Some(false);
                }
            }
            t if t.is_any(&["INSERT", "REPLACE", "MERGE"]) => {
                let into = sql.skip_modifiers(next);
                if sql.token(into).is("INTO") {
                    verb = t;
                    next = sql.skip_modifiers(into + 1);
                    expected = Some(true);
                }
            }
            t if t.is("TRUNCATE")
                && (previous == Token::Symbol(';') || previous.is_any(&["BEGIN", "THEN"])) =>
            {
                next = sql.skip_modifiers(next);
                expected = Some(true);
                verb = t;
            }
            // `TRUNCATE TABLE orders, users`
            Token::Symbol(',') if verb.is("TRUNCATE") => {
                next = sql.skip_modifiers(next);
                expected = Some(true);
            }
            t if t.is("DELETE") => {
                verb = t;
                let from = sql.skip_modifiers(next);
                if sql.token(from).is("FROM") {
                    scope.in_from_clause = true;
                    next = sql.skip_modifiers(from + 1);
                    expected = Some(true);
                } else {
                    deleted = sql.deleted_aliases(at);
                }
            }
            t if t.is("UPDATE") => {
                scope.in_from_clause = false;
                let is_statement = sql.has_set_after[at]
                    && !previous.is_any(NOT_AN_UPDATE_AFTER)
                    && !sql.token(next).is_any(&["AS", "ON", "SET"]);
                if is_statement {
                    verb = t;
                    next = sql.skip_modifiers(next);
                    scope.in_from_clause = true;
                    expected = Some(true);
                }
            }
            // `FROM orders FOR UPDATE OF a, b`, but `FROM prices FOR SYSTEM_TIME AS OF x, b`
            t if t.is("FOR") => scope.in_from_clause &= sql.token(next).is("SYSTEM_TIME"),
            t if t.is_any(ENDS_FROM_CLAUSE) => scope.in_from_clause = false,
            _ => {}
        }
        at = next;
    }
    uses
}

struct TableName<'a> {
    name: &'a str,
    is_qualified: bool,
    offset: usize,
    /// The token after the name
    end: usize,
}

/// The last part of `public.orders`. `None` for subqueries, functions such as `generate_series(...)`,
/// and names that are only known at run time.
fn read_table_name<'a>(sql: &Statements<'a>, start: usize, is_write: bool) -> Option<TableName<'a>> {
    let is_dot = |at: usize| sql.token(at) == Token::Symbol('.');
    let mut at = start;
    while is_dot(at + 1) {
        at += 2;
        // `shop..orders`
        while is_dot(at) {
            at += 1;
        }
    }
    let (token, mut offset) = *sql.tokens.get(at)?;
    let (name, is_quoted) = match token {
        Token::Word(name) if !is_reserved(name) => (name, false),
        Token::Quoted(name) => (name, true),
        _ => return None,
    };
    let is_whole = match sql.tokens.get(at + 1) {
        // `INSERT INTO audit (id)`, but not `FROM generate_series(1, 5)`
        Some((Token::Symbol('('), _)) => is_write,
        // `orders_${year}`
        Some((Token::Symbol(RUNTIME_VALUE), next)) => offset + name.len() < *next,
        _ => true,
    };
    // BigQuery quotes the whole path: `shop.sales.orders`
    let last_part = name.rfind('.').map_or(0, |dot| dot + 1);
    let is_qualified = at > start || last_part > 0;
    let name = &name[last_part..];
    offset += last_part;
    let is_name = name.starts_with(|c: char| c.is_alphabetic() || c == '_')
        && name.chars().all(|c| {
            c.is_alphanumeric() || matches!(c, '_' | '$' | '-') || is_quoted && c == ' '
        });
    // The rest of `'orders_' + year` is unknown
    let is_complete = is_whole && !name.ends_with('_') && name.chars().count() >= 2;
    (is_name && is_complete).then_some(TableName { name, is_qualified, offset, end: at + 1 })
}

fn is_reserved(word: &str) -> bool {
    matches!(
        word.to_ascii_uppercase().as_str(),
        "SELECT" | "WHERE" | "VALUES" | "SET" | "INTO" | "FROM" | "TABLE" | "DUAL" | "AS" | "ON" | "AND"
            | "OR" | "WITH" | "STDIN"
            // English prose: `delete from the list`
            | "THE" | "AN" | "THIS" | "THAT" | "THESE" | "YOUR" | "OUR" | "THEIR" | "ITS"
            | "EACH" | "ALL" | "ANY" | "EVERY"
    )
}

/// Finds closing characters, and never searches the same text twice for one that is missing.
#[derive(Default)]
struct Closers {
    missing: Vec<&'static str>,
}

impl Closers {
    fn find(&mut self, text: &str, closer: &'static str) -> Option<usize> {
        if self.missing.contains(&closer) {
            return None;
        }
        let found = text.find(closer);
        if found.is_none() {
            self.missing.push(closer);
        }
        found
    }
}

fn tokenize(sql: &str) -> Vec<(Token<'_>, usize)> {
    let mut tokens = Vec::new();
    let mut closers = Closers::default();
    let is_word = |c: char| c.is_alphanumeric() || matches!(c, '_' | '$');
    let mut at = 0;
    while let Some(c) = sql[at..].chars().next() {
        let rest = &sql[at..];
        let after = &rest[c.len_utf8()..];
        let len = match c {
            '-' if after.starts_with('-') => end_of_line(rest),
            '#' if after.starts_with(' ') => end_of_line(rest),
            '/' if after.starts_with('*') => rest.find("*/").map_or(rest.len(), |len| len + 2),
            // `\n` and `\t` are white space, `\"` is a quote
            '\\' => 1 + usize::from(after.starts_with(['n', 't', 'r'])),
            '\'' => 1 + end_of_text(after, sql[..at].ends_with('\\')),
            // Values from `format!("... {table}")` and `"... %s" % table`
            '{' => match closers.find(after, "}") {
                Some(len) => {
                    tokens.push((Token::Symbol(RUNTIME_VALUE), at));
                    len + 2
                }
                None => 1,
            },
            '%' if after.starts_with(['s', 'd', 'v', 'I']) => {
                tokens.push((Token::Symbol(RUNTIME_VALUE), at));
                2
            }
            // `""orders""` in a C# verbatim string
            '"' if after.starts_with('"') && after[1..].starts_with(is_word) => {
                match closers.find(&after[1..], "\"\"") {
                    Some(len) => {
                        tokens.push((Token::Quoted(&after[1..=len]), at + 2));
                        len + 4
                    }
                    None => 1,
                }
            }
            '"' | '`' | '[' => {
                let closer = match c {
                    '"' => "\"",
                    '`' => "`",
                    _ => "]",
                };
                match closers.find(after, closer) {
                    Some(len) => {
                        tokens.push((Token::Quoted(after[..len].trim_end_matches('\\')), at + 1));
                        len + 2
                    }
                    None => 1,
                }
            }
            _ if c.is_alphanumeric() || c == '_' => {
                let len = rest.find(|c| !is_word(c)).unwrap_or(rest.len());
                tokens.push((Token::Word(&rest[..len]), at));
                len
            }
            _ => {
                if !c.is_whitespace() {
                    tokens.push((Token::Symbol(c), at));
                }
                c.len_utf8()
            }
        };
        at += len;
    }
    tokens
}

/// A comment in a one-line literal ends at the escape `\n`.
fn end_of_line(text: &str) -> usize {
    text.match_indices(['\n', '\\'])
        .find(|(i, found)| *found == "\n" || text[i + 1..].starts_with('n'))
        .map_or(text.len(), |(i, _)| i)
}

/// The length of a quoted value with its closing quote. In `'it\'s'` the second quote is part of the
/// value, unless the first was escaped as well: then the code itself uses single quotes.
fn end_of_text(text: &str, is_escaped: bool) -> usize {
    let is_open = |i: usize| {
        let backslashes = text[..i].len() - text[..i].trim_end_matches('\\').len();
        !is_escaped && backslashes % 2 == 1
    };
    text.match_indices('\'').find(|(i, _)| !is_open(*i)).map_or(text.len(), |(i, _)| i + 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `orders` for a read, `orders!` for a write
    fn uses(path: &str, source: &str) -> Vec<String> {
        find_table_uses(&SourceText::new(path, source))
            .into_iter()
            .map(|u| {
                assert!(source[u.offset..].to_lowercase().starts_with(&u.table), "offset of {}", u.table);
                format!("{}{}", u.table, if u.is_write { "!" } else { "" })
            })
            .collect()
    }

    fn sql(statement: &str) -> String {
        uses("a.py", &format!("q = \"\"\"{statement}\"\"\"")).join(" ")
    }

    #[test]
    fn tables_are_found_in_every_clause() {
        for (statement, tables) in [
            ("SELECT a FROM orders", "orders"),
            ("select a\nfrom orders o, users u where a in (1, 2)", "orders users"),
            ("SELECT * FROM a1 JOIN b1 ON x = y LEFT JOIN c1 USING (id, z)", "a1 b1 c1"),
            ("SELECT * FROM (SELECT 1 FROM inner_t) s, outer_t", "inner_t outer_t"),
            ("SELECT * FROM public.orders JOIN [dbo].[users] ON 1=1 JOIN `order-items` i", "orders users order-items"),
            ("INSERT INTO audit (id) SELECT id FROM orders", "audit! orders"),
            ("INSERT OR REPLACE INTO audit VALUES (1)", "audit!"),
            ("INSERT INTO audit VALUES (1) ON CONFLICT (id) DO UPDATE SET id = 2", "audit!"),
            ("UPDATE orders SET a = 1 FROM users", "orders! users"),
            ("UPDATE OR IGNORE orders SET a = 1", "orders!"),
            ("DELETE FROM orders WHERE id IN (SELECT id FROM old_orders)", "orders! old_orders"),
            ("MERGE INTO target USING src ON 1=1 WHEN MATCHED THEN UPDATE SET a = 1", "target! src"),
            ("SELECT * FROM a1 JOIN b1 ON a1.x = b1.y, c1 WHERE x IN (1, 2)", "a1 b1 c1"),
            ("SELECT * FROM (a1 JOIN (b1 JOIN c1 ON 1=1) ON 1=1), (d1)", "a1 b1 c1 d1"),
            ("DELETE o FROM orders o JOIN users u ON u.id = o.u", "orders! users"),
            ("DELETE FROM orders USING users WHERE 1=1", "orders! users"),
            ("DELETE QUICK FROM orders", "orders!"),
            ("UPDATE IGNORE orders SET a = 1", "orders!"),
            ("UPDATE TOP (10) orders SET a = 1", "orders!"),
            ("SELECT * FROM `shop.sales.orders` JOIN shop..users JOIN [Order Details] USING (id)", "orders users order details"),
            ("TRUNCATE TABLE audit", "audit!"),
            ("TRUNCATE TABLE ONLY public.orders, users RESTART IDENTITY CASCADE", "orders! users!"),
            ("TRUNCATE TABLE x1; INSERT INTO audit SELECT id FROM orders", "x1! audit! orders"),
            ("DO $$ BEGIN TRUNCATE TABLE orders; END $$", "orders!"),
            ("SELECT TRUNCATE(price, 2), a FROM orders", "orders"),
            ("BEGIN; TRUNCATE orders; COMMIT; DELETE FROM users", "orders! users!"),
            ("SET FOREIGN_KEY_CHECKS=0; DELETE FROM orders", "orders!"),
            ("DO $$ BEGIN UPDATE orders SET a = 1; END $$", "orders!"),
            ("COPY (SELECT * FROM orders) TO STDOUT", "orders"),
            ("# note\nSELECT * FROM orders", "orders"),
            ("Select * From Orders Where id = 1", "orders"),
            ("select o.id order_id, count(*) n from orders o", "orders"),
            ("INSERT INTO x1 SELECT a FROM y1 ON DUPLICATE KEY UPDATE a = 1, b = 2", "x1! y1"),
            ("SELECT * FROM prices FOR SYSTEM_TIME AS OF x, b1", "prices b1"),
            ("SELECT * FROM orders FOR UPDATE", "orders"),
            ("BEGIN; UPDATE orders SET a = 1; COMMIT", "orders!"),
            ("DROP TABLE x1; INSERT INTO files_v2 SELECT a FROM files", "files_v2! files"),
            ("-- all orders from here\n/* join it */ SELECT 1 FROM orders", "orders"),
        ] {
            assert_eq!(sql(statement), tables, "{statement}");
        }
    }

    #[test]
    fn other_uses_of_the_keywords_are_not_tables() {
        for (statement, tables) in [
            ("SELECT extract(epoch FROM created_at) FROM events_log", "events_log"),
            ("SELECT trim(both ' ' from name) FROM users WHERE a IS DISTINCT FROM b", "users"),
            ("WITH recent (id) AS (SELECT id FROM orders), x1 AS MATERIALIZED (SELECT 1) SELECT * FROM recent, x1", "orders"),
            ("SELECT * FROM generate_series(1, 5)", ""),
            ("SELECT ' FROM quoted ' FROM orders", "orders"),
            ("SELECT * FROM a1 WHERE n = 'it\\'s' AND x IN (SELECT id FROM b1)", "a1 b1"),
            ("WITH orders AS (SELECT * FROM orders) SELECT * FROM orders", "orders"),
            ("WITH x1 AS (SELECT 1) SELECT * FROM public.x1", "x1"),
            ("SELECT * FROM a1; WITH a1 AS (SELECT * FROM b1) SELECT * FROM a1", "a1 b1"),
            ("WITH RECURSIVE t1 AS (SELECT 1 UNION SELECT * FROM t1) SELECT * FROM t1", ""),
            ("SELECT * FROM orders FOR UPDATE OF orders, users", "orders"),
            ("SELECT * FROM orders CLUSTER BY aa, bb", "orders"),
        ] {
            assert_eq!(sql(statement), tables, "{statement}");
        }
        for prose in [
            "Please select a file\n from storage and update it",
            "Select a file from storage",
            "Update your settings and set the theme",
            "drop a file from storage here",
            "merge feature into main",
            "insert a row into orders",
            "with data from cache",
            "create invoice from order",
            "create a copy from template, then edit",
            "delete files from folder",
            "Delete from favorites",
            "explain how to join slack",
            "replace avatar from gallery",
            "select an option from dropdown",
            "update profile and set password",
            "failed: SELECT id FROM orders",
            "db.query('SELECT id FROM orders')",
        ] {
            assert_eq!(sql(prose), "", "{prose}");
        }
    }

    #[test]
    fn statements_are_read_across_literals_and_values() {
        for (path, source, tables) in [
            ("a.ts", "q(`SELECT ${cols} FROM orders WHERE id = ${id}`)", "orders"),
            ("a.ts", "q(`SELECT a FROM orders_${year} JOIN ${schema}.users`)", "users"),
            ("a.ts", "q('SELECT a FROM ' + table + ' JOIN users')", "users"),
            ("A.java", "class A { String q = \"SELECT id \" +\n    \"FROM orders\"; }", "orders"),
            ("a.py", "q = ('SELECT id '\n     'FROM orders')", "orders"),
            ("a.py", "f('SELECT id', 'FROM orders')", ""),
            ("a.go", "package a\nvar q = `\nSELECT id\nFROM orders`", "orders"),
            ("a.rs", "const Q: &str = r#\"SELECT id FROM \"orders\"\"#;", "orders"),
            ("a.rs", "fn f() { sqlx::query!(\"SELECT id FROM orders\"); }", "orders"),
            ("a.ts", r#"q("SELECT a\nFROM \"orders\"")"#, "orders"),
            ("a.py", "q = 'SELECT a FROM orders_' + year", ""),
            ("a.go", "package a\nvar q = \"SELECT a FROM orders_%s JOIN %s.users\"", "users"),
            ("a.rs", "fn f() { format!(\"SELECT a FROM {schema}.orders JOIN log_{year}\"); }", "orders"),
            ("a.kt", "val q = \"SELECT a FROM orders_$year JOIN $schema.users\"", "users"),
            ("a.php", "<?php $q = \"SELECT a FROM wp_$table JOIN {$this->schema}.users\";", "users"),
            ("a.rb", "q = %q(SELECT a FROM orders)", "orders"),
            ("a.cs", "class A { string Q = @\"SELECT a FROM \"\"orders\"\"\"; }", "orders"),
            ("A.java", "class A { String q = \"SELECT id \" + // the ids\n    \"FROM orders\"; }", "orders"),
            ("a.py", "q = ('SELECT id '  # the ids\n     'FROM orders')", "orders"),
            ("a.py", "q = 'SELECT * FROM a1 WHERE x = ' + f(a, b) + ' AND y IN (SELECT id FROM b1)'", "a1 b1"),
            ("a.ts", r"q('SELECT a FROM a1 WHERE n = \'x\' AND y IN (SELECT id FROM b1)')", "a1 b1"),
            ("a.cpp", "auto q = R\"sql(SELECT a FROM orders)sql\";", "orders"),
            ("a.cs", "class A { string Q = @\"SELECT a FROM [dbo].[orders]\"; }", "orders"),
            ("a.kt", "val q = \"\"\"\n  SELECT a FROM orders\n\"\"\"", "orders"),
            ("a.php", "<?php $q = <<<SQL\nSELECT a FROM orders\nSQL;\n", "orders"),
            ("a.rb", "q = <<~SQL\n  SELECT a FROM orders\nSQL\n", "orders"),
        ] {
            assert_eq!(uses(path, source).join(" "), tables, "{path}: {source}");
        }
    }

    #[test]
    fn hostile_input_takes_linear_time() {
        let start = std::time::Instant::now();
        for part in ["[", "\"", "`", "{", "(", "WITH a(a", "BEGIN UPDATE ", "-- a\n", "a AS (", "WITH a AS (", "a from b;Select ", "DELETE a FROM ", "\\'", "'\\"] {
            parse_statements(&format!("SELECT {}", part.repeat(200_000 / part.len())), 0);
            parse_statements(&part.repeat(200_000 / part.len()), 0);
        }
        assert!(start.elapsed().as_secs() < 5, "{:?}", start.elapsed());
    }
}

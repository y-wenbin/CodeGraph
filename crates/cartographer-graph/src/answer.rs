//! Lists symbols without repeating what they share, keeps answers small enough for an agent's context, and
//! records what that took out.

use cartographer_store::{Node, NodeKind};
use serde::{ser::Error, Deserialize, Serialize, Serializer};
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, HashMap};

/// The usual estimate. All token budgets are counted with it.
pub const CHARS_PER_TOKEN: usize = 4;
/// Hard limit for one answer: 6,000 tokens. Identifiers and paths can take a token per 2.5 characters,
/// and that is still below the 10,000 tokens at which harnesses start to warn or cut by themselves.
pub const MAX_ANSWER_CHARS: usize = 24_000;
pub const MAX_ANSWER_TOKENS: usize = MAX_ANSWER_CHARS / CHARS_PER_TOKEN;

/// A single entry may take this part of its list; bigger ones are cut inside instead of
/// pushing the other entries out.
const MAX_ENTRY_SHARE: usize = 8;
/// Shorter texts are never cut
const MIN_CUT_TEXT: usize = 200;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AnswerStatus {
    #[default]
    Complete,
    Partial,
    /// Nothing matches what was asked for
    NotFound,
}

impl AnswerStatus {
    pub fn from_reasons(partial_because: &[AnswerReason]) -> Self {
        if partial_because.is_empty() { Self::Complete } else { Self::Partial }
    }
}

/// A fact about how an answer came about: a stable `code` for programs, a `message` for people.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnswerReason {
    pub code: String,
    pub message: String,
}

impl AnswerReason {
    pub fn new(code: &str, message: impl Into<String>) -> Self {
        Self { code: code.into(), message: message.into() }
    }
}

/// A symbol in a list. Its JSON leaves out the file, which [`by_file`] writes once for all symbols in it.
///
/// Its id is `kind::file::scope::name`, or `kind::file::name` without a `scope`. That of a file or
/// `ui_surface` is `kind::file`, and that of a table, route, event or ticket `kind::name`. Where this does not give
/// the id, the JSON has it.
#[derive(Debug, Clone, Serialize)]
pub struct ListedSymbol {
    #[serde(skip)]
    pub node_id: String,
    #[serde(skip)]
    pub file: String,
    pub name: String,
    pub kind: String,
    /// What it is written in, such as the type of a method
    #[serde(skip_serializing_if = "String::is_empty")]
    pub scope: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    pub line: i64,
}

impl From<&Node> for ListedSymbol {
    fn from(n: &Node) -> Self {
        let kind = n.kind.as_str();
        let rest = n.id.strip_prefix(kind).and_then(|id| id.strip_prefix("::"));
        let scope = match n.kind {
            NodeKind::File | NodeKind::UiSurface => rest.filter(|rest| *rest == n.file_path).map(|_| ""),
            NodeKind::Table | NodeKind::Route | NodeKind::Event | NodeKind::Ticket => {
                rest.filter(|rest| *rest == n.name).map(|_| "")
            }
            _ => rest
                .and_then(|rest| rest.strip_prefix(&n.file_path)?.strip_prefix("::")?.strip_suffix(&n.name))
                .and_then(|scope| if scope.is_empty() { Some("") } else { scope.strip_suffix("::").filter(|scope| !scope.is_empty()) }),
        };
        Self {
            node_id: n.id.clone(),
            file: n.file_path.clone(),
            name: n.name.clone(),
            kind: kind.to_string(),
            scope: scope.unwrap_or_default().to_string(),
            id: scope.is_none().then(|| n.id.clone()),
            line: n.start_line,
        }
    }
}

impl AsRef<ListedSymbol> for ListedSymbol {
    fn as_ref(&self) -> &ListedSymbol {
        self
    }
}

const GROUP_SYMBOLS: &str = "symbols";
type Fields = Map<String, Value>;

/// Writes a list as `[{ "file": …, "symbols": […] }]`. What most symbols of a file have in common stands
/// once beside `file`, and holds for all that do not say something else. The files are in the order of their first entries, and the entries of a file in their own.
pub fn by_file<T, S>(entries: &[T], serializer: S) -> Result<S::Ok, S::Error>
where
    T: Serialize + AsRef<ListedSymbol>,
    S: Serializer,
{
    let mut groups: Vec<(&str, Vec<Fields>)> = Vec::new();
    let mut group_of: HashMap<&str, usize> = HashMap::new();
    for entry in entries {
        let file = entry.as_ref().file.as_str();
        let group = *group_of.entry(file).or_insert_with(|| {
            groups.push((file, Vec::new()));
            groups.len() - 1
        });
        let Value::Object(fields) = serde_json::to_value(entry).map_err(S::Error::custom)? else {
            return Err(S::Error::custom("a listed symbol has to be an object"));
        };
        groups[group].1.push(fields);
    }
    serializer.collect_seq(groups.into_iter().map(|(file, mut symbols)| {
        let mut group = take_shared(&mut symbols);
        group.insert("file".to_string(), file.into());
        group.insert(GROUP_SYMBOLS.to_string(), symbols.into_iter().map(Value::Object).collect());
        group
    }))
}

/// Takes the most common value of each field that all `symbols` have, and leaves it to those that differ.
/// Every symbol keeps its name and place. Empty values are never shared, because they can be dropped later and
/// would then read as the shared one; nor are long texts, which are cut symbol by symbol.
fn take_shared(symbols: &mut [Fields]) -> Fields {
    let can_share = |value: &&Value| !is_empty(value) && value.as_str().is_none_or(|text| text.len() <= MIN_CUT_TEXT);
    let Some(first) = symbols.first() else { return Fields::new() };
    let mut shared = Fields::new();
    for key in first.keys().filter(|key| !matches!(key.as_str(), "name" | "line" | "end_line" | "id")) {
        let Some(values) = symbols.iter().map(|symbol| symbol.get(key).filter(can_share)).collect::<Option<Vec<_>>>() else { continue };
        let mut uses: HashMap<&Value, usize> = HashMap::new();
        for value in &values {
            *uses.entry(value).or_default() += 1;
        }
        // The first of several equally common ones, to give the same answer every time
        let most_common = values.iter().rev().max_by_key(|value| uses[*value]).filter(|value| uses[*value] > 1);
        shared.extend(most_common.map(|value| (key.clone(), (*value).clone())));
    }
    for symbol in symbols {
        symbol.retain(|key, value| shared.get(key) != Some(value));
    }
    shared
}

/// A list that is an answer of its own, as [`by_file`] writes it.
#[derive(Debug, Serialize)]
#[serde(transparent)]
pub struct ByFile<'a, T: Serialize + AsRef<ListedSymbol>>(#[serde(serialize_with = "by_file")] pub &'a [T]);

/// How the links of one answer name their ends, by node id: with the name, or with the id if others there share it.
pub(crate) fn short_names<'a>(nodes: impl IntoIterator<Item = &'a Node>) -> HashMap<&'a str, &'a str> {
    let nodes: HashMap<&str, &str> = nodes.into_iter().map(|n| (n.id.as_str(), n.name.as_str())).collect();
    let mut uses: HashMap<&str, usize> = HashMap::new();
    for name in nodes.values() {
        *uses.entry(name).or_default() += 1;
    }
    nodes.into_iter().map(|(id, name)| (id, if uses[name] == 1 { name } else { id })).collect()
}

/// Shortens lists to what an answer shows, and counts what that leaves out.
#[derive(Debug, Default)]
pub struct Caps {
    /// Size of each list before
    pub totals: BTreeMap<String, usize>,
    pub omitted: BTreeMap<String, usize>,
}

impl Caps {
    /// Keeps the first `max` entries. Lists of the same name are counted together.
    pub fn cap<T>(&mut self, list: &str, entries: &mut Vec<T>, max: usize) {
        *self.totals.entry(list.to_string()).or_default() += entries.len();
        if entries.len() > max {
            *self.omitted.entry(list.to_string()).or_default() += entries.len() - max;
            entries.truncate(max);
        }
    }

    pub fn reason(&self) -> Option<AnswerReason> {
        let lists: Vec<String> = self.omitted.iter().map(|(list, n)| format!("{n} from {list}")).collect();
        (!lists.is_empty())
            .then(|| AnswerReason::new("entries_truncated", format!("The limit left out {}.", lists.join(", "))))
    }

    pub fn left_out(self, next_step: &str) -> Option<LeftOut> {
        (!self.omitted.is_empty()).then(|| LeftOut::new(self.omitted, next_step))
    }
}

/// What was removed from an answer to stay within its limit.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LeftOut {
    pub total: usize,
    /// Per list, the number of entries removed. Per text, the number of texts shortened.
    pub items: BTreeMap<String, usize>,
    pub next_step: String,
}

impl LeftOut {
    pub fn new(items: BTreeMap<String, usize>, next_step: &str) -> Self {
        Self { total: items.values().sum(), items, next_step: next_step.to_string() }
    }
}

/// Length of the JSON of `value`, in bytes: never less than its characters.
pub fn json_len<T: Serialize + ?Sized>(value: &T) -> usize {
    serde_json::to_string(value).map_or(0, |json| json.len())
}

fn is_empty(value: &Value) -> bool {
    value.is_null() || value.as_str() == Some("")
}

/// Removes empty texts, `null` and content hashes, which tell an agent nothing. Empty lists stay:
/// "no tests" is an answer.
pub fn drop_empty_fields(value: &mut Value) {
    match value {
        Value::Array(items) => items.iter_mut().for_each(drop_empty_fields),
        Value::Object(map) => {
            map.retain(|key, v| !is_empty(v) && key != "content_hash");
            map.values_mut().for_each(drop_empty_fields);
        }
        _ => {}
    }
}

/// `text`, or its start and a mark if its JSON is longer than `max` bytes.
pub fn clip(text: &str, max: usize) -> String {
    const MARK: &str = "…";
    if json_len(text) <= max {
        return text.to_string();
    }
    let mut room = max.saturating_sub(MARK.len() + 2);
    let fits = |c: &char| {
        let len = json_len(c.encode_utf8(&mut [0; 4]) as &str) - 2;
        let fits = len <= room;
        room = room.saturating_sub(len);
        fits
    };
    text.chars().take_while(fits).chain(MARK.chars()).collect()
}

/// `data` within `max` bytes of JSON, together with the record of what was removed.
///
/// Long lists lose their last entries, because all lists are sorted by importance. Lists by file lose their
/// farthest symbols, wherever those are, and are counted by symbol. Short lists stay whole while a longer one can
/// still give something up.
pub fn fit(data: Value, max: usize, next_step: &str) -> (Value, Option<LeftOut>) {
    const RECORD_KEY: usize = r#""left_out":,"#.len();
    if json_len(&data) <= max {
        return (data, None);
    }
    let mut room = max;
    for _ in 0..4 {
        let mut items = BTreeMap::new();
        let shorter = shrink(data.clone(), room, "data", &mut items);
        let left_out = LeftOut::new(items, next_step);
        let shorter_len = json_len(&shorter);
        let len = shorter_len + json_len(&left_out) + RECORD_KEY;
        if len <= max {
            return (shorter, Some(left_out));
        }
        // From what was used, because whole entries can leave a part of the room empty
        room = room.min(shorter_len).saturating_sub(len - max);
    }
    (Value::Null, Some(LeftOut::new(BTreeMap::from([("data".to_string(), 1)]), next_step)))
}

fn shrink(value: Value, max: usize, path: &str, cut: &mut BTreeMap<String, usize>) -> Value {
    if json_len(&value) <= max {
        return value;
    }
    match value {
        Value::Array(items) if items.iter().all(is_file_group) => shrink_file_groups(items, max, path, cut),
        Value::Array(items) => {
            let kept = first_that_fit(items, max.saturating_sub(2), path, cut, |_| 0);
            Value::Array(kept)
        }
        Value::Object(mut map) => {
            let keys: usize = map.keys().map(|k| json_len(k) + 1).sum();
            let fixed: usize = map.values().filter(|v| !can_shrink(v)).map(entry_len).sum();
            let room = max.saturating_sub(2 + keys + fixed);
            let share = fair_share(map.values().filter(|v| can_shrink(v)).map(entry_len), room);
            for (key, v) in map.iter_mut().filter(|(_, v)| can_shrink(v)) {
                *v = shrink(v.take(), share.saturating_sub(1), &format!("{path}.{key}"), cut);
            }
            Value::Object(map)
        }
        Value::String(text) if text.len() > MIN_CUT_TEXT => {
            *cut.entry(path.to_string()).or_default() += 1;
            Value::String(clip(&text, max.max(MIN_CUT_TEXT)))
        }
        other => other,
    }
}

/// The first of `items` that fit into `room`, big ones cut inside. `extra` is what the item at an index needs besides itself.
fn first_that_fit(
    items: Vec<Value>,
    mut room: usize,
    path: &str,
    cut: &mut BTreeMap<String, usize>,
    mut extra: impl FnMut(usize) -> usize,
) -> Vec<Value> {
    let share = fair_share(items.iter().map(entry_len), room).max(room / MAX_ENTRY_SHARE);
    let entry_path = format!("{path}[]");
    let total = items.len();
    let mut kept = Vec::new();
    for item in items {
        let mut cut_inside = BTreeMap::new();
        let item = shrink(item, share.saturating_sub(1), &entry_path, &mut cut_inside);
        let len = entry_len(&item) + extra(kept.len());
        if len > room {
            break;
        }
        room -= len;
        kept.push(item);
        for (path, count) in cut_inside {
            *cut.entry(path).or_default() += count;
        }
    }
    if kept.len() < total {
        *cut.entry(path.to_string()).or_default() += total - kept.len();
    }
    kept
}

fn is_file_group(value: &Value) -> bool {
    value.get(GROUP_SYMBOLS).is_some_and(Value::is_array)
}

/// Keeps the nearest symbols, and of those equally far the first ones of each file.
fn shrink_file_groups(mut groups: Vec<Value>, max: usize, path: &str, cut: &mut BTreeMap<String, usize>) -> Value {
    let mut entries: Vec<((u64, usize, usize), Value)> = Vec::new();
    for (g, group) in groups.iter_mut().enumerate() {
        let symbols = group[GROUP_SYMBOLS].as_array_mut().map(std::mem::take).unwrap_or_default();
        let shared_depth = group["depth"].as_u64().unwrap_or(0);
        let depth = |symbol: &Value| symbol["depth"].as_u64().unwrap_or(shared_depth);
        entries.extend(symbols.into_iter().enumerate().map(|(i, symbol)| ((depth(&symbol), i, g), symbol)));
    }
    entries.sort_by_key(|(order, _)| *order);
    let (order, symbols): (Vec<_>, Vec<Value>) = entries.into_iter().unzip();

    let mut is_open = vec![false; groups.len()];
    let kept = first_that_fit(symbols, max.saturating_sub(2), path, cut, |i| {
        let (.., g) = order[i];
        if std::mem::replace(&mut is_open[g], true) { 0 } else { entry_len(&groups[g]) }
    });
    let mut kept: Vec<_> = order.into_iter().zip(kept).collect();
    kept.sort_by_key(|((_, i, g), _)| (*g, *i));
    for ((.., g), symbol) in kept {
        groups[g][GROUP_SYMBOLS].as_array_mut().expect("emptied above").push(symbol);
    }
    groups.retain(|group| group[GROUP_SYMBOLS] != json!([]));
    Value::Array(groups)
}

fn can_shrink(value: &Value) -> bool {
    match value {
        Value::Array(items) => !items.is_empty(),
        Value::Object(map) => !map.is_empty(),
        Value::String(text) => text.len() > MIN_CUT_TEXT,
        _ => false,
    }
}

/// With the comma that follows it.
fn entry_len(value: &Value) -> usize {
    json_len(value) + 1
}

/// The most that each entry may take so that all fit: short entries leave their rest to the others.
fn fair_share(lens: impl Iterator<Item = usize>, room: usize) -> usize {
    let mut lens: Vec<usize> = lens.collect();
    lens.sort_unstable();
    let mut left = room;
    for (i, len) in lens.iter().enumerate() {
        let share = left / (lens.len() - i);
        if *len > share {
            return share;
        }
        left -= len;
    }
    room
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn list(len: usize) -> Value {
        (0..len).map(|i| json!({ "name": format!("symbol{i}"), "line": i })).collect()
    }

    fn fitted(data: Value, max: usize) -> (Value, LeftOut) {
        let (data, left_out) = fit(data, max, "Ask for less.");
        let left_out = left_out.expect("something was cut");
        assert!(json_len(&data) + json_len(&left_out) <= max);
        assert_eq!(left_out.total, left_out.items.values().sum::<usize>());
        (data, left_out)
    }

    #[test]
    fn answers_within_the_limit_are_unchanged() {
        let data = json!({ "a": list(3), "b": [] });
        let len = json_len(&data);
        assert_eq!(fit(data.clone(), len, ""), (data, None));
    }

    #[test]
    fn the_longest_list_loses_its_tail_and_short_ones_stay_whole() {
        let (data, left_out) = fitted(json!({ "long": list(500), "short": list(5) }), 2_000);
        assert_eq!(data["short"], list(5));
        let kept = data["long"].as_array().unwrap();
        assert!(kept.len() > 10, "{}", kept.len());
        assert_eq!(kept[..], list(500).as_array().unwrap()[..kept.len()]);
        assert_eq!(left_out.items, BTreeMap::from([("data.long".to_string(), 500 - kept.len())]));
    }

    #[test]
    fn long_entries_are_cut_at_every_limit() {
        let tests: Value = (0..60).map(|i| json!({ "name": "t".repeat(300 + i), "path": ["a", "b"] })).collect();
        for max in (2_000..4_000).step_by(37) {
            let (data, _) = fitted(json!({ "tests": tests, "symbols": tests }), max);
            assert!(!data["tests"].as_array().unwrap().is_empty(), "{max}");
        }
    }

    #[test]
    fn big_entries_are_cut_inside_instead_of_dropping_the_others() {
        let tables: Value = (0..4).map(|i| json!({ "id": i, "readers": list(200) })).collect();
        let (data, left_out) = fitted(json!({ "tables": tables }), 4_000);
        assert_eq!(data["tables"].as_array().unwrap().len(), 4);
        assert_eq!(left_out.items.keys().collect::<Vec<_>>(), ["data.tables[].readers"]);
    }

    #[test]
    fn long_texts_are_cut_at_a_character() {
        let (data, left_out) = fitted(json!({ "body": "\"é\n".repeat(5_000), "id": "a" }), 3_000);
        assert_eq!(data["id"], "a");
        assert!(data["body"].as_str().unwrap().ends_with('…'));
        assert_eq!(left_out.items["data.body"], 1);
        assert_eq!(clip("short", 100), "short");
    }

    #[test]
    fn what_cannot_be_cut_is_reported_as_missing() {
        let many: serde_json::Map<String, Value> = (0..500).map(|i| (format!("key{i}"), json!(i))).collect();
        let (data, left_out) = fitted(Value::Object(many), 1_000);
        assert!(data.is_null());
        assert_eq!(left_out.items["data"], 1);
    }

    /// `file`, `kind`, `name`, `line` and `depth`
    type Entry = (&'static str, &'static str, &'static str, i64, usize);

    #[derive(Serialize)]
    struct Reached {
        #[serde(flatten)]
        symbol: ListedSymbol,
        depth: usize,
        note: &'static str,
    }

    impl AsRef<ListedSymbol> for Reached {
        fn as_ref(&self) -> &ListedSymbol {
            &self.symbol
        }
    }

    fn reached(entries: &[Entry], note: impl Fn(&str) -> &'static str) -> Value {
        let entries: Vec<Reached> = entries
            .iter()
            .map(|(file, kind, name, line, depth)| {
                let node = Node::new(format!("{kind}::{file}::{name}"), NodeKind::parse(kind), *name, "", *file, *line, *line);
                Reached { symbol: (&node).into(), depth: *depth, note: note(name) }
            })
            .collect();
        serde_json::to_value(ByFile(&entries)).unwrap()
    }

    #[test]
    fn a_file_and_what_its_symbols_share_are_written_once() {
        let list = reached(
            &[("a.rs", "test", "one", 1, 2), ("b.rs", "function", "two", 5, 2), ("a.rs", "test", "three", 9, 3), ("a.rs", "function", "four", 7, 3)],
            |_| "same",
        );
        assert_eq!(
            list,
            json!([
                { "file": "a.rs", "kind": "test", "depth": 3, "note": "same", "symbols": [
                    { "name": "one", "line": 1, "depth": 2 }, { "name": "three", "line": 9 }, { "name": "four", "line": 7, "kind": "function" },
                ] },
                { "file": "b.rs", "symbols": [{ "name": "two", "kind": "function", "line": 5, "depth": 2, "note": "same" }] },
            ])
        );
    }

    /// Both can be dropped later, and an entry without them would read as if it had what the others share
    #[test]
    fn an_empty_field_is_never_taken_from_the_others() {
        let mut list = reached(
            &[("a.rs", "test", "one", 1, 1), ("a.rs", "test", "two", 2, 1), ("a.rs", "test", "three", 3, 1)],
            |name| if name == "three" { "" } else { "same" },
        );
        drop_empty_fields(&mut list);
        assert_eq!(list[0].get("note"), None);
        assert_eq!(list[0]["symbols"], json!([{ "name": "one", "line": 1, "note": "same" }, { "name": "two", "line": 2, "note": "same" }, { "name": "three", "line": 3 }]));
    }

    #[test]
    fn a_list_by_file_loses_its_farthest_symbols_and_counts_them() {
        let far: Vec<Entry> = (0..100).map(|i| ("near.rs", "test", "far_away", i, if i == 0 { 1 } else { 9 })).collect();
        let near: Vec<Entry> = (0..20).map(|i| ("later.rs", "test", "close_by", i, 2)).collect();
        let list = reached(&[far, near].concat(), |_| "");
        let (data, left_out) = fitted(json!({ "tests": list }), 1_500);
        let groups = data["tests"].as_array().unwrap();
        let count = |group: &Value| group["symbols"].as_array().unwrap().len();
        assert_eq!(groups.iter().map(|g| g["file"].as_str().unwrap()).collect::<Vec<_>>(), ["near.rs", "later.rs"]);
        assert_eq!((count(&groups[1]), &groups[0]["symbols"][0]["depth"]), (20, &json!(1)), "{data}");
        assert_eq!(left_out.items, BTreeMap::from([("data.tests".to_string(), 120 - 20 - count(&groups[0]))]));
        assert!(count(&groups[0]) > 5, "the rest is used for the others: {data}");
    }

    #[test]
    fn a_name_stands_for_a_node_only_if_it_is_the_only_one() {
        let node = |id: &str, name: &str| Node::new(id, NodeKind::Method, name, "", "a.rs", 1, 1);
        let nodes = [node("a", "new"), node("b", "new"), node("c", "run"), node("c", "run")];
        assert_eq!(short_names(&nodes), HashMap::from([("a", "a"), ("b", "b"), ("c", "run")]));
    }

    #[test]
    fn only_empty_fields_are_dropped() {
        let mut value = json!([{ "a": "", "b": null, "c": [], "d": 0, "e": { "content_hash": "f" } }]);
        drop_empty_fields(&mut value);
        assert_eq!(value, json!([{ "c": [], "d": 0, "e": {} }]));
    }
}

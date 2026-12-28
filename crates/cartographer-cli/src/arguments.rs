//! Reads arguments that come as JSON or in a URL, for all tools and routes alike.
//!
//! A value with a plain meaning is taken: `"3"` and `3.0` are 3. Nothing else is replaced in silence: it is
//! refused, or, where it only sets the size or the order of an answer, the answer has a reason about it.

use anyhow::{anyhow, bail, Result};
use cartographer_graph::{clip, AnswerReason};
use serde_json::{json, Map, Value};
use std::collections::HashMap;
use std::ops::RangeInclusive;

const MAX_SHOWN_CHARS: usize = 200;

/// Names that arguments had before: tool, old name, new name.
const OLD_NAMES: [(&str, &str, &str); 3] =
    [("sequence_trace", "entry_point", "query"), ("upsert_concept", "rationale", "why"), ("link_nodes", "rationale", "why")];

/// The arguments of one tool call, each of the type in the tool's schema and with its default.
#[derive(Debug)]
pub(crate) struct Arguments {
    values: Map<String, Value>,
    /// What the answer has to say about them
    pub reasons: Vec<AnswerReason>,
}

impl Arguments {
    /// `schema` is the `inputSchema` of `tool`.
    pub fn read(tool: &str, schema: &Value, sent: &Value) -> Result<Self> {
        let mut reasons = Vec::new();
        let mut sent = sent.as_object().cloned().unwrap_or_else(|| {
            if !sent.is_null() {
                reasons.push(AnswerReason::new("arguments_ignored", "`arguments` must be an object, so they were ignored."));
            }
            Map::new()
        });
        sent.retain(|_, value| !value.is_null());
        for (_, old, new) in OLD_NAMES.iter().filter(|(of, ..)| *of == tool) {
            if let Some(value) = sent.remove(*old) {
                sent.entry(*new).or_insert(value);
            }
        }

        let mut values = Map::new();
        for (name, property) in schema["properties"].as_object().into_iter().flatten() {
            let default = property.get("default");
            let is_required = schema["required"].as_array().is_some_and(|names| names.contains(&json!(name)));
            let value = match sent.remove(name) {
                None if is_required && property["type"] == "string" => {
                    reasons.push(AnswerReason::new("argument_missing", format!("`{tool}` needs the argument `{name}`.")));
                    continue;
                }
                None if is_required => bail!("`{tool}` needs the argument `{name}`: {}", allowed(property)),
                None => default.cloned(),
                Some(value) => match understood(&value, property) {
                    Some(value) => Some(value),
                    None => {
                        let problem = format!("`{name}` must be {}, not {}", allowed(property), shown(&value));
                        let Some(instead) = default.filter(|_| only_shapes_the_answer(name, property)) else { bail!(problem) };
                        let instead = nearest(&value, property).unwrap_or_else(|| instead.clone());
                        reasons.push(AnswerReason::new("argument_replaced", format!("{problem}. {} was used.", shown(&instead))));
                        Some(instead)
                    }
                },
            };
            values.extend(value.map(|value| (name.clone(), value)));
        }
        if !sent.is_empty() {
            let list = |names: Vec<&String>| clip(&names.into_iter().map(String::as_str).collect::<Vec<_>>().join("`, `"), MAX_SHOWN_CHARS);
            let known = schema["properties"].as_object().map(|known| list(known.keys().collect())).unwrap_or_default();
            let message = format!("`{tool}` has no argument `{}`, so it was ignored. Valid are `{known}`.", list(sent.keys().collect()));
            reasons.push(AnswerReason::new("unknown_argument", message));
        }
        Ok(Self { values, reasons })
    }

    pub fn optional_text(&self, name: &str) -> Option<&str> {
        self.values.get(name).and_then(Value::as_str)
    }

    pub fn text(&self, name: &str) -> &str {
        self.optional_text(name).unwrap_or_default()
    }

    pub fn texts(&self, name: &str) -> Vec<String> {
        let texts = self.values.get(name).and_then(Value::as_array).into_iter().flatten();
        texts.filter_map(|text| text.as_str().map(str::to_string)).collect()
    }

    pub fn number(&self, name: &str) -> i64 {
        self.values.get(name).and_then(Value::as_i64).unwrap_or_default()
    }

    /// A number that can't be negative
    pub fn size(&self, name: &str) -> usize {
        usize::try_from(self.number(name)).unwrap_or_default()
    }
}

/// Whether there is an answer even without a usable value. A wrong `level` would give another map instead.
fn only_shapes_the_answer(name: &str, property: &Value) -> bool {
    property["type"] == "integer" || name == "intent"
}

/// `value` as the type of `property`, if it can mean only one of the allowed values.
fn understood(value: &Value, property: &Value) -> Option<Value> {
    match property["type"].as_str()? {
        "integer" => whole_number(value).filter(|number| range(property).contains(number)).map(Value::from),
        "array" => match value {
            Value::Array(items) => items.iter().map(text_of).collect::<Option<Vec<_>>>().map(Value::from),
            _ => text_of(value).map(|text| json!([text])),
        },
        _ => {
            let text = text_of(value)?;
            match property["enum"].as_array() {
                None => Some(text.into()),
                Some(choices) => {
                    let is_meant = |choice: &&Value| choice.as_str().is_some_and(|c| c.eq_ignore_ascii_case(text.trim()));
                    choices.iter().find(is_meant).cloned()
                }
            }
        }
    }
}

fn text_of(value: &Value) -> Option<String> {
    match value {
        Value::String(text) => Some(text.clone()),
        Value::Number(_) | Value::Bool(_) => Some(value.to_string()),
        _ => None,
    }
}

/// Numbers beyond the range of `i64` become its ends.
fn whole_number(value: &Value) -> Option<i64> {
    let (exact, float) = match value {
        Value::Number(number) => (number.as_i64(), number.as_f64()),
        Value::String(text) => (text.trim().parse().ok(), text.trim().parse().ok()),
        _ => (None, None),
    };
    exact.or_else(|| float.filter(|f: &f64| f.is_finite() && f.fract() == 0.0).map(|f| f as i64))
}

fn range(property: &Value) -> RangeInclusive<i64> {
    property["minimum"].as_i64().unwrap_or(i64::MIN)..=property["maximum"].as_i64().unwrap_or(i64::MAX)
}

/// The end of the allowed range that a number is beyond.
fn nearest(value: &Value, property: &Value) -> Option<Value> {
    let range = range(property);
    (property["type"] == "integer").then(|| whole_number(value))?.map(|n| n.clamp(*range.start(), *range.end()).into())
}

fn allowed(property: &Value) -> String {
    match (property["type"].as_str(), property["enum"].as_array()) {
        (Some("integer"), _) => allowed_number(&range(property)),
        (Some("array"), _) => "a list of texts".to_string(),
        (_, Some(choices)) => {
            let choices: Vec<&str> = choices.iter().filter_map(Value::as_str).collect();
            format!("one of `{}`", choices.join("`, `"))
        }
        _ => "a text".to_string(),
    }
}

fn allowed_number(range: &RangeInclusive<i64>) -> String {
    match *range.end() {
        i64::MAX => format!("a whole number of at least {}", range.start()),
        end => format!("a whole number from {} to {end}", range.start()),
    }
}

fn shown(value: &Value) -> String {
    let text = value.as_str().map_or_else(|| value.to_string(), str::to_string);
    format!("`{}`", clip(&text, MAX_SHOWN_CHARS))
}

/// A parameter of a URL. Without a value it's as if it was not there.
pub(crate) fn text_param<'a>(params: &'a HashMap<String, String>, name: &str) -> Option<&'a str> {
    params.get(name).map(|text| text.trim()).filter(|text| !text.is_empty())
}

pub(crate) fn required_param<'a>(params: &'a HashMap<String, String>, name: &str) -> Result<&'a String> {
    params.get(name).ok_or_else(|| anyhow!("missing query parameter `{name}`"))
}

pub(crate) fn number_param(params: &HashMap<String, String>, name: &str, range: RangeInclusive<i64>) -> Result<Option<i64>> {
    let Some(text) = text_param(params, name) else { return Ok(None) };
    match whole_number(&json!(text)).filter(|number| range.contains(number)) {
        Some(number) => Ok(Some(number)),
        None => bail!("`{name}` must be {}, not {}", allowed_number(&range), shown(&json!(text))),
    }
}

/// A text in the JSON body of a request, or `None` when it is not there.
pub(crate) fn text_field<'a>(body: &'a Value, name: &str) -> Result<Option<&'a str>> {
    match &body[name] {
        Value::Null => Ok(None),
        Value::String(text) => Ok(Some(text)),
        other => bail!("`{name}` must be a text, not {}", shown(other)),
    }
}

pub(crate) fn required_field<'a>(body: &'a Value, name: &str) -> Result<&'a str> {
    text_field(body, name)?.ok_or_else(|| anyhow!("missing `{name}`"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(sent: Value) -> Result<Arguments> {
        let schema = json!({
            "properties": {
                "query": { "type": "string" },
                "names": { "type": "array" },
                "level": { "type": "string", "enum": ["domains", "modules"], "default": "domains" },
                "intent": { "type": "string", "enum": ["edit", "debug"], "default": "edit" },
                "limit": { "type": "integer", "default": 10, "minimum": 0, "maximum": 500 },
                "line": { "type": "integer", "minimum": 1 }
            },
            "required": ["query"]
        });
        Arguments::read("find", &schema, &sent)
    }

    #[test]
    fn plain_meanings_are_taken() {
        for three in [json!(3), json!(3.0), json!("3"), json!(" 3.0 ")] {
            let args = read(json!({ "query": "a", "limit": three, "line": three })).unwrap();
            assert_eq!((args.size("limit"), args.number("line"), args.reasons.len()), (3, 3, 0), "{three}");
        }
        let args = read(json!({ "query": 5, "names": "a", "level": "Modules", "limit": null })).unwrap();
        assert_eq!((args.text("query"), args.texts("names"), args.text("level")), ("5", vec!["a".to_string()], "modules"));
        assert_eq!((args.size("limit"), args.text("intent"), args.reasons.len()), (10, "edit", 0));
    }

    #[test]
    fn what_only_shapes_the_answer_is_replaced_with_a_reason() {
        for (sent, used) in [(json!(-1), 0), (json!(1e30), 500), (json!(0.5), 10), (json!("x"), 10), (json!([]), 10)] {
            let args = read(json!({ "query": "a", "limit": sent })).unwrap();
            let reason = &args.reasons[0];
            assert_eq!((args.size("limit"), reason.code.as_str()), (used, "argument_replaced"), "{sent}");
            assert!(reason.message.contains("from 0 to 500") && reason.message.contains(&format!("`{used}` was used")), "{reason:?}");
        }
        assert_eq!(read(json!({ "query": "a", "intent": "dance" })).unwrap().text("intent"), "edit");
    }

    #[test]
    fn everything_else_is_refused_with_what_is_allowed() {
        for (name, value, allowed) in [
            ("level", json!("modulez"), "`domains`, `modules`"),
            ("query", json!({ "a": 1 }), "a text"),
            ("names", json!(["a", null]), "a list of texts"),
            ("line", json!(0), "at least 1"),
            ("line", json!("x"), "at least 1"),
        ] {
            let error = read(json!({ name: value })).unwrap_err().to_string();
            assert!(error.contains(name) && error.contains(allowed), "{error}");
        }
    }

    #[test]
    fn missing_and_unknown_arguments_are_named() {
        let args = read(json!({ "querry": "a" })).unwrap();
        let codes: Vec<&str> = args.reasons.iter().map(|r| r.code.as_str()).collect();
        assert_eq!(codes, ["argument_missing", "unknown_argument"]);
        assert!(args.reasons[1].message.contains("`querry`") && args.reasons[1].message.contains("`query`"));
        assert_eq!(read(json!([1])).unwrap().reasons[0].code, "arguments_ignored");
    }
}

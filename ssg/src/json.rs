//! A small JSON writer, so that structured data and data files are built as values and never by pasting text.

use crate::escape;

/// A JSON value. An object keeps its members in the order given, so that output is the same on every run.
#[derive(Debug, Clone, PartialEq)]
pub enum Json {
    Bool(bool),
    Number(i64),
    /// A number with a fraction, kept as its exact digits, such as `13.5`. No float is ever involved.
    Decimal(String),
    Text(String),
    List(Vec<Json>),
    Object(Vec<(String, Json)>),
}

/// A text value.
pub fn text(value: &str) -> Json {
    Json::Text(String::from(value))
}

/// An object from pairs of a key and a value.
pub fn object(members: Vec<(&str, Json)>) -> Json {
    let mut out: Vec<(String, Json)> = Vec::new();
    for (key, value) in members {
        out.push((String::from(key), value));
    }
    Json::Object(out)
}

fn write(value: &Json, indent: Option<usize>, out: &mut String) {
    match value {
        Json::Bool(true) => out.push_str("true"),
        Json::Bool(false) => out.push_str("false"),
        Json::Number(number) => out.push_str(&format!("{number}")),
        Json::Decimal(digits) => out.push_str(digits),
        Json::Text(text) => {
            out.push('"');
            out.push_str(&escape::json(text));
            out.push('"');
        }
        Json::List(items) => {
            if items.is_empty() {
                out.push_str("[]");
                return;
            }
            out.push('[');
            let mut i = 0;
            while i < items.len() {
                if i > 0 {
                    out.push(',');
                }
                new_line(indent.map(|depth| depth + 1), out);
                write(&items[i], indent.map(|depth| depth + 1), out);
                i += 1;
            }
            new_line(indent, out);
            out.push(']');
        }
        Json::Object(members) => {
            if members.is_empty() {
                out.push_str("{}");
                return;
            }
            out.push('{');
            let mut i = 0;
            while i < members.len() {
                if i > 0 {
                    out.push(',');
                }
                new_line(indent.map(|depth| depth + 1), out);
                out.push('"');
                out.push_str(&escape::json(&members[i].0));
                out.push_str("\":");
                if indent.is_some() {
                    out.push(' ');
                }
                write(&members[i].1, indent.map(|depth| depth + 1), out);
                i += 1;
            }
            new_line(indent, out);
            out.push('}');
        }
    }
}

fn new_line(indent: Option<usize>, out: &mut String) {
    if let Some(depth) = indent {
        out.push('\n');
        let mut i = 0;
        while i < depth {
            out.push_str("  ");
            i += 1;
        }
    }
}

/// The value on one line, with no spaces. It is safe inside a `<script>` element, as `escape::json` writes
/// `<`, `>` and `&` as escapes.
pub fn compact(value: &Json) -> String {
    let mut out = String::new();
    write(value, None, &mut out);
    out
}

/// The value over several lines, indented by two spaces, with a final line break.
pub fn pretty(value: &Json) -> String {
    let mut out = String::new();
    write(value, Some(0), &mut out);
    out.push('\n');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_every_kind() {
        let value = object(vec![
            ("name", text("A \"quoted\" </script> name")),
            ("count", Json::Number(-3)),
            ("size", Json::Decimal(String::from("13.5"))),
            ("ok", Json::Bool(true)),
            ("list", Json::List(vec![Json::Number(1), text("two"), Json::List(Vec::new())])),
            ("empty", Json::Object(Vec::new())),
        ]);
        assert_eq!(
            compact(&value),
            "{\"name\":\"A \\\"quoted\\\" \\u003c/script\\u003e name\",\"count\":-3,\"size\":13.5,\"ok\":true,\"list\":[1,\"two\",[]],\"empty\":{}}"
        );
        assert_eq!(
            pretty(&value),
            "{\n  \"name\": \"A \\\"quoted\\\" \\u003c/script\\u003e name\",\n  \"count\": -3,\n  \"size\": 13.5,\n  \"ok\": true,\n  \"list\": [\n    1,\n    \"two\",\n    []\n  ],\n  \"empty\": {}\n}\n"
        );
    }
}

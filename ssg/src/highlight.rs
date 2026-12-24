// Syntax highlighting for code blocks, done while the site is built, so that pages need no script.
// Each token becomes a `<span>` with a one-letter class: c comment, s string, k keyword, n number,
// t type, a attribute, m macro, p prompt. Everything is escaped, whatever the language.

use crate::escape;

const RATTLE_KEYWORDS: [&str; 62] = [
    "as", "asm", "async", "await", "break", "const", "continue", "crate", "dyn", "else", "ensures", "enum", "extern",
    "false", "final", "fn", "for", "gen", "ghost", "if", "impl", "in", "let", "level", "loop", "match", "mod", "move",
    "mut", "pin", "pub", "ref", "requires", "return", "self", "Self", "static", "struct", "super", "trait", "true",
    "type", "unsafe", "use", "where", "while", "always", "io", "prove", "total", "partial", "unconfined", "never_panics",
    "macro_rules", "union", "yield", "try", "box", "do", "virtual", "become", "override",
];

const ANTT_KEYWORDS: [&str; 28] = [
    "abbrev", "as", "axiom", "data", "elim", "from", "in", "instance", "let", "mod", "pub", "record", "ruleset",
    "unfold", "unfoldable", "unfolding", "use", "where", "only", "steps", "Type", "refl", "grind", "grind_qf", "omega",
    "simp", "rw", "search",
];

const STARLARK_KEYWORDS: [&str; 14] = [
    "load", "def", "return", "if", "else", "elif", "for", "in", "True", "False", "None", "and", "or", "not",
];

fn span(out: &mut String, class: &str, text: &str) {
    if text.is_empty() {
        return;
    }
    out.push_str("<span class=\"");
    out.push_str(class);
    out.push_str("\">");
    out.push_str(&escape::html(text));
    out.push_str("</span>");
}

fn plain(out: &mut String, text: &str) {
    out.push_str(&escape::html(text));
}

fn slice(chars: &[char], from: usize, to: usize) -> String {
    let mut text = String::new();
    let mut index = from;
    while index < to && index < chars.len() {
        text.push(chars[index]);
        index += 1;
    }
    text
}

fn is_word_start(c: char) -> bool {
    c.is_alphabetic() || c == '_'
}

fn is_word_part(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn line_end(chars: &[char], from: usize) -> usize {
    let mut index = from;
    while index < chars.len() && chars[index] != '\n' {
        index += 1;
    }
    index
}

/// The index after a quoted string that opens at `start`, with backslash escapes.
fn string_end(chars: &[char], start: usize, quote: char) -> usize {
    let mut index = start + 1;
    while index < chars.len() {
        if chars[index] == '\\' {
            index += 2;
            continue;
        }
        if chars[index] == quote {
            return index + 1;
        }
        index += 1;
    }
    chars.len()
}

fn number_end(chars: &[char], start: usize) -> usize {
    let mut index = start;
    while index < chars.len() {
        let c = chars[index];
        let after_digit_dot = c == '.' && index + 1 < chars.len() && chars[index + 1].is_ascii_digit();
        if c.is_ascii_alphanumeric() || c == '_' || after_digit_dot {
            index += 1;
        } else {
            break;
        }
    }
    index
}

fn contains(words: &[&str], word: &str) -> bool {
    for candidate in words {
        if *candidate == word {
            return true;
        }
    }
    false
}

fn rattle(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len() * 2);
    let mut index = 0;
    while index < chars.len() {
        let c = chars[index];
        let next = if index + 1 < chars.len() { chars[index + 1] } else { '\0' };

        if c == '/' && next == '/' {
            let end = line_end(&chars, index);
            span(&mut out, "c", &slice(&chars, index, end));
            index = end;
        } else if c == '/' && next == '*' {
            let mut end = index + 2;
            while end < chars.len() && !(chars[end] == '*' && end + 1 < chars.len() && chars[end + 1] == '/') {
                end += 1;
            }
            end = if end < chars.len() { end + 2 } else { chars.len() };
            span(&mut out, "c", &slice(&chars, index, end));
            index = end;
        } else if c == '"' {
            let end = string_end(&chars, index, '"');
            span(&mut out, "s", &slice(&chars, index, end));
            index = end;
        } else if c == '\'' {
            // A character literal closes within a few characters. Anything else is a lifetime.
            let mut end = 0;
            if next == '\\' {
                let close = string_end(&chars, index, '\'');
                if close <= index + 12 {
                    end = close;
                }
            } else if index + 2 < chars.len() && chars[index + 2] == '\'' {
                end = index + 3;
            }
            if end > 0 {
                span(&mut out, "s", &slice(&chars, index, end));
                index = end;
            } else {
                let mut word_end = index + 1;
                while word_end < chars.len() && is_word_part(chars[word_end]) {
                    word_end += 1;
                }
                span(&mut out, "t", &slice(&chars, index, word_end));
                index = word_end;
            }
        } else if c == '#' && (next == '[' || (next == '!' && index + 2 < chars.len() && chars[index + 2] == '[')) {
            let mut end = index;
            let mut depth = 0;
            while end < chars.len() {
                if chars[end] == '[' {
                    depth += 1;
                } else if chars[end] == ']' {
                    depth -= 1;
                    if depth == 0 {
                        end += 1;
                        break;
                    }
                } else if chars[end] == '\n' {
                    break;
                }
                end += 1;
            }
            span(&mut out, "a", &slice(&chars, index, end));
            index = end;
        } else if c.is_ascii_digit() {
            let end = number_end(&chars, index);
            span(&mut out, "n", &slice(&chars, index, end));
            index = end;
        } else if is_word_start(c) {
            let mut end = index + 1;
            while end < chars.len() && is_word_part(chars[end]) {
                end += 1;
            }
            let word = slice(&chars, index, end);
            let is_macro = end < chars.len() && chars[end] == '!' && !(end + 1 < chars.len() && chars[end + 1] == '=');
            if is_macro {
                span(&mut out, "m", &slice(&chars, index, end + 1));
                index = end + 1;
                continue;
            }
            if contains(&RATTLE_KEYWORDS, &word) {
                span(&mut out, "k", &word);
            } else if c.is_uppercase() || is_primitive(&word) {
                span(&mut out, "t", &word);
            } else {
                plain(&mut out, &word);
            }
            index = end;
        } else {
            let mut buffer = String::new();
            buffer.push(c);
            plain(&mut out, &buffer);
            index += 1;
        }
    }
    out
}

fn is_primitive(word: &str) -> bool {
    matches!(
        word,
        "u8" | "u16" | "u32" | "u64" | "u128" | "usize" | "i8" | "i16" | "i32" | "i64" | "i128" | "isize" | "f32"
            | "f64" | "bool" | "char" | "str"
    )
}

/// Languages whose comments run from a marker to the end of the line.
fn line_commented(text: &str, marker: &str, keywords: &[&str], prompt: bool) -> String {
    let marker_chars: Vec<char> = marker.chars().collect();
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len() * 2);
    let mut index = 0;
    let mut at_line_start = true;
    while index < chars.len() {
        let c = chars[index];

        if prompt && at_line_start && c == '$' && index + 1 < chars.len() && chars[index + 1] == ' ' {
            span(&mut out, "p", "$ ");
            index += 2;
            at_line_start = false;
            continue;
        }

        let mut is_comment = index + marker_chars.len() <= chars.len();
        if is_comment {
            let mut offset = 0;
            while offset < marker_chars.len() {
                if chars[index + offset] != marker_chars[offset] {
                    is_comment = false;
                    break;
                }
                offset += 1;
            }
        }
        // In a shell, `#` starts a comment only at the start of a word.
        if is_comment && marker == "#" && index > 0 && !chars[index - 1].is_whitespace() {
            is_comment = false;
        }

        if is_comment {
            let end = line_end(&chars, index);
            span(&mut out, "c", &slice(&chars, index, end));
            index = end;
        } else if c == '"' || (c == '\'' && marker == "#") {
            let end = string_end(&chars, index, c);
            span(&mut out, "s", &slice(&chars, index, end));
            index = end;
        } else if is_word_start(c) {
            let mut end = index + 1;
            while end < chars.len() && is_word_part(chars[end]) {
                end += 1;
            }
            let word = slice(&chars, index, end);
            if contains(keywords, &word) {
                span(&mut out, "k", &word);
            } else {
                plain(&mut out, &word);
            }
            index = end;
        } else {
            let mut buffer = String::new();
            buffer.push(c);
            plain(&mut out, &buffer);
            index += 1;
        }
        at_line_start = c == '\n';
    }
    out
}

/// Highlights `text` as `lang`, giving escaped HTML. An unknown language is only escaped.
pub fn to_html(lang: &str, text: &str) -> String {
    match lang {
        "rattle" | "rust" | "rs" | "rt" => rattle(text),
        "antt" => line_commented(text, "--", &ANTT_KEYWORDS, false),
        "sh" | "bash" | "shell" | "console" => line_commented(text, "#", &[], true),
        "starlark" | "bazel" | "python" | "toml" | "yaml" => line_commented(text, "#", &STARLARK_KEYWORDS, false),
        _ => escape::html(text),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rattle_tokens() {
        assert_eq!(
            to_html("rattle", "fn main() { let x: u8 = 42; } // done"),
            "<span class=\"k\">fn</span> main() { <span class=\"k\">let</span> x: <span class=\"t\">u8</span> = <span class=\"n\">42</span>; } <span class=\"c\">// done</span>"
        );
    }

    #[test]
    fn rattle_strings_macros_attributes() {
        assert_eq!(
            to_html("rust", "#[total]\nprintln!(\"a < b\");"),
            "<span class=\"a\">#[total]</span>\n<span class=\"m\">println!</span>(<span class=\"s\">&quot;a &lt; b&quot;</span>);"
        );
        assert_eq!(to_html("rust", "a != b"), "a != b");
    }

    #[test]
    fn characters_and_lifetimes() {
        assert_eq!(to_html("rust", "'a'"), "<span class=\"s\">&#39;a&#39;</span>");
        assert_eq!(to_html("rust", "'\\n'"), "<span class=\"s\">&#39;\\n&#39;</span>");
        assert_eq!(to_html("rust", "&'a str"), "&amp;<span class=\"t\">&#39;a</span> <span class=\"t\">str</span>");
    }

    #[test]
    fn contract_keywords() {
        assert_eq!(
            to_html("rattle", "requires { n < 10 }"),
            "<span class=\"k\">requires</span> { n &lt; <span class=\"n\">10</span> }"
        );
    }

    #[test]
    fn shell_prompt_and_comment() {
        assert_eq!(
            to_html("sh", "$ ./bootstrap.sh # hours\necho a#b"),
            "<span class=\"p\">$ </span>./bootstrap.sh <span class=\"c\"># hours</span>\necho a#b"
        );
    }

    #[test]
    fn antt_comment_and_keyword() {
        assert_eq!(
            to_html("antt", "abbrev pub f : ℕ -- note"),
            "<span class=\"k\">abbrev</span> <span class=\"k\">pub</span> f : ℕ <span class=\"c\">-- note</span>"
        );
    }

    #[test]
    fn unknown_language_is_escaped() {
        assert_eq!(to_html("text", "<b>&"), "&lt;b&gt;&amp;");
        assert_eq!(to_html("", "<script>"), "&lt;script&gt;");
    }

    #[test]
    fn output_never_contains_raw_markup_from_input() {
        let hostile = "</code></pre><script>alert(1)</script> \"'</span>";
        for lang in ["rattle", "antt", "sh", "starlark", "text"] {
            let html = to_html(lang, hostile);
            assert!(!html.contains("<script>"), "{lang}");
            assert!(!html.contains("</code>"), "{lang}");
            assert!(!html.contains("</pre>"), "{lang}");
        }
    }
}

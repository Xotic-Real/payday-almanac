//! The settings format of the site's file and of each page's front matter: one `key: value` to a line.
//!
//! A line that starts with `#` is a comment. A key may repeat, which makes a list. Nothing is quoted or
//! escaped, and a value runs to the end of its line, so a value can hold any character but a line break.

/// One setting, with the line it is on for error messages.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub key: String,
    pub value: String,
    pub line: usize,
}

fn is_key(text: &str) -> bool {
    let bytes = text.as_bytes();
    if bytes.is_empty() {
        return false;
    }
    let mut i = 0;
    while i < bytes.len() {
        let c = bytes[i];
        if !((c >= b'a' && c <= b'z') || (c >= b'0' && c <= b'9') || c == b'_' || c == b'.' || c == b'-') {
            return false;
        }
        i += 1;
    }
    true
}

/// Reads settings. `first_line` is the number of the text's first line in its file.
pub fn parse(text: &str, first_line: usize) -> Result<Vec<Entry>, String> {
    let mut entries: Vec<Entry> = Vec::new();
    let mut number = first_line;
    for line in text.lines() {
        let trimmed = line.trim();
        if !trimmed.is_empty() && !trimmed.starts_with('#') {
            let (key, value) = match trimmed.split_once(':') {
                Some(parts) => parts,
                // What is there isn't repeated, here or below: it may be a wallet's key in the wrong place.
                None => return Err(format!("line {number}: expected 'key: value'")),
            };
            let key = key.trim();
            if !is_key(key) {
                return Err(format!("line {number}: what stands before the ':' isn't a key (use a-z, 0-9, '_', '.' and '-')"));
            }
            entries.push(Entry { key: String::from(key), value: String::from(value.trim()), line: number });
        }
        number += 1;
    }
    Ok(entries)
}

/// Splits a page into its front matter and its body. The front matter is between two lines of `---`,
/// the first of which is the file's first line. A page with none gets no settings.
pub fn front_matter(text: &str) -> Result<(Vec<Entry>, String), String> {
    let mut lines: Vec<&str> = Vec::new();
    for line in text.lines() {
        lines.push(line);
    }
    if lines.is_empty() || lines[0].trim_end() != "---" {
        return Ok((Vec::new(), String::from(text)));
    }
    let mut end = 1;
    while end < lines.len() && lines[end].trim_end() != "---" {
        end += 1;
    }
    if end == lines.len() {
        return Err(String::from("the front matter that starts on line 1 has no closing '---'"));
    }
    let mut head = String::new();
    let mut i = 1;
    while i < end {
        head.push_str(lines[i]);
        head.push('\n');
        i += 1;
    }
    let mut body = String::new();
    let mut i = end + 1;
    while i < lines.len() {
        body.push_str(lines[i]);
        body.push('\n');
        i += 1;
    }
    let entries = match parse(&head, 2) {
        Ok(entries) => entries,
        Err(why) => return Err(why),
    };
    Ok((entries, body))
}

/// The value of a key that may appear once. An error if it appears twice.
pub fn get(entries: &[Entry], key: &str) -> Result<Option<String>, String> {
    let mut found: Option<String> = None;
    let mut i = 0;
    while i < entries.len() {
        if entries[i].key == key {
            if found.is_some() {
                return Err(format!("line {}: '{key}' is set twice", entries[i].line));
            }
            found = Some(entries[i].value.clone());
        }
        i += 1;
    }
    Ok(found)
}

/// The value of a key that has to appear once and not be empty.
pub fn required(entries: &[Entry], key: &str) -> Result<String, String> {
    match get(entries, key) {
        Ok(Some(value)) => {
            if value.is_empty() {
                Err(format!("'{key}' is empty"))
            } else {
                Ok(value)
            }
        }
        Ok(None) => Err(format!("'{key}' is missing")),
        Err(why) => Err(why),
    }
}

/// Every value of a key, in order.
pub fn all(entries: &[Entry], key: &str) -> Vec<String> {
    let mut values: Vec<String> = Vec::new();
    let mut i = 0;
    while i < entries.len() {
        if entries[i].key == key {
            values.push(entries[i].value.clone());
        }
        i += 1;
    }
    values
}

/// An error that names the first key which isn't in `known`, so that a misspelt key can't be silently ignored.
pub fn only(entries: &[Entry], known: &[&str]) -> Result<(), String> {
    let mut i = 0;
    while i < entries.len() {
        let mut found = false;
        let mut j = 0;
        while j < known.len() {
            if entries[i].key == known[j] {
                found = true;
            }
            j += 1;
        }
        if !found {
            return Err(format!("line {}: '{}' isn't a known key", entries[i].line, entries[i].key));
        }
        i += 1;
    }
    Ok(())
}

/// The parts of a value that are separated by commas, trimmed, without empty ones.
pub fn list(value: &str) -> Vec<String> {
    let mut parts: Vec<String> = Vec::new();
    for part in value.split(',') {
        let part = part.trim();
        if !part.is_empty() {
            parts.push(String::from(part));
        }
    }
    parts
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_keys_values_and_comments() {
        let entries = parse("# a comment\ntitle: A title: with a colon\n\nurl:https://example.org/a\nempty:\n", 1).unwrap();
        assert_eq!(entries.len(), 3);
        assert_eq!(entries[0], Entry { key: String::from("title"), value: String::from("A title: with a colon"), line: 2 });
        assert_eq!(entries[1].value, "https://example.org/a");
        assert_eq!(entries[1].line, 4);
        assert_eq!(entries[2].value, "");
        assert!(parse("no colon here", 1).unwrap_err().contains("line 1"));
        assert!(parse("Bad Key: x", 7).unwrap_err().contains("line 7"));
    }

    #[test]
    fn front_matter_is_optional_and_must_close() {
        let (entries, body) = front_matter("---\ntitle: T\ntag: a\ntag: b\n---\n# Heading\n\nText\n").unwrap();
        assert_eq!(required(&entries, "title").unwrap(), "T");
        assert_eq!(all(&entries, "tag"), vec![String::from("a"), String::from("b")]);
        assert_eq!(body, "# Heading\n\nText\n");
        let (none, whole) = front_matter("# Just a page\n").unwrap();
        assert!(none.is_empty());
        assert_eq!(whole, "# Just a page\n");
        assert!(front_matter("---\ntitle: T\n").is_err());
        assert!(front_matter("---\nbroken\n---\n").unwrap_err().contains("line 2"));
    }

    #[test]
    fn lookups() {
        let entries = parse("a: 1\nb: 2\nb: 3\nc:\n", 1).unwrap();
        assert_eq!(get(&entries, "a").unwrap(), Some(String::from("1")));
        assert_eq!(get(&entries, "z").unwrap(), None);
        assert!(get(&entries, "b").is_err());
        assert!(required(&entries, "c").is_err());
        assert!(required(&entries, "z").is_err());
        assert!(only(&entries, &["a", "b", "c"]).is_ok());
        assert!(only(&entries, &["a", "b"]).unwrap_err().contains("'c'"));
        assert_eq!(list(" x, y ,,z "), vec![String::from("x"), String::from("y"), String::from("z")]);
    }
}

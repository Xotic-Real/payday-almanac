//! Comma-separated values, as RFC 4180 writes them, for the data files that pages link to.

/// One value, in quotes if it has a comma, a quote or a line break.
pub fn field(value: &str) -> String {
    let mut needs_quotes = value.starts_with(' ') || value.ends_with(' ');
    for c in value.chars() {
        if c == ',' || c == '"' || c == '\n' || c == '\r' {
            needs_quotes = true;
        }
    }
    if !needs_quotes {
        return String::from(value);
    }
    let mut out = String::with_capacity(value.len() + 2);
    out.push('"');
    for c in value.chars() {
        if c == '"' {
            out.push('"');
        }
        out.push(c);
    }
    out.push('"');
    out
}

/// A table as CSV, with a line break of `\r\n` after each row, as the RFC has it.
pub fn write(header: &[String], rows: &[Vec<String>]) -> String {
    let mut out = String::new();
    write_row(header, &mut out);
    for row in rows {
        write_row(row, &mut out);
    }
    out
}

fn write_row(row: &[String], out: &mut String) {
    let mut i = 0;
    while i < row.len() {
        if i > 0 {
            out.push(',');
        }
        out.push_str(&field(&row[i]));
        i += 1;
    }
    out.push_str("\r\n");
}

/// Reads CSV into rows. A quoted value may hold commas, line breaks and doubled quotes.
/// It refuses a quote in the middle of a bare value and a quoted value that doesn't end.
pub fn parse(text: &str) -> Result<Vec<Vec<String>>, String> {
    let chars: Vec<char> = text.chars().collect();
    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut row: Vec<String> = Vec::new();
    let mut value = String::new();
    let mut line = 1;
    let mut i = 0;
    // Whether the row has anything yet, so that a final line break doesn't add an empty row.
    let mut started = false;
    while i < chars.len() {
        let c = chars[i];
        if c == '"' && value.is_empty() {
            started = true;
            i += 1;
            let mut closed = false;
            while i < chars.len() {
                if chars[i] == '"' {
                    if i + 1 < chars.len() && chars[i + 1] == '"' {
                        value.push('"');
                        i += 2;
                    } else {
                        closed = true;
                        i += 1;
                        break;
                    }
                } else {
                    if chars[i] == '\n' {
                        line += 1;
                    }
                    value.push(chars[i]);
                    i += 1;
                }
            }
            if !closed {
                return Err(format!("line {line}: a quoted value doesn't end"));
            }
            if i < chars.len() && chars[i] != ',' && chars[i] != '\n' && chars[i] != '\r' {
                return Err(format!("line {line}: text after a closing quote"));
            }
            // An empty quoted value has to stay a value, so it is marked by pushing the row's value now.
            if i >= chars.len() || chars[i] != ',' {
                row.push(value);
                value = String::new();
                // Skip the line break, and end the row.
                if i < chars.len() && chars[i] == '\r' {
                    i += 1;
                }
                if i < chars.len() && chars[i] == '\n' {
                    i += 1;
                    line += 1;
                }
                rows.push(row);
                row = Vec::new();
                started = false;
            } else {
                row.push(value);
                value = String::new();
                i += 1;
                // A comma at the end of the text or of a line is followed by an empty value.
                if i >= chars.len() || chars[i] == '\n' || chars[i] == '\r' {
                    row.push(String::new());
                    if i < chars.len() && chars[i] == '\r' {
                        i += 1;
                    }
                    if i < chars.len() && chars[i] == '\n' {
                        i += 1;
                        line += 1;
                    }
                    rows.push(row);
                    row = Vec::new();
                    started = false;
                }
            }
            continue;
        }
        if c == '"' {
            return Err(format!("line {line}: a quote inside a value that isn't quoted"));
        }
        if c == ',' {
            row.push(value);
            value = String::new();
            started = true;
            i += 1;
            continue;
        }
        if c == '\r' && i + 1 < chars.len() && chars[i + 1] == '\n' {
            i += 1;
            continue;
        }
        if c == '\n' {
            if started || !value.is_empty() {
                row.push(value);
                value = String::new();
                rows.push(row);
                row = Vec::new();
                started = false;
            }
            line += 1;
            i += 1;
            continue;
        }
        value.push(c);
        started = true;
        i += 1;
    }
    if started || !value.is_empty() {
        row.push(value);
        rows.push(row);
    }
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(values: &[&str]) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for value in values {
            out.push(String::from(*value));
        }
        out
    }

    #[test]
    fn quotes_only_where_needed() {
        assert_eq!(field("plain"), "plain");
        assert_eq!(field("$1,234"), "\"$1,234\"");
        assert_eq!(field("say \"hi\""), "\"say \"\"hi\"\"\"");
        assert_eq!(field("two\nlines"), "\"two\nlines\"");
        assert_eq!(field(" padded"), "\" padded\"");
        assert_eq!(field(""), "");
    }

    #[test]
    fn writes_and_reads_back() {
        let header = row(&["Size (kWh)", "Rebate", "Note"]);
        let rows = vec![row(&["13.5", "$5,022", "say \"hi\""]), row(&["10", "", "two\nlines"]), row(&["", "x", ""])];
        let text = write(&header, &rows);
        assert_eq!(text, "Size (kWh),Rebate,Note\r\n13.5,\"$5,022\",\"say \"\"hi\"\"\"\r\n10,,\"two\nlines\"\r\n,x,\r\n");
        let mut all = vec![header];
        all.extend(rows);
        assert_eq!(parse(&text).unwrap(), all);
    }

    #[test]
    fn reads_plain_files_and_refuses_broken_ones() {
        assert_eq!(parse("a,b\n1,2\n").unwrap(), vec![row(&["a", "b"]), row(&["1", "2"])]);
        assert_eq!(parse("a,b\n1,2").unwrap(), vec![row(&["a", "b"]), row(&["1", "2"])]);
        assert_eq!(parse("a,\n,b\n").unwrap(), vec![row(&["a", ""]), row(&["", "b"])]);
        assert_eq!(parse("\"\",\"x\"\n").unwrap(), vec![row(&["", "x"])]);
        assert_eq!(parse("\"a\",\n").unwrap(), vec![row(&["a", ""])]);
        assert_eq!(parse("").unwrap(), Vec::<Vec<String>>::new());
        assert_eq!(parse("a\n\nb\n").unwrap(), vec![row(&["a"]), row(&["b"])]);
        assert!(parse("a\"b,c\n").unwrap_err().contains("line 1"));
        assert!(parse("x\n\"open\n").unwrap_err().contains("doesn't end"));
        assert!(parse("\"a\"b\n").unwrap_err().contains("after a closing quote"));
    }
}

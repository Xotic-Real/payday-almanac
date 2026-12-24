// Escaping for every output format the generator writes. Everything that reaches a page goes
// through one of these functions, so a mistake here would be a mistake everywhere.

/// Escapes text for an HTML text node or a quoted attribute value.
pub fn html(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + text.len() / 8 + 8);
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(c),
        }
    }
    out
}

/// Escapes text for XML (sitemaps and feeds). Control characters that XML 1.0 forbids are dropped.
pub fn xml(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + text.len() / 8 + 8);
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            '\t' | '\n' | '\r' => out.push(c),
            _ => {
                if (c as u32) >= 0x20 {
                    out.push(c);
                }
            }
        }
    }
    out
}

fn hex_digit(value: u32) -> char {
    match value {
        0 => '0',
        1 => '1',
        2 => '2',
        3 => '3',
        4 => '4',
        5 => '5',
        6 => '6',
        7 => '7',
        8 => '8',
        9 => '9',
        10 => 'a',
        11 => 'b',
        12 => 'c',
        13 => 'd',
        14 => 'e',
        _ => 'f',
    }
}

fn push_unicode_escape(out: &mut String, code: u32) {
    out.push_str("\\u");
    out.push(hex_digit((code >> 12) & 15));
    out.push(hex_digit((code >> 8) & 15));
    out.push(hex_digit((code >> 4) & 15));
    out.push(hex_digit(code & 15));
}

/// Escapes text for the inside of a JSON string. It also escapes `<`, `>` and `&`, so the result
/// can sit inside a `<script type="application/ld+json">` element without ending it early.
pub fn json(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + text.len() / 8 + 8);
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '<' | '>' | '&' | '\u{2028}' | '\u{2029}' => push_unicode_escape(&mut out, c as u32),
            _ => {
                if (c as u32) < 0x20 {
                    push_unicode_escape(&mut out, c as u32);
                } else {
                    out.push(c);
                }
            }
        }
    }
    out
}

/// Makes a URL fragment or file name from a heading: lowercase ASCII letters and digits,
/// with single dashes between words. Anything else is dropped.
pub fn slug(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut pending_dash = false;
    for c in text.chars() {
        if c.is_ascii_alphanumeric() {
            if pending_dash && !out.is_empty() {
                out.push('-');
            }
            pending_dash = false;
            out.push(c.to_ascii_lowercase());
        } else {
            pending_dash = true;
        }
    }
    out
}

/// Says whether a link target is one the generator will write into an `href`.
/// Relative links and fragments are allowed, and so are the listed schemes. Everything else,
/// including `javascript:` and `data:`, is refused.
pub fn is_safe_url(url: &str) -> bool {
    if url.is_empty() {
        return false;
    }
    for c in url.chars() {
        if (c as u32) < 0x21 || c == '"' || c == '<' || c == '>' || c == '\\' || c == '`' {
            return false;
        }
    }
    let mut scheme_end = None;
    for (index, c) in url.char_indices() {
        if c == ':' {
            scheme_end = Some(index);
            break;
        }
        if c == '/' || c == '?' || c == '#' {
            break;
        }
    }
    match scheme_end {
        None => !url.starts_with("//"),
        Some(end) => {
            let scheme = url[..end].to_ascii_lowercase();
            scheme == "https"
                || scheme == "http"
                || scheme == "mailto"
                || scheme == "bitcoin"
                || scheme == "lightning"
                || scheme == "monero"
                || scheme == "ethereum"
                || scheme == "litecoin"
                || scheme == "zcash"
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn html_escapes_every_special_character() {
        assert_eq!(html("a<b>&\"c'"), "a&lt;b&gt;&amp;&quot;c&#39;");
        assert_eq!(html("plain ünïcödé"), "plain ünïcödé");
        assert_eq!(html(""), "");
    }

    #[test]
    fn html_output_has_no_raw_specials() {
        let nasty = "<script>alert('x')</script> & \"quoted\" </p><img src=x onerror=alert(1)>";
        let escaped = html(nasty);
        assert!(!escaped.contains('<'));
        assert!(!escaped.contains('>'));
        assert!(!escaped.contains('"'));
        assert!(!escaped.contains('\''));
    }

    #[test]
    fn xml_drops_forbidden_control_characters() {
        assert_eq!(xml("a\u{0}b\u{1f}c\td"), "abc\td");
        assert_eq!(xml("<&>'\""), "&lt;&amp;&gt;&apos;&quot;");
    }

    #[test]
    fn json_escapes_quotes_controls_and_script_enders() {
        assert_eq!(json("say \"hi\"\n"), "say \\\"hi\\\"\\n");
        assert_eq!(json("back\\slash"), "back\\\\slash");
        assert_eq!(json("</script>"), "\\u003c/script\\u003e");
        assert_eq!(json("\u{1}"), "\\u0001");
        assert_eq!(json("a&b"), "a\\u0026b");
        assert_eq!(json("\u{2028}"), "\\u2028");
    }

    #[test]
    fn slug_is_lowercase_words_joined_by_dashes() {
        assert_eq!(slug("How do I read a file?"), "how-do-i-read-a-file");
        assert_eq!(slug("  --Hello,   World!--  "), "hello-world");
        assert_eq!(slug("`#[total]` functions"), "total-functions");
        assert_eq!(slug("???"), "");
    }

    #[test]
    fn safe_urls() {
        assert!(is_safe_url("https://example.org/a?b=c#d"));
        assert!(is_safe_url("/install/"));
        assert!(is_safe_url("../guide/#top"));
        assert!(is_safe_url("#section"));
        assert!(is_safe_url("mailto:hello@example.org"));
        assert!(is_safe_url("bitcoin:bc1qexample?amount=0.001"));
        assert!(is_safe_url("page.html?time=12:30"));
        assert!(!is_safe_url("javascript:alert(1)"));
        assert!(!is_safe_url("JaVaScRiPt:alert(1)"));
        assert!(!is_safe_url("data:text/html,<script>"));
        assert!(!is_safe_url("vbscript:x"));
        assert!(!is_safe_url("//evil.example/path"));
        assert!(!is_safe_url("https://example.org/\"onmouseover=\"x"));
        assert!(!is_safe_url("java\tscript:alert(1)"));
        assert!(!is_safe_url(""));
        assert!(!is_safe_url("file:///etc/passwd"));
    }
}

// A small, strict Markdown subset. It supports what the site's pages use and nothing else:
// headings, paragraphs, fenced code, lists, tables, block quotes with GitHub-style alerts, rules,
// and inline code, emphasis and links. Raw HTML is never passed through: it is escaped like any
// other text, so a page's source cannot inject markup.

use crate::date;
use crate::escape;
use crate::highlight;

#[derive(Debug, Clone, PartialEq)]
pub enum Block {
    Heading { level: usize, text: String, id: String },
    Paragraph(String),
    Code { lang: String, title: String, text: String },
    List { ordered: bool, items: Vec<String> },
    /// `ids` is empty, or has a name for each row that a link can end with.
    Table { header: Vec<String>, rows: Vec<Vec<String>>, ids: Vec<String> },
    Quote { kind: String, text: String },
    Rule,
    /// Markup that the generator itself wrote, with the Markdown that stands for it in a page's Markdown twin.
    /// The parser never makes one, so a page's source still can't inject markup.
    Html { html: String, markdown: String },
}

/// How a page's links to the site's own pages are written. A page's source names another page by its
/// path from the site's root, as in `/answers/read-a-file/`.
#[derive(Debug, Clone, PartialEq)]
pub struct Links {
    /// What goes before such a path in HTML to make it relative to the page, as `../../` does. So the
    /// site works under any address and from a folder on disk.
    pub root: String,
    /// The site's address with no slash at its end, which goes before such a path in Markdown and feeds.
    pub base: String,
}

impl Links {
    /// Links as a page at the site's root writes them.
    pub fn at_root(base: &str) -> Links {
        Links { root: String::new(), base: String::from(base) }
    }

    /// The `href` of a link in HTML.
    pub fn html(&self, target: &str) -> String {
        if is_site_path(target) {
            let rest = &target[1..];
            if self.root.is_empty() && (rest.is_empty() || rest.starts_with('#')) {
                return format!("./{rest}");
            }
            return format!("{}{rest}", self.root);
        }
        String::from(target)
    }

    /// The target of a link in Markdown, which is read away from the site.
    pub fn absolute(&self, target: &str) -> String {
        if is_site_path(target) {
            return format!("{}{target}", self.base);
        }
        String::from(target)
    }
}

/// Whether a link's target names a page or a file of this site by its path from the root.
pub fn is_site_path(target: &str) -> bool {
    target.starts_with('/') && !target.starts_with("//")
}

const HTML: u8 = 0;
const PLAIN: u8 = 1;
const MARKDOWN: u8 = 2;
const TARGETS: u8 = 3;

/// A table whose rows have no addresses of their own.
pub fn table(header: Vec<String>, rows: Vec<Vec<String>>) -> Block {
    Block::Table { header, rows, ids: Vec::new() }
}

fn starts_with_fence(line: &str) -> bool {
    line.trim_start().starts_with("```")
}

fn heading_level(line: &str) -> usize {
    let mut level = 0;
    for c in line.chars() {
        if c == '#' {
            level += 1;
        } else {
            break;
        }
    }
    if level >= 1 && level <= 6 && line[level..].starts_with(' ') {
        level
    } else {
        0
    }
}

fn is_rule(line: &str) -> bool {
    let trimmed = line.trim();
    trimmed == "---" || trimmed == "***" || trimmed == "___"
}

fn unordered_item(line: &str) -> Option<&str> {
    if line.starts_with("- ") || line.starts_with("* ") {
        Some(&line[2..])
    } else {
        None
    }
}

fn ordered_item(line: &str) -> Option<&str> {
    let mut digits = 0;
    for c in line.chars() {
        if c.is_ascii_digit() {
            digits += 1;
        } else {
            break;
        }
    }
    if digits == 0 || digits > 9 {
        return None;
    }
    let rest = &line[digits..];
    if rest.starts_with(". ") {
        Some(&rest[2..])
    } else {
        None
    }
}

fn is_table_row(line: &str) -> bool {
    line.trim_start().starts_with('|')
}

fn is_quote(line: &str) -> bool {
    line.starts_with('>')
}

fn starts_block(line: &str) -> bool {
    starts_with_fence(line)
        || heading_level(line) > 0
        || is_rule(line)
        || unordered_item(line).is_some()
        || ordered_item(line).is_some()
        || is_table_row(line)
        || is_quote(line)
}

/// Splits a table row into its cells. A `|` inside a code span or after a backslash is text.
fn split_row(line: &str) -> Vec<String> {
    let trimmed = line.trim();
    let chars: Vec<char> = trimmed.chars().collect();
    let mut cells: Vec<String> = Vec::new();
    let mut cell = String::new();
    let mut in_code = false;
    let mut index = 0;
    while index < chars.len() {
        let c = chars[index];
        if c == '\\' && index + 1 < chars.len() && chars[index + 1] == '|' {
            cell.push('|');
            index += 2;
            continue;
        }
        if c == '`' {
            in_code = !in_code;
            cell.push(c);
        } else if c == '|' && !in_code {
            cells.push(cell.trim().to_string());
            cell = String::new();
        } else {
            cell.push(c);
        }
        index += 1;
    }
    cells.push(cell.trim().to_string());
    // A row is written `| a | b |`, so the first and last pieces are empty.
    if !cells.is_empty() && cells[0].is_empty() {
        cells.remove(0);
    }
    if !cells.is_empty() && cells[cells.len() - 1].is_empty() {
        cells.pop();
    }
    cells
}

fn is_separator_row(line: &str) -> bool {
    let cells = split_row(line);
    if cells.is_empty() {
        return false;
    }
    for cell in &cells {
        if cell.is_empty() {
            return false;
        }
        for c in cell.chars() {
            if c != '-' && c != ':' {
                return false;
            }
        }
    }
    true
}

/// Reads the info string of a fence, such as "rattle title=src/main.rs".
fn fence_info(line: &str) -> (String, String) {
    let info = line.trim_start().trim_start_matches('`').trim();
    let mut lang = String::new();
    let mut title = String::new();
    for (index, word) in info.split_whitespace().enumerate() {
        if index == 0 && !word.contains('=') {
            lang = word.to_string();
        } else if let Some(value) = word.strip_prefix("title=") {
            title = value.to_string();
        }
    }
    (lang, title)
}

fn unique_id(base: &str, used: &mut Vec<String>) -> String {
    let stem = if base.is_empty() { "section".to_string() } else { base.to_string() };
    let mut candidate = stem.clone();
    let mut number = 2;
    while used.contains(&candidate) {
        candidate = format!("{stem}-{number}");
        number += 1;
    }
    used.push(candidate.clone());
    candidate
}

/// Parses a page's Markdown into blocks.
pub fn parse(source: &str) -> Vec<Block> {
    let lines: Vec<&str> = source.lines().collect();
    let mut blocks: Vec<Block> = Vec::new();
    let mut used_ids: Vec<String> = Vec::new();
    let mut index = 0;

    while index < lines.len() {
        let line = lines[index];
        if line.trim().is_empty() {
            index += 1;
            continue;
        }

        if starts_with_fence(line) {
            let (lang, title) = fence_info(line);
            let mut text = String::new();
            index += 1;
            while index < lines.len() && !starts_with_fence(lines[index]) {
                text.push_str(lines[index]);
                text.push('\n');
                index += 1;
            }
            index += 1; // The closing fence, if there is one.
            blocks.push(Block::Code { lang, title, text });
            continue;
        }

        let level = heading_level(line);
        if level > 0 {
            let text = line[level..].trim().to_string();
            let id = unique_id(&escape::slug(&plain_text(&text)), &mut used_ids);
            blocks.push(Block::Heading { level, text, id });
            index += 1;
            continue;
        }

        if is_rule(line) {
            blocks.push(Block::Rule);
            index += 1;
            continue;
        }

        if is_quote(line) {
            let mut kind = String::new();
            let mut text = String::new();
            while index < lines.len() && is_quote(lines[index]) {
                let inner = lines[index][1..].trim();
                if text.is_empty() && kind.is_empty() && inner.starts_with("[!") && inner.ends_with(']') {
                    kind = inner[2..inner.len() - 1].to_ascii_lowercase();
                } else {
                    if !text.is_empty() {
                        text.push('\n');
                    }
                    text.push_str(inner);
                }
                index += 1;
            }
            blocks.push(Block::Quote { kind, text });
            continue;
        }

        if unordered_item(line).is_some() || ordered_item(line).is_some() {
            let ordered = ordered_item(line).is_some();
            let mut items: Vec<String> = Vec::new();
            while index < lines.len() {
                let current = lines[index];
                let item = if ordered { ordered_item(current) } else { unordered_item(current) };
                match item {
                    Some(text) => items.push(text.trim().to_string()),
                    None => {
                        // An indented line continues the item above it.
                        if current.starts_with("  ") && !current.trim().is_empty() && !items.is_empty() {
                            let last = items.len() - 1;
                            items[last].push(' ');
                            items[last].push_str(current.trim());
                        } else {
                            break;
                        }
                    }
                }
                index += 1;
            }
            blocks.push(Block::List { ordered, items });
            continue;
        }

        if is_table_row(line) && index + 1 < lines.len() && is_separator_row(lines[index + 1]) {
            let header = split_row(line);
            let mut rows: Vec<Vec<String>> = Vec::new();
            index += 2;
            while index < lines.len() && is_table_row(lines[index]) {
                let mut row = split_row(lines[index]);
                while row.len() < header.len() {
                    row.push(String::new());
                }
                row.truncate(header.len());
                rows.push(row);
                index += 1;
            }
            blocks.push(table(header, rows));
            continue;
        }

        let mut text = line.trim().to_string();
        index += 1;
        while index < lines.len() && !lines[index].trim().is_empty() && !starts_block(lines[index]) {
            text.push(' ');
            text.push_str(lines[index].trim());
            index += 1;
        }
        blocks.push(Block::Paragraph(text));
    }
    blocks
}

fn matches_at(chars: &[char], index: usize, pattern: &[char]) -> bool {
    if index + pattern.len() > chars.len() {
        return false;
    }
    let mut offset = 0;
    while offset < pattern.len() {
        if chars[index + offset] != pattern[offset] {
            return false;
        }
        offset += 1;
    }
    true
}

/// Counts the backticks that start at `index`.
fn backtick_run(chars: &[char], index: usize) -> usize {
    let mut count = 0;
    while index + count < chars.len() && chars[index + count] == '`' {
        count += 1;
    }
    count
}

/// Finds the end of a code span that opens with `ticks` backticks at `start`. It returns the
/// index of the closing run.
fn code_span_end(chars: &[char], start: usize, ticks: usize) -> Option<usize> {
    let mut index = start + ticks;
    while index < chars.len() {
        if chars[index] == '`' {
            let run = backtick_run(chars, index);
            if run == ticks {
                return Some(index);
            }
            index += run;
        } else {
            index += 1;
        }
    }
    None
}

/// Finds where `pattern` next occurs at or after `from`, outside code spans and escapes.
fn find_closing(chars: &[char], from: usize, pattern: &[char]) -> Option<usize> {
    let mut index = from;
    while index < chars.len() {
        let c = chars[index];
        if c == '\\' {
            index += 2;
            continue;
        }
        if c == '`' {
            let ticks = backtick_run(chars, index);
            match code_span_end(chars, index, ticks) {
                Some(end) => {
                    index = end + ticks;
                    continue;
                }
                None => {
                    index += ticks;
                    continue;
                }
            }
        }
        if matches_at(chars, index, pattern) {
            return Some(index);
        }
        index += 1;
    }
    None
}

fn collect(chars: &[char], from: usize, to: usize) -> String {
    let mut text = String::new();
    let mut index = from;
    while index < to {
        text.push(chars[index]);
        index += 1;
    }
    text
}

fn is_escapable(c: char) -> bool {
    matches!(c, '\\' | '`' | '*' | '_' | '[' | ']' | '(' | ')' | '<' | '>' | '|' | '#' | '!' | '{' | '}')
}

/// A link's parts, if `[` at `start` opens one: the text's end, the target, and the index after `)`.
fn link_at(chars: &[char], start: usize) -> Option<(usize, String, usize)> {
    let close = find_closing(chars, start + 1, &[']'])?;
    if close + 1 >= chars.len() || chars[close + 1] != '(' {
        return None;
    }
    let mut index = close + 2;
    let mut depth = 1;
    while index < chars.len() {
        let c = chars[index];
        if c == '(' {
            depth += 1;
        } else if c == ')' {
            depth -= 1;
            if depth == 0 {
                break;
            }
        } else if c == ' ' || c == '\n' {
            return None;
        }
        index += 1;
    }
    if index >= chars.len() {
        return None;
    }
    Some((close, collect(chars, close + 2, index), index + 1))
}

fn inline_range(chars: &[char], from: usize, to: usize, allow_links: bool, mode: u8, links: &Links, out: &mut String) {
    let mut index = from;
    while index < to {
        let c = chars[index];

        if c == '\\' && index + 1 < to && is_escapable(chars[index + 1]) {
            if mode == MARKDOWN {
                out.push('\\');
            }
            push_text(out, chars[index + 1], mode);
            index += 2;
            continue;
        }

        if c == '`' {
            let ticks = backtick_run(chars, index);
            if let Some(end) = code_span_end(chars, index, ticks) {
                if end < to {
                    let code = collect(chars, index + ticks, end);
                    if mode == HTML {
                        out.push_str("<code>");
                        out.push_str(&escape::html(code.trim()));
                        out.push_str("</code>");
                    } else if mode == PLAIN {
                        out.push_str(code.trim());
                    } else if mode == MARKDOWN {
                        out.push_str(&collect(chars, index, end + ticks));
                    }
                    index = end + ticks;
                    continue;
                }
            }
        }

        if c == '*' && matches_at(chars, index, &['*', '*']) {
            if let Some(end) = find_closing(chars, index + 2, &['*', '*']) {
                if end < to && end > index + 2 {
                    if mode == HTML {
                        out.push_str("<strong>");
                    } else if mode == MARKDOWN {
                        out.push_str("**");
                    }
                    inline_range(chars, index + 2, end, allow_links, mode, links, out);
                    if mode == HTML {
                        out.push_str("</strong>");
                    } else if mode == MARKDOWN {
                        out.push_str("**");
                    }
                    index = end + 2;
                    continue;
                }
            }
        }

        if c == '*' && index + 1 < to && chars[index + 1] != ' ' && chars[index + 1] != '*' {
            if let Some(end) = find_closing(chars, index + 1, &['*']) {
                if end < to && end > index + 1 && chars[end - 1] != ' ' {
                    if mode == HTML {
                        out.push_str("<em>");
                    } else if mode == MARKDOWN {
                        out.push('*');
                    }
                    inline_range(chars, index + 1, end, allow_links, mode, links, out);
                    if mode == HTML {
                        out.push_str("</em>");
                    } else if mode == MARKDOWN {
                        out.push('*');
                    }
                    index = end + 1;
                    continue;
                }
            }
        }

        if c == '[' && allow_links {
            if let Some((text_end, target, after)) = link_at(chars, index) {
                if after <= to {
                    if escape::is_safe_url(&target) {
                        if mode == HTML {
                            out.push_str("<a href=\"");
                            out.push_str(&escape::html(&links.html(&target)));
                            out.push('"');
                            if target.starts_with("http://") || target.starts_with("https://") {
                                out.push_str(" rel=\"noopener noreferrer\"");
                            }
                            out.push('>');
                        } else if mode == MARKDOWN {
                            out.push('[');
                        } else if mode == TARGETS {
                            out.push_str(&target);
                            out.push('\n');
                        }
                        inline_range(chars, index + 1, text_end, false, mode, links, out);
                        if mode == HTML {
                            out.push_str("</a>");
                        } else if mode == MARKDOWN {
                            out.push_str("](");
                            out.push_str(&links.absolute(&target));
                            out.push(')');
                        }
                    } else {
                        // An unsafe target is dropped, and the link's text stays as plain text.
                        inline_range(chars, index + 1, text_end, false, mode, links, out);
                    }
                    index = after;
                    continue;
                }
            }
        }

        if c == '<' && allow_links {
            if let Some(end) = find_closing(chars, index + 1, &['>']) {
                if end < to {
                    let target = collect(chars, index + 1, end);
                    let is_web = target.starts_with("https://") || target.starts_with("http://");
                    if is_web && escape::is_safe_url(&target) {
                        if mode == HTML {
                            out.push_str("<a href=\"");
                            out.push_str(&escape::html(&target));
                            out.push_str("\" rel=\"noopener noreferrer\">");
                            out.push_str(&escape::html(&target));
                            out.push_str("</a>");
                        } else if mode == PLAIN {
                            out.push_str(&target);
                        } else if mode == MARKDOWN {
                            out.push('<');
                            out.push_str(&target);
                            out.push('>');
                        } else {
                            out.push_str(&target);
                            out.push('\n');
                        }
                        index = end + 1;
                        continue;
                    }
                }
            }
        }

        push_text(out, c, mode);
        index += 1;
    }
}

fn push_text(out: &mut String, c: char, mode: u8) {
    if mode == TARGETS {
        return;
    }
    if mode != HTML {
        out.push(c);
        return;
    }
    match c {
        '&' => out.push_str("&amp;"),
        '<' => out.push_str("&lt;"),
        '>' => out.push_str("&gt;"),
        '"' => out.push_str("&quot;"),
        '\'' => out.push_str("&#39;"),
        _ => out.push(c),
    }
}

/// A request in a page's text for something that the generator makes: `{{name argument argument}}`.
#[derive(Debug, Clone, PartialEq)]
pub struct Directive {
    /// Where it starts and ends in the text, counted in characters, braces included.
    pub start: usize,
    pub end: usize,
    pub name: String,
    pub arguments: Vec<String>,
}

/// Finds the directives in text. One inside a code span is left alone, so that code can show braces.
pub fn directives(text: &str) -> Result<Vec<Directive>, String> {
    let chars: Vec<char> = text.chars().collect();
    let mut found: Vec<Directive> = Vec::new();
    let mut index = 0;
    while index < chars.len() {
        if chars[index] == '`' {
            let ticks = backtick_run(&chars, index);
            index = match code_span_end(&chars, index, ticks) {
                Some(end) => end + ticks,
                None => index + ticks,
            };
            continue;
        }
        if matches_at(&chars, index, &['{', '{']) {
            let mut end = index + 2;
            while end < chars.len() && !matches_at(&chars, end, &['}', '}']) {
                if chars[end] == '\n' || chars[end] == '{' {
                    break;
                }
                end += 1;
            }
            if end >= chars.len() || !matches_at(&chars, end, &['}', '}']) {
                return Err(format!("'{}' opens a directive that isn't closed with '}}}}' on the same line", collect(&chars, index, if end < chars.len() { end } else { chars.len() })));
            }
            let inner = collect(&chars, index + 2, end);
            let mut words: Vec<String> = Vec::new();
            for word in inner.split_whitespace() {
                words.push(String::from(word));
            }
            if words.is_empty() {
                return Err(String::from("'{{}}' names no directive"));
            }
            let name = words.remove(0);
            found.push(Directive { start: index, end: end + 2, name, arguments: words });
            index = end + 2;
            continue;
        }
        index += 1;
    }
    Ok(found)
}

/// The text with each directive replaced. `replacements` has one entry for each of `found`, in order,
/// and `None` leaves that directive as it is.
pub fn replace_directives(text: &str, found: &[Directive], replacements: &[Option<String>]) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut index = 0;
    let mut i = 0;
    while i < found.len() {
        out.push_str(&collect(&chars, index, found[i].start));
        match &replacements[i] {
            Some(replacement) => out.push_str(replacement),
            None => out.push_str(&collect(&chars, found[i].start, found[i].end)),
        }
        index = found[i].end;
        i += 1;
    }
    out.push_str(&collect(&chars, index, chars.len()));
    out
}

/// Renders inline Markdown as HTML.
pub fn inline_html(text: &str, links: &Links) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len() + 16);
    inline_range(&chars, 0, chars.len(), true, HTML, links, &mut out);
    out
}

/// Strips inline Markdown, leaving the words. Used for descriptions, titles and anchors.
pub fn plain_text(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    inline_range(&chars, 0, chars.len(), true, PLAIN, &Links::at_root(""), &mut out);
    out
}

/// Inline Markdown as it goes into a page's Markdown twin: the same text, with links to the site's own
/// pages made absolute and unsafe links reduced to their text.
pub fn inline_markdown(text: &str, links: &Links) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len() + 16);
    inline_range(&chars, 0, chars.len(), true, MARKDOWN, links, &mut out);
    out
}

/// The targets of the links in inline Markdown, in order.
pub fn inline_targets(text: &str) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::new();
    inline_range(&chars, 0, chars.len(), true, TARGETS, &Links::at_root(""), &mut out);
    let mut targets: Vec<String> = Vec::new();
    for line in out.lines() {
        targets.push(String::from(line));
    }
    targets
}

/// Whether a table's cell holds a number or an amount, so that its column can be set to the right.
fn is_numeric_cell(cell: &str) -> bool {
    let text = plain_text(cell);
    let mut has_digit = false;
    let mut first = true;
    for c in text.trim().chars() {
        if c.is_ascii_digit() {
            has_digit = true;
        } else if c == '-' || c == '+' || c == '\u{2212}' {
            // A sign comes first. Anywhere else it joins two numbers, as in a range or the year 2026-27,
            // and that is a label.
            if !first {
                return false;
            }
        } else if !(c == ',' || c == '.' || c == '$' || c == '%' || c == ' ') {
            return false;
        }
        first = false;
    }
    has_digit
}

/// A cell with more text than this may wrap onto more lines; shorter cells stay on one line.
const SHORT_CELL: usize = 28;

/// The longest part of a cell that is kept on one line when the cell wraps. A date fits, with a bracket after it.
const LONGEST_WHOLE: usize = 16;

/// Whether a part of a cell is a short date, such as `Thu 24 Dec 2026` or `24 Dec?,`. Nothing else has to
/// stay on one line, and anything that does makes a table wider.
fn is_date(part: &[&str]) -> bool {
    let mut i = 1;
    while i < part.len() {
        let day = part[i - 1].len() <= 2 && part[i - 1].bytes().all(|b| b.is_ascii_digit());
        if day && date::is_short_month(part[i].trim_end_matches(',').trim_end_matches('?')) {
            return true;
        }
        i += 1;
    }
    false
}

/// Which columns of a table have a cell with enough text that it should be allowed to wrap. The other
/// columns hold short things such as dates and amounts, which read badly when broken over lines.
fn long_columns(header: &[String], rows: &[Vec<String>]) -> Vec<bool> {
    let mut long: Vec<bool> = Vec::new();
    let mut column = 0;
    while column < header.len() {
        let mut any = false;
        let mut row = 0;
        while row < rows.len() {
            if column < rows[row].len() && plain_text(&rows[row][column]).chars().count() > SHORT_CELL {
                any = true;
            }
            row += 1;
        }
        long.push(any);
        column += 1;
    }
    long
}

/// Which columns of a table hold only numbers, below the header. An empty cell doesn't count against one.
fn numeric_columns(header: &[String], rows: &[Vec<String>]) -> Vec<bool> {
    let mut numeric: Vec<bool> = Vec::new();
    let mut column = 0;
    while column < header.len() {
        let mut all = true;
        let mut any = false;
        let mut row = 0;
        while row < rows.len() {
            if column < rows[row].len() && !rows[row][column].trim().is_empty() {
                if is_numeric_cell(&rows[row][column]) {
                    any = true;
                } else {
                    all = false;
                }
            }
            row += 1;
        }
        numeric.push(all && any);
        column += 1;
    }
    numeric
}

fn alert_label(kind: &str) -> &'static str {
    match kind {
        "note" => "Note",
        "tip" => "Tip",
        "important" => "Important",
        "warning" => "Warning",
        "caution" => "Caution",
        _ => "",
    }
}

/// The HTML of a table's cell that may wrap. The short parts of a list stay whole: `Thu 24 Dec 2026 (maybe Tue 29
/// Dec 2026)` breaks before or after the `(maybe`, and not inside a date.
fn cell_html(text: &str, links: &Links) -> String {
    // Only in plain words, where no part can end inside a link or a piece of code.
    for c in text.chars() {
        if !c.is_ascii_alphanumeric() && c != ' ' && c != ',' && c != '?' && c != '(' && c != ')' {
            return inline_html(text, links);
        }
    }
    let mut out: Vec<String> = Vec::new();
    let mut part: Vec<&str> = Vec::new();
    let words: Vec<&str> = text.split(' ').collect();
    let mut i = 0;
    while i < words.len() {
        let joins = words[i] == "or" || words[i] == "and" || words[i] == "(maybe";
        if !joins {
            part.push(words[i]);
        }
        if joins || words[i].ends_with(',') || i + 1 == words.len() {
            let whole = part.join(" ");
            if whole.len() > LONGEST_WHOLE {
                // A sentence, which may break anywhere.
                return inline_html(text, links);
            }
            if is_date(&part) {
                out.push(format!("<span class=\"nb\">{whole}</span>"));
            } else if !part.is_empty() {
                out.push(whole);
            }
            part.clear();
        }
        if joins {
            out.push(String::from(words[i]));
        }
        i += 1;
    }
    out.join(" ")
}

/// Renders blocks as HTML.
pub fn to_html(blocks: &[Block], links: &Links) -> String {
    let mut out = String::new();
    // A table is called by the heading above it, so that a reader who hears the page can tell its tables apart.
    let mut heading = String::new();
    let mut labels: Vec<String> = Vec::new();
    for block in blocks {
        match block {
            Block::Heading { level, text, id } => {
                heading = plain_text(text);
                // A page has one h1, its title, so headings in the text start at h2.
                let tag = if *level < 2 { 2 } else { *level };
                out.push_str(&format!("<h{tag} id=\"{}\">", escape::html(id)));
                out.push_str(&inline_html(text, links));
                out.push_str(&format!(
                    " <a class=\"anchor\" href=\"#{}\" aria-label=\"Link to this section\">#</a></h{tag}>\n",
                    escape::html(id)
                ));
            }
            Block::Paragraph(text) => {
                out.push_str("<p>");
                out.push_str(&inline_html(text, links));
                out.push_str("</p>\n");
            }
            Block::Code { lang, title, text } => {
                out.push_str("<figure class=\"code\">");
                if !title.is_empty() {
                    out.push_str("<figcaption>");
                    out.push_str(&escape::html(title));
                    out.push_str("</figcaption>");
                }
                out.push_str("<pre><code");
                if !lang.is_empty() {
                    out.push_str(" class=\"language-");
                    out.push_str(&escape::html(&escape::slug(lang)));
                    out.push('"');
                }
                out.push('>');
                out.push_str(&highlight::to_html(lang, text));
                out.push_str("</code></pre></figure>\n");
            }
            Block::List { ordered, items } => {
                out.push_str(if *ordered { "<ol>\n" } else { "<ul>\n" });
                for item in items {
                    out.push_str("<li>");
                    out.push_str(&inline_html(item, links));
                    out.push_str("</li>\n");
                }
                out.push_str(if *ordered { "</ol>\n" } else { "</ul>\n" });
            }
            Block::Table { header, rows, ids } => {
                let numeric = numeric_columns(header, rows);
                let long = long_columns(header, rows);
                // A wide table scrolls sideways inside its wrapper, which a keyboard has to be able to reach.
                let mut names: Vec<String> = Vec::new();
                for cell in header {
                    names.push(plain_text(cell));
                }
                let columns = names.join(", ");
                let mut label = format!("Table: {}", if heading.is_empty() { &columns } else { &heading });
                if labels.contains(&label) {
                    label = format!("{label} ({columns})");
                }
                labels.push(label.clone());
                out.push_str(&format!(
                    "<div class=\"table-wrap\" tabindex=\"0\" role=\"region\" aria-label=\"{}\"><table>\n<thead><tr>",
                    escape::html(&label)
                ));
                let mut column = 0;
                while column < header.len() {
                    out.push_str(if numeric[column] {
                        "<th scope=\"col\" class=\"num\">"
                    } else if long[column] {
                        "<th scope=\"col\" class=\"long\">"
                    } else {
                        "<th scope=\"col\">"
                    });
                    out.push_str(&inline_html(&header[column], links));
                    out.push_str("</th>");
                    column += 1;
                }
                out.push_str("</tr></thead>\n<tbody>\n");
                let mut index = 0;
                for row in rows {
                    if index < ids.len() {
                        out.push_str(&format!("<tr id=\"{}\">", escape::html(&ids[index])));
                    } else {
                        out.push_str("<tr>");
                    }
                    index += 1;
                    let mut column = 0;
                    while column < row.len() {
                        let right = column < numeric.len() && numeric[column];
                        let wraps = column < long.len() && long[column];
                        // The first cell says what its row is about, and is read out before the others.
                        out.push_str(if column == 0 { "<th scope=\"row\"" } else { "<td" });
                        out.push_str(if right {
                            " class=\"num\">"
                        } else if wraps {
                            " class=\"long\">"
                        } else {
                            ">"
                        });
                        // A narrow table wraps its cells after the first, and a wide one is scrolled.
                        out.push_str(&if column > 0 && row.len() <= 3 { cell_html(&row[column], links) } else { inline_html(&row[column], links) });
                        out.push_str(if column == 0 { "</th>" } else { "</td>" });
                        column += 1;
                    }
                    out.push_str("</tr>\n");
                }
                out.push_str("</tbody>\n</table></div>\n");
            }
            Block::Quote { kind, text } => {
                let label = alert_label(kind);
                if label.is_empty() {
                    out.push_str("<blockquote>");
                } else {
                    out.push_str(&format!("<aside class=\"alert alert-{}\">", escape::html(&escape::slug(kind))));
                    out.push_str(&format!("<p class=\"alert-title\">{label}</p>"));
                }
                for paragraph in text.split("\n\n") {
                    let joined = paragraph.replace('\n', " ");
                    if !joined.trim().is_empty() {
                        out.push_str("<p>");
                        out.push_str(&inline_html(joined.trim(), links));
                        out.push_str("</p>");
                    }
                }
                out.push_str(if label.is_empty() { "</blockquote>\n" } else { "</aside>\n" });
            }
            Block::Rule => out.push_str("<hr>\n"),
            Block::Html { html, markdown: _ } => {
                out.push_str(html);
                out.push('\n');
            }
        }
    }
    out
}

/// A table's cell as Markdown: on one line, with any `|` escaped.
fn markdown_cell(text: &str, links: &Links) -> String {
    inline_markdown(text, links).replace('\n', " ").replace('|', "\\|")
}

/// The blocks as Markdown, for a page's Markdown twin. Parsing the result gives the same blocks,
/// but for links, which are absolute, and generated markup, which is replaced by its Markdown.
pub fn to_markdown(blocks: &[Block], links: &Links) -> String {
    let mut out = String::new();
    for block in blocks {
        if !out.is_empty() {
            out.push('\n');
        }
        match block {
            Block::Heading { level, text, id: _ } => {
                let mut i = 0;
                while i < *level {
                    out.push('#');
                    i += 1;
                }
                out.push(' ');
                out.push_str(&inline_markdown(text, links));
                out.push('\n');
            }
            Block::Paragraph(text) => {
                out.push_str(&inline_markdown(text, links));
                out.push('\n');
            }
            Block::Code { lang, title, text } => {
                // The fence is longer than any run of backticks in the code.
                let mut longest = 0;
                let mut run = 0;
                for c in text.chars() {
                    if c == '`' {
                        run += 1;
                        if run > longest {
                            longest = run;
                        }
                    } else {
                        run = 0;
                    }
                }
                let mut fence = String::from("```");
                while fence.len() <= longest {
                    fence.push('`');
                }
                out.push_str(&fence);
                out.push_str(lang);
                if !title.is_empty() {
                    out.push_str(" title=");
                    out.push_str(title);
                }
                out.push('\n');
                out.push_str(text);
                if !text.ends_with('\n') {
                    out.push('\n');
                }
                out.push_str(&fence);
                out.push('\n');
            }
            Block::List { ordered, items } => {
                let mut number = 1;
                for item in items {
                    if *ordered {
                        out.push_str(&format!("{number}. "));
                    } else {
                        out.push_str("- ");
                    }
                    out.push_str(&inline_markdown(item, links).replace('\n', "\n  "));
                    out.push('\n');
                    number += 1;
                }
            }
            Block::Table { header, rows, ids: _ } => {
                let numeric = numeric_columns(header, rows);
                out.push('|');
                for cell in header {
                    out.push(' ');
                    out.push_str(&markdown_cell(cell, links));
                    out.push_str(" |");
                }
                out.push_str("\n|");
                let mut column = 0;
                while column < header.len() {
                    out.push_str(if numeric[column] { " ---: |" } else { " --- |" });
                    column += 1;
                }
                out.push('\n');
                for row in rows {
                    out.push('|');
                    for cell in row {
                        out.push(' ');
                        out.push_str(&markdown_cell(cell, links));
                        out.push_str(" |");
                    }
                    out.push('\n');
                }
            }
            Block::Quote { kind, text } => {
                if !kind.is_empty() {
                    out.push_str(&format!("> [!{}]\n", kind.to_ascii_uppercase()));
                }
                for line in inline_markdown(text, links).lines() {
                    if line.is_empty() {
                        out.push_str(">\n");
                    } else {
                        out.push_str("> ");
                        out.push_str(line);
                        out.push('\n');
                    }
                }
            }
            Block::Rule => out.push_str("---\n"),
            Block::Html { html: _, markdown } => {
                out.push_str(markdown);
                if !markdown.ends_with('\n') {
                    out.push('\n');
                }
            }
        }
    }
    out
}

/// The targets of every link in the blocks, for the build's check that each leads somewhere.
pub fn targets(blocks: &[Block]) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    for block in blocks {
        match block {
            Block::Heading { level: _, text, id: _ } => found.extend(inline_targets(text)),
            Block::Paragraph(text) => found.extend(inline_targets(text)),
            Block::List { ordered: _, items } => {
                for item in items {
                    found.extend(inline_targets(item));
                }
            }
            Block::Table { header, rows, ids: _ } => {
                for cell in header {
                    found.extend(inline_targets(cell));
                }
                for row in rows {
                    for cell in row {
                        found.extend(inline_targets(cell));
                    }
                }
            }
            Block::Quote { kind: _, text } => found.extend(inline_targets(text)),
            Block::Html { html: _, markdown } => found.extend(inline_targets(markdown)),
            Block::Code { lang: _, title: _, text: _ } => {}
            Block::Rule => {}
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn headings_get_unique_ids() {
        let blocks = parse("# One\n\n## Setup\n\ntext\n\n## Setup\n");
        assert_eq!(
            blocks,
            vec![
                Block::Heading { level: 1, text: "One".to_string(), id: "one".to_string() },
                Block::Heading { level: 2, text: "Setup".to_string(), id: "setup".to_string() },
                Block::Paragraph("text".to_string()),
                Block::Heading { level: 2, text: "Setup".to_string(), id: "setup-2".to_string() },
            ]
        );
    }

    #[test]
    fn paragraphs_join_lines_and_stop_at_blocks() {
        let blocks = parse("first line\nsecond line\n- item\n");
        assert_eq!(
            blocks,
            vec![
                Block::Paragraph("first line second line".to_string()),
                Block::List { ordered: false, items: vec!["item".to_string()] },
            ]
        );
    }

    #[test]
    fn fenced_code_keeps_its_text() {
        let blocks = parse("```rattle title=src/main.rs\nfn main() {\n    // # not a heading\n}\n```\nafter\n");
        assert_eq!(
            blocks,
            vec![
                Block::Code {
                    lang: "rattle".to_string(),
                    title: "src/main.rs".to_string(),
                    text: "fn main() {\n    // # not a heading\n}\n".to_string(),
                },
                Block::Paragraph("after".to_string()),
            ]
        );
    }

    #[test]
    fn lists_with_continuations() {
        let blocks = parse("1. one\n   more\n2. two\n\n- a\n- b\n");
        assert_eq!(
            blocks,
            vec![
                Block::List { ordered: true, items: vec!["one more".to_string(), "two".to_string()] },
                Block::List { ordered: false, items: vec!["a".to_string(), "b".to_string()] },
            ]
        );
    }

    #[test]
    fn tables() {
        let blocks = parse("| A | B |\n|---|:--|\n| 1 | `x|y` |\n| 2 |\n");
        assert_eq!(
            blocks,
            vec![table(
                vec!["A".to_string(), "B".to_string()],
                vec![
                    vec!["1".to_string(), "`x|y`".to_string()],
                    vec!["2".to_string(), String::new()],
                ],
            )]
        );
    }

    #[test]
    fn alerts_and_quotes() {
        let blocks = parse("> [!WARNING]\n> Careful.\n> Still careful.\n\n> plain quote\n");
        assert_eq!(
            blocks,
            vec![
                Block::Quote { kind: "warning".to_string(), text: "Careful.\nStill careful.".to_string() },
                Block::Quote { kind: String::new(), text: "plain quote".to_string() },
            ]
        );
    }

    fn links() -> Links {
        Links { root: String::from("../../"), base: String::from("https://example.org") }
    }

    fn html(text: &str) -> String {
        inline_html(text, &Links::at_root("https://example.org"))
    }

    #[test]
    fn inline_markup() {
        assert_eq!(html("a **b** *c* `d<e>`"), "a <strong>b</strong> <em>c</em> <code>d&lt;e&gt;</code>");
        assert_eq!(html("2 * 3 * 4"), "2 * 3 * 4");
        assert_eq!(html("snake_case_name"), "snake_case_name");
        assert_eq!(html("\\*not em\\*"), "*not em*");
        assert_eq!(html("``a ` b``"), "<code>a ` b</code>");
    }

    #[test]
    fn links_are_checked() {
        assert_eq!(
            html("[docs](https://example.org/a_(b))"),
            "<a href=\"https://example.org/a_(b)\" rel=\"noopener noreferrer\">docs</a>"
        );
        assert_eq!(html("[bad](javascript:alert(1))"), "bad");
        assert_eq!(html("<https://example.org>"), "<a href=\"https://example.org\" rel=\"noopener noreferrer\">https://example.org</a>");
        assert_eq!(html("[not a link]"), "[not a link]");
    }

    #[test]
    fn links_to_the_site_are_relative_in_html_and_absolute_in_markdown() {
        // From the root, the home page is `./` and other pages are named from here.
        assert_eq!(html("[home](/)"), "<a href=\"./\">home</a>");
        assert_eq!(html("[top](/#top)"), "<a href=\"./#top\">top</a>");
        assert_eq!(html("[a](/answers/a/)"), "<a href=\"answers/a/\">a</a>");
        // Two folders down, each starts with `../../`.
        assert_eq!(inline_html("[home](/)", &links()), "<a href=\"../../\">home</a>");
        assert_eq!(inline_html("[a](/answers/a/#part)", &links()), "<a href=\"../../answers/a/#part\">a</a>");
        assert_eq!(inline_html("[file](/data/rates.csv)", &links()), "<a href=\"../../data/rates.csv\">file</a>");
        // A link within the page, to another site or to a wallet is left as it is.
        assert_eq!(inline_html("[part](#part)", &links()), "<a href=\"#part\">part</a>");
        assert_eq!(inline_html("[pay](bitcoin:bc1qexample)", &links()), "<a href=\"bitcoin:bc1qexample\">pay</a>");
        // A protocol-relative address is another site's, and isn't treated as a path of this one.
        assert!(!is_site_path("//evil.example/x"));
        assert_eq!(links().absolute("/answers/a/"), "https://example.org/answers/a/");
        assert_eq!(links().absolute("https://other.example/"), "https://other.example/");
        assert_eq!(
            inline_markdown("See [the **table**](/answers/a/) and [docs](https://other.example/x), not [this](javascript:x).", &links()),
            "See [the **table**](https://example.org/answers/a/) and [docs](https://other.example/x), not this."
        );
        assert_eq!(inline_markdown("`code *kept*` \\*kept\\* <https://a.example/>", &links()), "`code *kept*` \\*kept\\* <https://a.example/>");
        assert_eq!(
            inline_targets("[a](/x/) `[no](/code/)` <https://b.example/> [c](#frag) [bad](javascript:x)"),
            vec![String::from("/x/"), String::from("https://b.example/"), String::from("#frag")]
        );
    }

    #[test]
    fn raw_html_is_escaped() {
        assert_eq!(html("<script>alert(1)</script>"), "&lt;script&gt;alert(1)&lt;/script&gt;");
        let page = to_html(&parse("<img src=x onerror=alert(1)>\n"), &links());
        assert_eq!(page, "<p>&lt;img src=x onerror=alert(1)&gt;</p>\n");
    }

    #[test]
    fn plain_text_strips_markup() {
        assert_eq!(plain_text("Use **`#[total]`** in [the guide](/guide/)"), "Use #[total] in the guide");
    }

    #[test]
    fn renders_blocks() {
        let page = to_html(&parse("## Title `x`\n\n| A | B |\n|---|---|\n| 1 | x |\n| $2,000.50 | |\n\n---\n"), &links());
        assert_eq!(
            page,
            "<h2 id=\"title-x\">Title <code>x</code> <a class=\"anchor\" href=\"#title-x\" aria-label=\"Link to this section\">#</a></h2>\n\
<div class=\"table-wrap\" tabindex=\"0\" role=\"region\" aria-label=\"Table: Title x\"><table>\n<thead><tr><th scope=\"col\" class=\"num\">A</th><th scope=\"col\">B</th></tr></thead>\n<tbody>\n\
<tr><th scope=\"row\" class=\"num\">1</th><td>x</td></tr>\n<tr><th scope=\"row\" class=\"num\">$2,000.50</th><td></td></tr>\n</tbody>\n</table></div>\n<hr>\n"
        );
    }

    #[test]
    fn tables_are_called_by_their_headings() {
        let table = "| A | B |\n|---|---|\n| 1 | x |\n\n";
        let page = to_html(&parse(&format!("{table}## First & last\n\n{table}| C |\n|---|\n| 1 |\n\n## Second\n\n{table}")), &links());
        let mut labels: Vec<&str> = Vec::new();
        for part in page.split("aria-label=\"Table: ").skip(1) {
            labels.push(part.split('"').next().unwrap());
        }
        // Before any heading a table has its columns' names. The second one under a heading has both.
        assert_eq!(labels, vec!["A, B", "First &amp; last", "First &amp; last (C)", "Second"]);
    }

    #[test]
    fn a_cell_that_wraps_keeps_its_dates_whole() {
        let links = links();
        assert_eq!(cell_html("Thu 24 Dec 2026", &links), "<span class=\"nb\">Thu 24 Dec 2026</span>");
        assert_eq!(
            cell_html("Thu 24 Dec 2026 or Tue 29 Dec 2026", &links),
            "<span class=\"nb\">Thu 24 Dec 2026</span> or <span class=\"nb\">Tue 29 Dec 2026</span>"
        );
        assert_eq!(
            cell_html("Thu 24 Dec 2026 (maybe Tue 29 Dec 2026)", &links),
            "<span class=\"nb\">Thu 24 Dec 2026</span> (maybe <span class=\"nb\">Tue 29 Dec 2026)</span>"
        );
        assert_eq!(cell_html("Picnic Day (NT)", &links), "Picnic Day (NT)");
        assert_eq!(cell_html("24 Dec?, 25 Dec", &links), "<span class=\"nb\">24 Dec?,</span> <span class=\"nb\">25 Dec</span>");
        // One word needs nothing, a sentence may break anywhere, and a cell with markup in it is left alone.
        assert_eq!(cell_html("No", &links), "No");
        assert_eq!(cell_html("", &links), "");
        assert_eq!(cell_html("Monday, 11 days after payday", &links), "Monday, 11 days after payday");
        assert_eq!(cell_html("7 business days, as usual", &links), "7 business days, as usual");
        assert_eq!(cell_html("7 business days", &links), "7 business days");
        assert_eq!(cell_html("January, May", &links), "January, May");
        assert_eq!(cell_html("The same day, because its own 7 end sooner", &links), "The same day, because its own 7 end sooner");
        assert_eq!(cell_html("A & B", &links), "A &amp; B");
        assert_eq!(cell_html("**Mon 1 Mar**", &links), "<strong>Mon 1 Mar</strong>");
    }

    #[test]
    fn numeric_cells() {
        for cell in ["12", "$1,234.50", "-3", "45%", "**30**", "6.8", "\u{2212}5", "1 000"] {
            assert!(is_numeric_cell(cell), "{cell}");
        }
        for cell in ["", "n/a", "14 kWh", "1 July 2027", "$", "x1", "2026-27", "10\u{2013}20", "3-5"] {
            assert!(!is_numeric_cell(cell), "{cell}");
        }
    }

    #[test]
    fn generated_blocks_render_as_given() {
        let blocks = vec![
            Block::Paragraph(String::from("Before.")),
            Block::Html { html: String::from("<svg role=\"img\"></svg>"), markdown: String::from("`bc1qexample`") },
        ];
        assert_eq!(to_html(&blocks, &links()), "<p>Before.</p>\n<svg role=\"img\"></svg>\n");
        assert_eq!(to_markdown(&blocks, &links()), "Before.\n\n`bc1qexample`\n");
    }

    #[test]
    fn markdown_round_trips() {
        let source = "# Title with `code`\n\nA paragraph with **bold**, *em*, [a link](https://example.org/x) and <https://example.org/>.\n\n\
```rattle title=src/main.rs\nfn main() {\n    let fence = \"```\";\n}\n```\n\n\
1. one\n2. two\n\n- a\n- b `x|y`\n\n\
| Size | Rebate | Note |\n|---|---|---|\n| 10 | $3,720 | `a|b` \\| c |\n| 13.5 | $5,022 | |\n\n\
> [!WARNING]\n> Careful.\n> Still careful.\n\n> plain quote\n>\n> second paragraph\n\n---\n\n## Last\n";
        let blocks = parse(source);
        let written = to_markdown(&blocks, &Links::at_root("https://example.org"));
        assert_eq!(parse(&written), blocks, "{written}");
        // Writing it again changes nothing.
        assert_eq!(to_markdown(&parse(&written), &Links::at_root("https://example.org")), written);
        assert!(written.contains("| Size | Rebate | Note |\n| ---: | ---: | --- |\n"), "{written}");
        assert!(written.contains("````rattle title=src/main.rs\n"), "{written}");
    }

    #[test]
    fn long_cells_may_wrap_and_short_ones_stay_whole() {
        let blocks = parse("| Day | Why |\n| --- | --- |\n| Fri 15 Jan 2027 | Tuesday 26 January is Australia Day, so the count skips it |\n| Mon 18 Jan 2027 | |\n");
        let html = to_html(&blocks, &Links::at_root(""));
        assert!(html.contains("<th scope=\"col\">Day</th><th scope=\"col\" class=\"long\">Why</th>"), "{html}");
        assert!(html.contains("<tr><th scope=\"row\">Fri 15 Jan 2027</th><td class=\"long\">Tuesday 26 January"), "{html}");
        assert!(html.contains("<tr><th scope=\"row\">Mon 18 Jan 2027</th><td class=\"long\"></td></tr>"), "{html}");
    }

    #[test]
    fn finds_and_replaces_directives() {
        let text = "Pay {{due 2027-01-15 nsw}} by `{{not this}}` or {{later}}é {{ spaced   out }}";
        let found = directives(text).unwrap();
        assert_eq!(found.len(), 3);
        assert_eq!(found[0].name, "due");
        assert_eq!(found[0].arguments, vec![String::from("2027-01-15"), String::from("nsw")]);
        assert_eq!((found[0].start, found[0].end), (4, 26));
        assert_eq!(found[1].name, "later");
        assert!(found[1].arguments.is_empty());
        assert_eq!(found[2].name, "spaced");
        assert_eq!(found[2].arguments, vec![String::from("out")]);
        assert_eq!(
            replace_directives(text, &found, &[Some(String::from("27 January")), None, Some(String::from("X"))]),
            "Pay 27 January by `{{not this}}` or {{later}}é X"
        );
        assert!(directives("no directives, {single} braces").unwrap().is_empty());
        assert!(directives("an {{open one").is_err());
        assert!(directives("an {{open\none}}").is_err());
        assert!(directives("empty {{ }}").is_err());
    }

    #[test]
    fn finds_every_link_target() {
        let blocks = parse("# T [h](/h/)\n\nP [p](/p/)\n\n- [l](/l/)\n\n| [th](/th/) |\n|---|\n| [td](/td/) |\n\n> [q](/q/)\n\n```\n[code](/code/)\n```\n");
        assert_eq!(
            targets(&blocks),
            vec![String::from("/h/"), String::from("/p/"), String::from("/l/"), String::from("/th/"), String::from("/td/"), String::from("/q/")]
        );
    }
}

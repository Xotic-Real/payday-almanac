//! A page: its settings from the front matter, its place in the site, and its text.

use crate::config;
use crate::date::Date;
use crate::escape;
use crate::site;
use crate::sources;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Kind {
    /// The site's front page.
    Home,
    /// A page that lists others, such as a section's.
    Index,
    /// A page that answers one question.
    Answer,
    /// A page about the site itself, such as its terms.
    Plain,
    /// The page that a host shows for an address that isn't there.
    NotFound,
}

/// A source that a page cites.
#[derive(Debug, Clone, PartialEq)]
pub struct Cited {
    pub title: String,
    pub target: String,
    /// Whether the site keeps a record of reading it. One that is recorded and has no day wasn't read.
    pub recorded: bool,
    /// The day that it was read.
    pub read: Option<Date>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Page {
    /// The file under `pages/`, as in `tables/first.md`.
    pub file: String,
    /// The path from the site's root, as in `/tables/first/`.
    pub url: String,
    /// The file that is written, as in `tables/first/index.html`.
    pub out: String,
    /// The first folder of the path, or nothing for a page at the root.
    pub section: String,
    pub kind: Kind,
    pub title: String,
    /// A shorter title, for lists and the trail of links at the top.
    pub short_title: String,
    pub description: String,
    /// The answer in a sentence or two, which is shown before anything else.
    pub answer: String,
    pub updated: Option<Date>,
    /// When the page's facts were last compared with its sources.
    pub checked: Option<Date>,
    /// What a reader should know about that reading, shown under the page's sources.
    pub source_note: String,
    /// What the page's facts apply to, such as a period or a place.
    pub applies: String,
    pub order: u32,
    pub noindex: bool,
    /// The page said `when: support`: it is built only while the site has a way to pay.
    pub needs_support: bool,
    /// The page said `updated: auto`: the build gives it the day that its last change was accepted.
    pub auto: bool,
    pub sources: Vec<Cited>,
    /// The keys of the sources that the page cites from the site's record. The build looks each one up
    /// and adds it to `sources`.
    pub source_keys: Vec<String>,
    pub related: Vec<String>,
    /// Notes of wording that hasn't been compared with its source yet. A page with any is held back as
    /// if a source were unread, and a preview shows the notes above the page.
    pub unchecked: Vec<String>,
    pub body: String,
}

const KEYS: [&str; 15] = [
    "title", "short_title", "description", "answer", "updated", "checked", "applies", "kind", "order", "noindex", "source", "related", "draft", "when", "unchecked",
];

/// The shortest and longest description that a page may have. Search results cut one near 160 characters,
/// and one much shorter than a sentence says nothing.
pub const DESCRIPTION_MIN: usize = 50;
pub const DESCRIPTION_MAX: usize = 200;

/// Where a page's file puts it: its path in the site and the file to write.
pub fn place(file: &str) -> Result<(String, String), String> {
    let stem = match file.strip_suffix(".md") {
        Some(stem) => stem,
        None => return Err(format!("{file} isn't a .md file")),
    };
    for part in stem.split('/') {
        if part.is_empty() || escape::slug(part) != part {
            return Err(format!("{file}: '{part}' should be lowercase letters, digits and dashes, as it becomes part of an address"));
        }
    }
    if stem == "404" {
        return Ok((String::from("/404.html"), String::from("404.html")));
    }
    if stem == "index" {
        return Ok((String::from("/"), String::from("index.html")));
    }
    if let Some(folder) = stem.strip_suffix("/index") {
        return Ok((format!("/{folder}/"), format!("{folder}/index.html")));
    }
    Ok((format!("/{stem}/"), format!("{stem}/index.html")))
}

fn date(entries: &[config::Entry], key: &str) -> Result<Option<Date>, String> {
    match config::get(entries, key)? {
        Some(text) => match Date::parse(&text) {
            Some(date) => Ok(Some(date)),
            None => Err(format!("'{key}: {text}' should be a date such as 2026-12-23")),
        },
        None => Ok(None),
    }
}

fn yes(entries: &[config::Entry], key: &str) -> Result<bool, String> {
    match config::get(entries, key)? {
        Some(text) => {
            if text == "yes" {
                Ok(true)
            } else if text == "no" {
                Ok(false)
            } else {
                Err(format!("'{key}: {text}' should be yes or no"))
            }
        }
        None => Ok(false),
    }
}

impl Page {
    /// Whether the page has a part that names its sources, or says when they were read.
    pub fn has_sources(&self) -> bool {
        !self.sources.is_empty() || !self.source_note.is_empty()
    }

    /// Reads a page. It gives `None` for a draft, which isn't built.
    pub fn parse(file: &str, text: &str) -> Result<Option<Page>, String> {
        match Page::parse_inner(file, text) {
            Ok(page) => Ok(page),
            Err(why) => Err(format!("{file}: {why}")),
        }
    }

    fn parse_inner(file: &str, text: &str) -> Result<Option<Page>, String> {
        let (url, out) = place(file)?;
        let (entries, body) = config::front_matter(text)?;
        config::only(&entries, &KEYS)?;
        if yes(&entries, "draft")? {
            return Ok(None);
        }

        let section = match file.split_once('/') {
            Some((first, _)) => String::from(first),
            None => String::new(),
        };
        let default_kind = if url == "/" {
            Kind::Home
        } else if url == "/404.html" {
            Kind::NotFound
        } else if file.ends_with("/index.md") {
            Kind::Index
        } else if section.is_empty() {
            Kind::Plain
        } else {
            Kind::Answer
        };
        let kind = match config::get(&entries, "kind")? {
            Some(text) => {
                if text == "home" {
                    Kind::Home
                } else if text == "index" {
                    Kind::Index
                } else if text == "answer" {
                    Kind::Answer
                } else if text == "plain" {
                    Kind::Plain
                } else {
                    return Err(format!("'kind: {text}' should be home, index, answer or plain"));
                }
            }
            None => default_kind,
        };

        let title = config::required(&entries, "title")?;
        let short_title = match config::get(&entries, "short_title")? {
            Some(short) => short,
            None => title.clone(),
        };
        let description = config::required(&entries, "description")?;
        let length = description.chars().count();
        if length < DESCRIPTION_MIN || length > DESCRIPTION_MAX {
            return Err(format!("the description has {length} characters, and should have {DESCRIPTION_MIN} to {DESCRIPTION_MAX}"));
        }
        let noindex = yes(&entries, "noindex")? || kind == Kind::NotFound;
        let needs_support = match config::get(&entries, "when")? {
            Some(text) if text == "support" => true,
            Some(text) => return Err(format!("'when: {text}' should be 'when: support', for a page that is built only while the site has a way to pay")),
            None => false,
        };
        let auto = match config::get(&entries, "updated")? {
            Some(text) => text == "auto",
            None => false,
        };
        let updated = if auto { None } else { date(&entries, "updated")? };
        if updated.is_none() && !auto && !noindex {
            return Err(String::from("'updated' is missing: give the date of the last change that a reader would notice, or 'auto'"));
        }
        let checked = date(&entries, "checked")?;
        let order = match config::get(&entries, "order")? {
            Some(text) => match text.parse::<u32>() {
                Ok(order) => order,
                Err(_) => return Err(format!("'order: {text}' should be a whole number")),
            },
            None => 1000,
        };

        let mut sources: Vec<Cited> = Vec::new();
        let mut source_keys: Vec<String> = Vec::new();
        for value in config::all(&entries, "source") {
            if sources::is_key(&value) {
                source_keys.push(value);
                continue;
            }
            let (title, target) = match site::pair(&value) {
                Some(parts) => parts,
                None => return Err(format!("'source: {value}' should be a key of the record of sources, or 'source: Title | https://address'")),
            };
            if !(target.starts_with("https://") && escape::is_safe_url(&target)) || target.contains(' ') {
                return Err(format!("the source '{target}' should be an https address"));
            }
            sources.push(Cited { title, target, recorded: false, read: None });
        }
        let unchecked = config::all(&entries, "unchecked");
        for note in &unchecked {
            if note.trim().is_empty() {
                return Err(String::from("'unchecked' should say what on the page hasn't been compared with its source"));
            }
        }
        let related = config::all(&entries, "related");
        for target in &related {
            if !target.starts_with('/') || target.starts_with("//") {
                return Err(format!("'related: {target}' should be a path of this site, such as /tables/first/"));
            }
        }

        Ok(Some(Page {
            file: String::from(file),
            url,
            out,
            section,
            kind,
            title,
            short_title,
            description,
            answer: match config::get(&entries, "answer")? {
                Some(answer) => answer,
                None => String::new(),
            },
            updated,
            checked,
            source_note: String::new(),
            applies: match config::get(&entries, "applies")? {
                Some(applies) => applies,
                None => String::new(),
            },
            order,
            noindex,
            needs_support,
            auto,
            sources,
            source_keys,
            related,
            unchecked,
            body,
        }))
    }

    /// What goes before a path of the site to make a link from this page, as `../../` does.
    /// The page for a missing address is shown at any depth, so its links are whole addresses.
    pub fn root(&self, base_url: &str) -> String {
        if self.kind == Kind::NotFound {
            return format!("{base_url}/");
        }
        let mut root = String::new();
        let mut slashes = 0;
        for c in self.out.chars() {
            if c == '/' {
                slashes += 1;
            }
        }
        let mut i = 0;
        while i < slashes {
            root.push_str("../");
            i += 1;
        }
        root
    }

    /// The path of the page's Markdown twin, which is beside it: `index.md` next to `index.html`,
    /// one of the two places that the llms.txt proposal gives for a page whose address ends in `/`.
    pub fn twin_url(&self) -> String {
        if self.kind == Kind::NotFound {
            return String::new();
        }
        format!("{}index.md", self.url)
    }

    /// The file that the twin is written to.
    pub fn twin_out(&self) -> String {
        match self.out.strip_suffix(".html") {
            Some(stem) => format!("{stem}.md"),
            None => format!("{}.md", self.out),
        }
    }
}

/// Orders pages for a list: by `order`, then by title, then by path, so that it never depends on the file system.
pub fn sort(pages: &mut Vec<Page>) {
    let mut i = 1;
    while i < pages.len() {
        let mut j = i;
        while j > 0 && comes_before(&pages[j], &pages[j - 1]) {
            pages.swap(j - 1, j);
            j -= 1;
        }
        i += 1;
    }
}

fn comes_before(a: &Page, b: &Page) -> bool {
    if a.order != b.order {
        return a.order < b.order;
    }
    let left = a.short_title.to_lowercase();
    let right = b.short_title.to_lowercase();
    if left != right {
        return left.as_bytes() < right.as_bytes();
    }
    a.url.as_bytes() < b.url.as_bytes()
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEAD: &str = "---\ntitle: How big is the rebate?\ndescription: A description that is long enough to say something useful about the page.\nupdated: 2026-12-23\n";

    #[test]
    fn places() {
        assert_eq!(place("index.md").unwrap(), (String::from("/"), String::from("index.html")));
        assert_eq!(place("about.md").unwrap(), (String::from("/about/"), String::from("about/index.html")));
        assert_eq!(place("tables/index.md").unwrap(), (String::from("/tables/"), String::from("tables/index.html")));
        assert_eq!(place("tables/first-one.md").unwrap(), (String::from("/tables/first-one/"), String::from("tables/first-one/index.html")));
        assert_eq!(place("404.md").unwrap(), (String::from("/404.html"), String::from("404.html")));
        assert!(place("Tables/First.md").is_err());
        assert!(place("a b.md").is_err());
        assert!(place("notes.txt").is_err());
        assert!(place("a//b.md").is_err());
        assert!(place("../x.md").is_err());
    }

    #[test]
    fn reads_front_matter() {
        let text = format!(
            "{HEAD}answer: About **$3,000**.\nchecked: 2026-12-20\napplies: Installed in 2026\norder: 2\nsource: The regulator | https://example.org/rules\nrelated: /tables/second/\n---\nBody text.\n"
        );
        let page = Page::parse("tables/first.md", &text).unwrap().unwrap();
        assert_eq!(page.url, "/tables/first/");
        assert_eq!(page.section, "tables");
        assert_eq!(page.kind, Kind::Answer);
        assert_eq!(page.short_title, "How big is the rebate?");
        assert_eq!(page.answer, "About **$3,000**.");
        assert_eq!(page.updated.unwrap().iso(), "2026-12-23");
        assert_eq!(page.checked.unwrap().iso(), "2026-12-20");
        assert_eq!(page.order, 2);
        assert_eq!(page.sources[0].target, "https://example.org/rules");
        assert_eq!(page.related, vec![String::from("/tables/second/")]);
        assert_eq!(page.body, "Body text.\n");
        assert_eq!(page.root("https://example.org"), "../../");
        assert_eq!(page.twin_url(), "/tables/first/index.md");
        assert_eq!(page.twin_out(), "tables/first/index.md");
    }

    #[test]
    fn kinds_and_roots() {
        let text = format!("{HEAD}---\n");
        let home = Page::parse("index.md", &text).unwrap().unwrap();
        assert_eq!(home.kind, Kind::Home);
        assert_eq!(home.root("https://example.org"), "");
        assert_eq!(home.twin_url(), "/index.md");
        assert_eq!(Page::parse("tables/index.md", &text).unwrap().unwrap().kind, Kind::Index);
        assert_eq!(Page::parse("about.md", &text).unwrap().unwrap().kind, Kind::Plain);
        let missing = Page::parse("404.md", &text).unwrap().unwrap();
        assert_eq!(missing.kind, Kind::NotFound);
        assert!(missing.noindex);
        assert_eq!(missing.root("https://example.org"), "https://example.org/");
        assert_eq!(missing.twin_url(), "");
    }

    #[test]
    fn a_page_can_say_that_its_wording_is_unchecked() {
        let text = format!("{HEAD}unchecked: the conditions for the longer count\nunchecked: the example\n---\nBody.\n");
        let page = Page::parse("a.md", &text).unwrap().unwrap();
        assert_eq!(page.unchecked, vec![String::from("the conditions for the longer count"), String::from("the example")]);
        assert!(Page::parse("a.md", &format!("{HEAD}---\nBody.\n")).unwrap().unwrap().unchecked.is_empty());
    }

    #[test]
    fn refuses_mistakes_and_skips_drafts() {
        let draft = format!("{HEAD}draft: yes\n---\n");
        assert_eq!(Page::parse("a.md", &draft).unwrap(), None);
        let cases = [
            ("updated: 2026-12-23", "updated: 2026-02-30"),
            ("updated: 2026-12-23\n", ""),
            ("title: How big is the rebate?", "title:"),
            ("description: A description that is long enough to say something useful about the page.", "description: Too short."),
            ("updated: 2026-12-23", "updated: 2026-12-23\nsource: No address"),
            ("updated: 2026-12-23", "updated: 2026-12-23\nsource: Bad | http://example.org/"),
            ("updated: 2026-12-23", "updated: 2026-12-23\nrelated: https://elsewhere.example/"),
            ("updated: 2026-12-23", "updated: 2026-12-23\norder: first"),
            ("updated: 2026-12-23", "updated: 2026-12-23\nkind: essay"),
            ("updated: 2026-12-23", "updated: 2026-12-23\nnoindex: maybe"),
            ("updated: 2026-12-23", "updated: 2026-12-23\nupdatd: 2026-12-24"),
        ];
        for (from, to) in cases {
            let text = format!("{}---\n", HEAD.replace(from, to));
            let error = Page::parse("tables/a.md", &text).unwrap_err();
            assert!(error.starts_with("tables/a.md: "), "{error}");
        }
    }

    #[test]
    fn sorts_by_order_then_title() {
        let mut pages: Vec<Page> = Vec::new();
        for (file, title, order) in [("s/c.md", "Beta", 1000), ("s/a.md", "alpha", 1000), ("s/b.md", "Zed", 1), ("s/d.md", "alpha", 1000)] {
            let text = format!("{}order: {order}\n---\n", HEAD.replace("How big is the rebate?", title));
            pages.push(Page::parse(file, &text).unwrap().unwrap());
        }
        sort(&mut pages);
        let mut files: Vec<&str> = Vec::new();
        for page in &pages {
            files.push(&page.file);
        }
        assert_eq!(files, vec!["s/b.md", "s/a.md", "s/d.md", "s/c.md"]);
    }
}

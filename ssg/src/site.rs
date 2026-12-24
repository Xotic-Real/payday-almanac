//! The site's own settings, read from `site.conf` and checked before anything is built.

use crate::address;
use crate::config;
use crate::escape;
use crate::files;
use crate::sources::Manifest;

#[derive(Debug, Clone, PartialEq)]
pub struct Section {
    pub slug: String,
    pub title: String,
    pub blurb: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Link {
    pub title: String,
    pub target: String,
}

/// A way to pay that takes no account: an address of some kind of money, which the build has checked.
#[derive(Debug, Clone, PartialEq)]
pub struct Tip {
    pub kind: String,
    pub checked: address::Checked,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Site {
    pub name: String,
    pub tagline: String,
    pub description: String,
    /// The address that the site is served at, with no slash at its end.
    pub base_url: String,
    /// The address that canonical links name. It differs from `base_url` only for a mirror.
    pub canonical_base: String,
    pub language: String,
    pub publisher: String,
    pub source_url: String,
    pub licence: Option<Link>,
    pub nav: Vec<Link>,
    pub footer: Vec<String>,
    pub sections: Vec<Section>,
    pub tips: Vec<Tip>,
    /// Links to a checkout that someone else runs, such as a pay-what-you-want download.
    pub shops: Vec<Link>,
    pub indexnow: String,
    pub content_signal: String,
    /// A line shown at the top of every page, such as a warning that the site is a draft. Usually empty.
    pub notice: String,
    /// A draft asks search engines not to list any of its pages.
    pub draft: bool,
    /// What the site says of itself in place of its tagline and description while a page is held back
    /// for an unread source, so that it doesn't promise what it hasn't published. Empty to say the same.
    pub tagline_held: String,
    pub description_held: String,
    /// A line for the foot of every page, shown only while the site has a way to pay.
    pub footer_support: String,
    /// Who read the site's sources and how far that reading was checked, said under the sources of a page.
    pub source_note: String,
    /// The record of what the site's facts were read from. It is kept in a file of its own, `sources.csv`.
    pub sources: Manifest,
    /// A preview shows the pages that wait for a source to be read. It is a draft too, and is never
    /// what is published.
    pub preview: bool,
}

const KEYS: [&str; 22] = [
    "name", "tagline", "description", "base_url", "canonical_base", "language", "publisher", "source_url", "licence", "nav", "footer",
    "section", "tip", "shop", "indexnow", "content_signal", "notice", "draft", "tagline_held", "description_held", "footer_support",
    "source_note",
];

/// Whether an address is one that a site can be served at: `https://host/path` with no slash at its end,
/// and nothing that would need escaping in a URL. `http://localhost` is allowed, for a preview.
pub fn is_base_url(url: &str) -> bool {
    let rest = if let Some(rest) = url.strip_prefix("https://") {
        rest
    } else if let Some(after) = url.strip_prefix("http://localhost") {
        if !(after.is_empty() || after.starts_with(':') || after.starts_with('/')) {
            return false;
        }
        &url[7..]
    } else {
        return false;
    };
    if rest.is_empty() || rest.ends_with('/') || rest.starts_with('/') {
        return false;
    }
    for c in rest.chars() {
        let fine = c.is_ascii_lowercase() || c.is_ascii_digit() || c == '.' || c == '-' || c == '/' || c == ':' || c == '_';
        if !fine {
            return false;
        }
    }
    !rest.contains("//")
}

/// The repository that GitHub serves a site from, which the site's address names: `https://name.github.io` is
/// `name.github.io` of the account `name`, and `https://name.github.io/shop` is that account's `shop`.
pub fn github_repository(base: &str) -> Option<String> {
    let rest = base.strip_prefix("https://")?;
    let (host, path) = match rest.split_once('/') {
        Some(parts) => parts,
        None => (rest, ""),
    };
    let owner = host.strip_suffix(".github.io")?;
    if owner.is_empty() || owner.contains('.') || path.contains('/') {
        return None;
    }
    let repository = if path.is_empty() { host } else { path };
    Some(format!("https://github.com/{owner}/{repository}"))
}

/// The two parts of `left | right`, trimmed.
pub fn pair(value: &str) -> Option<(String, String)> {
    let (left, right) = value.split_once('|')?;
    let left = left.trim();
    let right = right.trim();
    if left.is_empty() || right.is_empty() {
        return None;
    }
    Some((String::from(left), String::from(right)))
}

fn is_slug(text: &str) -> bool {
    !text.is_empty() && escape::slug(text) == text
}

/// Whether a link from the site's settings may be shown: a page of this site, or an address on the web.
fn is_link_target(target: &str) -> bool {
    (target.starts_with('/') && !target.starts_with("//") && !target.contains(' ')) || (target.starts_with("https://") && escape::is_safe_url(target))
}

fn link(value: &str, key: &str) -> Result<Link, String> {
    let (title, target) = match pair(value) {
        Some(parts) => parts,
        None => return Err(format!("'{key}: {value}' should be '{key}: Title | /path/ or https://address'")),
    };
    if !is_link_target(&target) {
        return Err(format!("'{key}: {value}' links to '{target}', which is neither a path of this site nor an https address"));
    }
    Ok(Link { title, target })
}

impl Site {
    /// Where the site's source is kept, or nothing: the address in the settings, or else the repository that
    /// GitHub serves the site from. So a copy of the site under another account leads to its own source.
    pub fn source(&self) -> String {
        if !self.source_url.is_empty() {
            return self.source_url.clone();
        }
        match github_repository(&self.canonical_base) {
            Some(address) => address,
            None => String::new(),
        }
    }

    pub fn parse(text: &str) -> Result<Site, String> {
        let entries = config::parse(text, 1)?;
        config::only(&entries, &KEYS)?;

        let base_url = config::required(&entries, "base_url")?;
        if !is_base_url(&base_url) {
            return Err(format!("base_url '{base_url}' should look like https://example.org, with no slash at its end"));
        }
        let canonical_base = match config::get(&entries, "canonical_base")? {
            Some(url) => url,
            None => base_url.clone(),
        };
        if !is_base_url(&canonical_base) {
            return Err(format!("canonical_base '{canonical_base}' should look like https://example.org, with no slash at its end"));
        }

        let mut sections: Vec<Section> = Vec::new();
        for value in config::all(&entries, "section") {
            let mut parts: Vec<String> = Vec::new();
            for part in value.split('|') {
                parts.push(String::from(part.trim()));
            }
            if parts.len() != 3 || parts[1].is_empty() || !is_slug(&parts[0]) {
                return Err(format!("'section: {value}' should be 'section: slug | Title | One line about it'"));
            }
            let mut i = 0;
            while i < sections.len() {
                if sections[i].slug == parts[0] {
                    return Err(format!("the section '{}' is listed twice", parts[0]));
                }
                i += 1;
            }
            sections.push(Section { slug: parts[0].clone(), title: parts[1].clone(), blurb: parts[2].clone() });
        }

        let mut nav: Vec<Link> = Vec::new();
        for value in config::all(&entries, "nav") {
            nav.push(link(&value, "nav")?);
        }
        let mut shops: Vec<Link> = Vec::new();
        for value in config::all(&entries, "shop") {
            let shop = link(&value, "shop")?;
            if !shop.target.starts_with("https://") {
                return Err(format!("the shop '{}' should be an https address", shop.target));
            }
            shops.push(shop);
        }
        let licence = match config::get(&entries, "licence")? {
            Some(value) => Some(link(&value, "licence")?),
            None => None,
        };

        let mut tips: Vec<Tip> = Vec::new();
        for value in config::all(&entries, "tip") {
            add_tip(&mut tips, &value)?;
        }

        let source_url = match config::get(&entries, "source_url")? {
            Some(url) => url,
            None => String::new(),
        };
        if !source_url.is_empty() && !(source_url.starts_with("https://") && escape::is_safe_url(&source_url)) {
            return Err(format!("source_url '{source_url}' should be an https address"));
        }

        let indexnow = match config::get(&entries, "indexnow")? {
            Some(key) => key,
            None => String::new(),
        };
        // IndexNow takes a key of 8 to 128 letters, digits and dashes, which is also a file's name here.
        if !indexnow.is_empty() && (indexnow.len() < 8 || indexnow.len() > 128 || !files::is_plain(&indexnow) || indexnow.contains('.') || indexnow.contains('_')) {
            return Err(String::from("indexnow should be a key of 8 to 128 letters, digits and dashes"));
        }

        let content_signal = match config::get(&entries, "content_signal")? {
            Some(value) => value,
            None => String::new(),
        };
        for c in content_signal.chars() {
            if !(c.is_ascii_lowercase() || c == '-' || c == '=' || c == ',' || c == ' ') {
                return Err(String::from("content_signal should look like 'search=yes, ai-input=yes, ai-train=no'"));
            }
        }

        let notice = match config::get(&entries, "notice")? {
            Some(notice) => notice,
            None => String::new(),
        };
        let draft = match config::get(&entries, "draft")? {
            Some(value) => {
                if value == "yes" {
                    true
                } else if value == "no" {
                    false
                } else {
                    return Err(format!("draft should be yes or no, not '{value}'"));
                }
            }
            None => false,
        };

        let name = config::required(&entries, "name")?;
        let publisher = match config::get(&entries, "publisher")? {
            Some(publisher) => publisher,
            None => name.clone(),
        };
        let language = match config::get(&entries, "language")? {
            Some(language) => language,
            None => String::from("en"),
        };
        for c in language.chars() {
            if !(c.is_ascii_alphanumeric() || c == '-') {
                return Err(format!("language '{language}' should be a tag such as en-AU"));
            }
        }

        Ok(Site {
            name,
            tagline: config::required(&entries, "tagline")?,
            description: config::required(&entries, "description")?,
            base_url,
            canonical_base,
            language,
            publisher,
            source_url,
            licence,
            nav,
            footer: config::all(&entries, "footer"),
            sections,
            tips,
            shops,
            indexnow,
            content_signal,
            notice,
            draft,
            footer_support: match config::get(&entries, "footer_support")? {
                Some(text) => text,
                None => String::new(),
            },
            source_note: match config::get(&entries, "source_note")? {
                Some(text) => text,
                None => String::new(),
            },
            tagline_held: match config::get(&entries, "tagline_held")? {
                Some(text) => text,
                None => String::new(),
            },
            description_held: match config::get(&entries, "description_held")? {
                Some(text) => text,
                None => String::new(),
            },
            sources: Manifest::empty(),
            preview: false,
        })
    }

    /// The section with this slug.
    pub fn section(&self, slug: &str) -> Option<&Section> {
        let mut i = 0;
        while i < self.sections.len() {
            if self.sections[i].slug == slug {
                return Some(&self.sections[i]);
            }
            i += 1;
        }
        None
    }

    /// Whether this build is a copy of a site whose main address is elsewhere.
    pub fn is_mirror(&self) -> bool {
        self.base_url != self.canonical_base
    }

    /// Adds the payment address that its own file gives, which holds one Bitcoin address and nothing else.
    pub fn add_bitcoin_address(&mut self, text: &str) -> Result<(), String> {
        // Some editors put a mark of their own, which nobody sees, in front of a text.
        let given = match text.strip_prefix('\u{feff}') {
            Some(rest) => rest.trim(),
            None => text.trim(),
        };
        if given.is_empty() {
            return Err(String::from("it is empty; give one address, or delete the file"));
        }
        // Many wallets show an address in groups of four, some on two lines. The checksum vouches for the whole.
        let mut whole = String::new();
        let mut starts = 0;
        for group in given.split_whitespace() {
            if group.to_ascii_lowercase().starts_with("bc1") {
                starts += 1;
            }
            whole.push_str(group);
        }
        if let Ok(checked) = address::check("bitcoin", &whole) {
            if !checked.address.starts_with("bc1") {
                return Err(String::from("it is an address of an older kind; ask the wallet for one that starts with bc1"));
            }
            return add_tip(&mut self.tips, &format!("bitcoin | {whole}"));
        }
        // It isn't a right address, and it may be something that has to be kept secret.
        if let Err(why) = address::check_secrets(given) {
            return Err(why);
        }
        // One address with a slip in it is told so as a whole, and not that it has spaces.
        let mut single = starts == 1 && whole.to_ascii_lowercase().starts_with("bc1");
        for c in whole.chars() {
            single = single && c.is_ascii_alphanumeric();
        }
        let shown = if single { whole.as_str() } else { given };
        add_tip(&mut self.tips, &format!("bitcoin | {shown}"))
    }

    /// Whether the site shows any way to pay.
    pub fn has_support(&self) -> bool {
        !self.tips.is_empty() || !self.shops.is_empty()
    }
}

/// Adds one `kind | address` to the ways to pay, after checking it. A kind has one address, so that a
/// payer who compares a page with the site's source has one thing to compare.
fn add_tip(tips: &mut Vec<Tip>, value: &str) -> Result<(), String> {
    let (kind, text) = match pair(value) {
        Some((kind, text)) if address::KINDS.contains(&kind.as_str()) => (kind, text),
        _ => return Err(format!("a line that starts with 'tip:' should be 'tip: kind | address', where kind is one of {}", address::KINDS.join(", "))),
    };
    // A mistyped address would send someone's money nowhere, so a bad one stops the build. What was given isn't
    // repeated: it may be something that opens a wallet, and the log of a build can be public.
    let checked = match address::check(&kind, &text) {
        Ok(checked) => checked,
        Err(why) => return Err(format!("the {kind} address was refused: {why}")),
    };
    for tip in tips.iter() {
        if tip.kind == kind {
            return Err(format!("the site gives two addresses of the kind {kind}, and one is the most"));
        }
    }
    tips.push(Tip { kind, checked });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "name: Example\ntagline: A strapline\ndescription: What the site is.\nbase_url: https://example.org\nlanguage: en-AU\n\
section: answers | Answers | Short answers.\nsection: guides | Guides |\nnav: Answers | /answers/\nnav: Source | https://example.org/source\n\
footer: Not advice.\nfooter: Second line.\ntip: bitcoin | bc1qar0srrr7xfkvy5l643lydnw9re59gtzzwf5mdq\nshop: Offline pack | https://shop.example/pack\n\
licence: CC BY 4.0 | https://creativecommons.org/licenses/by/4.0/\nindexnow: 0123456789abcdef\n";

    #[test]
    fn reads_a_full_file() {
        let site = Site::parse(SAMPLE).unwrap();
        assert_eq!(site.name, "Example");
        assert_eq!(site.publisher, "Example");
        assert_eq!(site.canonical_base, "https://example.org");
        assert!(!site.is_mirror());
        assert_eq!(site.sections.len(), 2);
        assert_eq!(site.section("guides").unwrap().blurb, "");
        assert!(site.section("nope").is_none());
        assert_eq!(site.nav[1].target, "https://example.org/source");
        assert_eq!(site.footer.len(), 2);
        assert_eq!(site.tips[0].checked.uri, "bitcoin:bc1qar0srrr7xfkvy5l643lydnw9re59gtzzwf5mdq");
        assert_eq!(site.shops[0].title, "Offline pack");
        assert_eq!(site.licence.unwrap().title, "CC BY 4.0");
    }

    #[test]
    fn refuses_mistakes() {
        let cases = [
            ("base_url: https://example.org", "base_url: https://example.org/"),
            ("base_url: https://example.org", "base_url: http://example.org"),
            ("base_url: https://example.org", "base_url: https://example.org/a b"),
            ("name: Example\n", ""),
            ("tagline: A strapline", "tagline:"),
            ("section: guides | Guides |", "section: answers | Again | x"),
            ("section: guides | Guides |", "section: Bad Slug | Guides | x"),
            ("nav: Answers | /answers/", "nav: Answers | javascript:alert(1)"),
            ("nav: Answers | /answers/", "nav: Answers"),
            ("bc1qar0srrr7xfkvy5l643lydnw9re59gtzzwf5mdq", "bc1qar0srrr7xfkvy5l643lydnw9re59gtzzwf5mdp"),
            ("tip: bitcoin | bc1qar0srrr7xfkvy5l643lydnw9re59gtzzwf5mdq", "tip: dogecoin | D8example"),
            ("shop: Offline pack | https://shop.example/pack", "shop: Offline pack | /pack/"),
            ("indexnow: 0123456789abcdef", "indexnow: short"),
            ("indexnow: 0123456789abcdef", "indexnow: ../../etc/passwd"),
            ("language: en-AU", "language: en\"><script>"),
            ("footer: Second line.", "fotter: A misspelt key."),
        ];
        for (from, to) in cases {
            let text = SAMPLE.replace(from, to);
            assert!(text != SAMPLE, "{from}");
            assert!(Site::parse(&text).is_err(), "{to}");
        }
        let twice = format!("{SAMPLE}tip: bitcoin | BC1QAR0SRRR7XFKVY5L643LYDNW9RE59GTZZWF5MDQ\n");
        assert!(Site::parse(&twice).unwrap_err().contains("two addresses of the kind bitcoin"));
    }

    #[test]
    fn a_mirror_names_the_main_site() {
        let site = Site::parse(&format!("{SAMPLE}canonical_base: https://main.example\n")).unwrap();
        assert!(site.is_mirror());
        assert_eq!(site.canonical_base, "https://main.example");
    }

    #[test]
    fn the_address_names_the_repository() {
        assert_eq!(github_repository("https://name.github.io").unwrap(), "https://github.com/name/name.github.io");
        assert_eq!(github_repository("https://a-b.github.io/shop").unwrap(), "https://github.com/a-b/shop");
        for other in ["https://example.org", "https://github.io", "https://.github.io", "https://a.b.github.io", "https://name.github.io/a/b", "https://name.github.io.example", "http://localhost"] {
            assert!(github_repository(other).is_none(), "{other}");
        }
        let mut site = Site::parse(SAMPLE).unwrap();
        assert_eq!(site.source(), "");
        site.canonical_base = String::from("https://name.github.io");
        assert_eq!(site.source(), "https://github.com/name/name.github.io");
        site.source_url = String::from("https://code.example/x");
        assert_eq!(site.source(), "https://code.example/x");
    }

    #[test]
    fn base_urls() {
        for good in ["https://example.org", "https://a-b.pages.dev", "https://org.github.io/repo", "http://localhost:8000", "http://localhost"] {
            assert!(is_base_url(good), "{good}");
        }
        for bad in ["", "https://", "example.org", "https://example.org/", "https://Example.org", "https://a//b", "https://a?b", "ftp://a", "http://localhost.evil.example", "http://localhostx"] {
            assert!(!is_base_url(bad), "{bad}");
        }
    }
}

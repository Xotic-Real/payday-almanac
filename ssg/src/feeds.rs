//! The files that tell machines what the site has: a sitemap, a feed of updates, `robots.txt`,
//! `llms.txt` with every page's Markdown twin, and the response headers for hosts that take them.

use crate::data::Dataset;
use crate::escape;
use crate::kernel::Extra;
use crate::page::Kind;
use crate::page::Page;
use crate::site::Site;
use crate::template;

/// The most characters that `llms.txt` should have before it is too long to be read in one go.
pub const LLMS_LIMIT: usize = 50_000;

fn indexable(pages: &[Page]) -> Vec<&Page> {
    let mut out: Vec<&Page> = Vec::new();
    for page in pages {
        if !page.noindex {
            out.push(page);
        }
    }
    out
}

/// Every indexable page with the date of its last change. The date changes only when the page's
/// `updated` does, so it never claims a freshness that the page doesn't have.
pub fn sitemap(site: &Site, pages: &[Page]) -> String {
    let mut out = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<urlset xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\">\n");
    for page in indexable(pages) {
        out.push_str("<url><loc>");
        out.push_str(&escape::xml(&format!("{}{}", site.base_url, page.url)));
        out.push_str("</loc>");
        if let Some(updated) = &page.updated {
            out.push_str(&format!("<lastmod>{}</lastmod>", updated.iso()));
        }
        out.push_str("</url>\n");
    }
    out.push_str("</urlset>\n");
    out
}

/// The pages with a date, newest change first, then by address so that the order is always the same. The
/// front page and each section's list of pages are left out unless `every` asks for them.
fn by_update(pages: &[Page], every: bool) -> Vec<&Page> {
    let mut out: Vec<&Page> = Vec::new();
    for page in indexable(pages) {
        if (every || page.kind == Kind::Answer || page.kind == Kind::Plain) && page.updated.is_some() {
            out.push(page);
        }
    }
    let mut i = 1;
    while i < out.len() {
        let mut j = i;
        while j > 0 && newer(out[j], out[j - 1]) {
            out.swap(j - 1, j);
            j -= 1;
        }
        i += 1;
    }
    out
}

fn ordinal(page: &Page) -> u32 {
    match &page.updated {
        Some(date) => date.ordinal(),
        None => 0,
    }
}

fn newer(a: &Page, b: &Page) -> bool {
    if ordinal(a) != ordinal(b) {
        return ordinal(a) > ordinal(b);
    }
    a.url.as_bytes() < b.url.as_bytes()
}

/// The pages that changed most recently, for the front page.
pub fn recent(pages: &[Page], limit: usize) -> Vec<&Page> {
    let mut out = by_update(pages, false);
    out.truncate(limit);
    out
}

/// Every page that a reader can find, by the day of its last change.
pub fn every_page(pages: &[Page]) -> Vec<&Page> {
    by_update(pages, true)
}

/// An Atom feed of the pages that changed most recently.
pub fn atom(site: &Site, pages: &[Page], limit: usize) -> String {
    let entries = recent(pages, limit);
    let mut out = String::from("<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<feed xmlns=\"http://www.w3.org/2005/Atom\">\n");
    out.push_str(&format!("<title>{}</title>\n", escape::xml(&site.name)));
    out.push_str(&format!("<subtitle>{}</subtitle>\n", escape::xml(&site.tagline)));
    out.push_str(&format!("<link rel=\"self\" type=\"application/atom+xml\" href=\"{}/feed.xml\"/>\n", escape::xml(&site.base_url)));
    out.push_str(&format!("<link rel=\"alternate\" type=\"text/html\" href=\"{}/\"/>\n", escape::xml(&site.base_url)));
    out.push_str(&format!("<id>{}/</id>\n", escape::xml(&site.canonical_base)));
    // A feed has to say when it last changed. With no entry there is no honest date but a fixed one.
    let newest = match entries.first() {
        Some(page) => match &page.updated {
            Some(date) => date.rfc3339(),
            None => String::from("2000-01-01T00:00:00Z"),
        },
        None => String::from("2000-01-01T00:00:00Z"),
    };
    out.push_str(&format!("<updated>{newest}</updated>\n"));
    out.push_str(&format!("<author><name>{}</name></author>\n", escape::xml(&site.publisher)));
    for page in entries {
        let url = escape::xml(&format!("{}{}", site.base_url, page.url));
        out.push_str("<entry>\n");
        out.push_str(&format!("<title>{}</title>\n", escape::xml(&crate::markdown::plain_text(&page.title))));
        out.push_str(&format!("<link rel=\"alternate\" type=\"text/html\" href=\"{url}\"/>\n"));
        out.push_str(&format!("<id>{}</id>\n", escape::xml(&template::canonical(site, page))));
        if let Some(date) = &page.updated {
            out.push_str(&format!("<updated>{}</updated>\n", date.rfc3339()));
        }
        let mut summary = String::new();
        if !page.answer.is_empty() {
            summary.push_str(&crate::markdown::plain_text(&page.answer));
            summary.push(' ');
        }
        summary.push_str(&page.description);
        out.push_str(&format!("<summary>{}</summary>\n", escape::xml(&summary)));
        out.push_str("</entry>\n");
    }
    out.push_str("</feed>\n");
    out
}

/// Every crawler may read everything, and is told where the sitemap is.
pub fn robots(site: &Site) -> String {
    if site.draft {
        // A draft isn't for search engines. Its pages say so too, for crawlers that read them anyway.
        return String::from("User-agent: *\nDisallow: /\n");
    }
    let mut out = String::from("User-agent: *\n");
    if !site.content_signal.is_empty() {
        out.push_str(&format!("Content-Signal: {}\n", site.content_signal));
    }
    out.push_str("Allow: /\n\n");
    out.push_str(&format!("Sitemap: {}/sitemap.xml\n", site.base_url));
    out
}

fn llms_line(site: &Site, page: &Page) -> String {
    format!("- [{}]({}{}): {}\n", crate::markdown::plain_text(&page.title), site.base_url, page.twin_url(), page.description)
}

/// The site's index for language models, in the layout that llmstxt.org describes: a title, a summary,
/// then each section's pages as links to their Markdown twins, and the files of data and dates.
pub fn llms(site: &Site, pages: &[Page], datasets: &[Dataset], extra: &[Extra]) -> String {
    let mut out = format!("# {}\n\n> {}\n\n", site.name, site.description);
    out.push_str(&format!(
        "Every page has a Markdown twin: add `index.md` to its address. All of them are in one file at {}/llms-full.txt. \
Each page says when it was last updated, and what it rests on.\n",
        site.base_url
    ));
    for section in &site.sections {
        let mut lines = String::new();
        for page in indexable(pages) {
            if page.section == section.slug && page.kind != Kind::Index {
                lines.push_str(&llms_line(site, page));
            }
        }
        if !lines.is_empty() {
            out.push_str(&format!("\n## {}\n\n", section.title));
            if !section.blurb.is_empty() {
                out.push_str(&format!("{}\n\n", section.blurb));
            }
            out.push_str(&lines);
        }
    }
    if !datasets.is_empty() || !extra.is_empty() {
        out.push_str("\n## Data and calendar files\n\n");
        if !datasets.is_empty() {
            out.push_str("Each table is a CSV file. The same address ending in `.json` has it as JSON.\n\n");
            for set in datasets {
                out.push_str(&format!("- [{}]({}/data/{}.csv): {}\n", set.title, site.base_url, set.name, set.description));
            }
        }
        if !extra.is_empty() {
            out.push_str("\nA calendar app can subscribe to each of these addresses.\n\n");
            for file in extra {
                out.push_str(&format!("- [{}]({}/{})\n", file.title, site.base_url, file.path));
            }
        }
    }
    // The pages about the site itself go under the heading that a reader short of room may skip.
    let mut lines = String::new();
    for page in indexable(pages) {
        if page.section.is_empty() && page.kind == Kind::Plain {
            lines.push_str(&llms_line(site, page));
        }
    }
    if !lines.is_empty() {
        out.push_str("\n## Optional\n\n");
        out.push_str(&lines);
    }
    out
}

/// Every page's Markdown in one file. `twins` has each page's Markdown, in the order of the pages.
pub fn llms_full(site: &Site, twins: &[String]) -> String {
    let mut out = format!("# {}\n\n> {}\n", site.name, site.description);
    for twin in twins {
        out.push_str("\n---\n\n");
        out.push_str(twin);
    }
    out
}

/// Response headers in the form that Cloudflare Pages and Netlify read from a `_headers` file. A host that
/// ignores the file still gets the policy that each page carries in its own head.
pub fn headers() -> String {
    let mut out = String::from("/*\n");
    out.push_str(&format!("  Content-Security-Policy: {}; frame-ancestors 'none'\n", template::CONTENT_SECURITY_POLICY));
    out.push_str("  Referrer-Policy: no-referrer\n");
    out.push_str("  X-Content-Type-Options: nosniff\n");
    out.push_str("  X-Frame-Options: DENY\n");
    out.push_str("  Cross-Origin-Opener-Policy: same-origin\n");
    out.push_str(
        "  Permissions-Policy: accelerometer=(), browsing-topics=(), camera=(), geolocation=(), gyroscope=(), magnetometer=(), microphone=(), payment=(), usb=()\n",
    );
    // A Markdown twin repeats its page, so search engines are asked to list the page and not the twin.
    out.push_str("\n/*.md\n  Content-Type: text/markdown; charset=utf-8\n  X-Robots-Tag: noindex\n  Access-Control-Allow-Origin: *\n");
    out.push_str("\n/llms.txt\n  Access-Control-Allow-Origin: *\n");
    out.push_str("\n/llms-full.txt\n  Access-Control-Allow-Origin: *\n");
    out.push_str("\n/data/*\n  Access-Control-Allow-Origin: *\n");
    out.push_str("\n/feed.xml\n  Content-Type: application/atom+xml; charset=utf-8\n");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn site() -> Site {
        Site::parse(
            "name: Example & Co\ntagline: Tables <you> can check\ndescription: What the site is.\nbase_url: https://example.org\n\
section: tables | Tables | Every table.\nsection: guides | Guides |\nsection: empty | Empty | Nothing here.\n",
        )
        .unwrap()
    }

    fn page(file: &str, title: &str, updated: &str, extra: &str) -> Page {
        let text = format!("---\ntitle: {title}\ndescription: A description of {title} that is long enough to be useful.\nupdated: {updated}\n{extra}---\nBody.\n");
        Page::parse(file, &text).unwrap().unwrap()
    }

    fn pages() -> Vec<Page> {
        vec![
            page("index.md", "Home", "2026-12-01", ""),
            page("about.md", "About", "2026-11-01", ""),
            page("tables/index.md", "Tables", "2026-12-01", ""),
            page("tables/a.md", "Rebate & more", "2026-12-20", "answer: It is **$5**.\n"),
            page("tables/b.md", "Second", "2026-12-23", ""),
            page("guides/c.md", "Third", "2026-12-20", ""),
            page("hidden.md", "Hidden", "2026-12-25", "noindex: yes\n"),
        ]
    }

    #[test]
    fn sitemap_lists_indexable_pages() {
        let xml = sitemap(&site(), &pages());
        assert!(xml.starts_with("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<urlset xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\">\n<url><loc>https://example.org/</loc><lastmod>2026-12-01</lastmod></url>\n"));
        assert!(xml.contains("<url><loc>https://example.org/tables/a/</loc><lastmod>2026-12-20</lastmod></url>\n"));
        assert_eq!(xml.matches("<url>").count(), 6);
        assert!(!xml.contains("hidden"));
    }

    #[test]
    fn feed_is_newest_first() {
        let xml = atom(&site(), &pages(), 3);
        assert!(xml.contains("<title>Example &amp; Co</title>\n<subtitle>Tables &lt;you&gt; can check</subtitle>"));
        assert!(xml.contains("<updated>2026-12-23T00:00:00Z</updated>\n<author>"));
        let second = xml.find("/tables/b/").unwrap();
        let third = xml.find("/guides/c/").unwrap();
        let first = xml.find("/tables/a/").unwrap();
        assert!(second < third && third < first, "{xml}");
        assert_eq!(xml.matches("<entry>").count(), 3);
        assert!(xml.contains("<title>Rebate &amp; more</title>"));
        assert!(xml.contains("<summary>It is $5. A description of Rebate &amp; more that is long enough to be useful.</summary>"));
        assert!(!xml.contains("hidden"));
        assert!(atom(&site(), &[], 3).contains("<updated>2000-01-01T00:00:00Z</updated>"));
    }

    #[test]
    fn robots_allows_everything() {
        assert_eq!(robots(&site()), "User-agent: *\nAllow: /\n\nSitemap: https://example.org/sitemap.xml\n");
        let mut site = site();
        site.content_signal = String::from("search=yes, ai-input=yes");
        assert_eq!(robots(&site), "User-agent: *\nContent-Signal: search=yes, ai-input=yes\nAllow: /\n\nSitemap: https://example.org/sitemap.xml\n");
    }

    #[test]
    fn every_page_is_listed_by_its_date() {
        let pages = pages();
        let found: Vec<&str> = every_page(&pages).iter().map(|page| page.url.as_str()).collect();
        assert_eq!(found, vec!["/tables/b/", "/guides/c/", "/tables/a/", "/", "/tables/", "/about/"]);
        // The front page's own list has neither itself nor the lists of the sections.
        let found: Vec<&str> = recent(&pages, 9).iter().map(|page| page.url.as_str()).collect();
        assert_eq!(found, vec!["/tables/b/", "/guides/c/", "/tables/a/", "/about/"]);
    }

    #[test]
    fn llms_index_lists_the_files() {
        let set = Dataset { name: String::from("sizes"), title: String::from("Sizes"), description: String::from("Two sizes."), header: vec![String::from("Size")], rows: Vec::new() };
        let file = Extra { path: String::from("calendars/a.ics"), title: String::from("Mondays"), text: String::new() };
        let text = llms(&site(), &pages(), &[set], &[file]);
        assert!(text.contains("\n## Data and calendar files\n\nEach table is a CSV file. The same address ending in `.json` has it as JSON.\n\n- [Sizes](https://example.org/data/sizes.csv): Two sizes.\n\nA calendar app"), "{text}");
        assert!(text.contains("\n\n- [Mondays](https://example.org/calendars/a.ics)\n\n## Optional\n"), "{text}");
    }

    #[test]
    fn llms_index() {
        let text = llms(&site(), &pages(), &[], &[]);
        assert!(text.starts_with("# Example & Co\n\n> What the site is.\n\nEvery page has a Markdown twin"), "{text}");
        assert!(text.contains(
            "\n## Tables\n\nEvery table.\n\n- [Rebate & more](https://example.org/tables/a/index.md): A description of Rebate & more that is long enough to be useful.\n- [Second](https://example.org/tables/b/index.md):"
        ));
        assert!(text.contains("\n## Guides\n\n- [Third](https://example.org/guides/c/index.md):"));
        assert!(text.contains("\n## Optional\n\n- [About](https://example.org/about/index.md):"));
        assert!(!text.contains("## Empty") && !text.contains("## Data"));
        assert!(!text.contains("Hidden"));
        assert!(text.len() < LLMS_LIMIT);
        assert_eq!(llms_full(&site(), &[String::from("# A\n"), String::from("# B\n")]), "# Example & Co\n\n> What the site is.\n\n---\n\n# A\n\n---\n\n# B\n");
    }

    #[test]
    fn header_file() {
        let text = headers();
        assert!(text.starts_with("/*\n  Content-Security-Policy: default-src 'none'; style-src 'self'; img-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'\n"));
        assert!(text.contains("\n/*.md\n  Content-Type: text/markdown; charset=utf-8\n"));
    }
}

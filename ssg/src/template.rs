//! The HTML that every page shares: its head, the site's header and footer, and the frame around the text.
//!
//! A page loads one stylesheet from the site and nothing else: no script, no font, no image from elsewhere.

use crate::escape;
use crate::json;
use crate::json::Json;
use crate::markdown;
use crate::markdown::Links;
use crate::page::Kind;
use crate::page::Page;
use crate::site::Site;

/// The policy that a page asks the browser to enforce. Nothing may load but the site's own stylesheet and
/// images, nothing may run, and no form may send anything anywhere.
pub const CONTENT_SECURITY_POLICY: &str = "default-src 'none'; style-src 'self'; img-src 'self'; base-uri 'none'; form-action 'none'";

/// A link in the trail from the front page to this one.
#[derive(Debug, Clone, PartialEq)]
pub struct Crumb {
    pub title: String,
    pub url: String,
}

/// Another page that this one points its reader to.
#[derive(Debug, Clone, PartialEq)]
pub struct Related {
    pub title: String,
    pub url: String,
    pub description: String,
}

/// The page's title as a browser's tab and a search result show it.
pub fn head_title(site: &Site, page: &Page) -> String {
    if page.kind == Kind::Home {
        return format!("{}: {}", site.name, site.tagline);
    }
    format!("{} | {}", markdown::plain_text(&page.title), site.name)
}

/// The page's own address on the site that search engines should treat as the original.
pub fn canonical(site: &Site, page: &Page) -> String {
    format!("{}{}", site.canonical_base, page.url)
}

fn organisation(site: &Site) -> Json {
    json::object(vec![("@type", json::text("Organization")), ("name", json::text(&site.publisher)), ("url", json::text(&format!("{}/", site.canonical_base)))])
}

/// The page described in schema.org's terms, for the search engines that read it.
pub fn structured_data(site: &Site, page: &Page, crumbs: &[Crumb]) -> Json {
    let url = canonical(site, page);
    let mut graph: Vec<Json> = Vec::new();

    if page.kind == Kind::Home {
        graph.push(json::object(vec![
            ("@type", json::text("WebSite")),
            ("@id", json::text(&format!("{}/#website", site.canonical_base))),
            ("name", json::text(&site.name)),
            ("description", json::text(&site.description)),
            ("url", json::text(&url)),
            ("inLanguage", json::text(&site.language)),
            ("publisher", organisation(site)),
        ]));
    } else {
        let kind = if page.kind == Kind::Answer { "Article" } else { "WebPage" };
        let title_key = if page.kind == Kind::Answer { "headline" } else { "name" };
        let mut members: Vec<(&str, Json)> = vec![
            ("@type", json::text(kind)),
            ("@id", json::text(&format!("{url}#page"))),
            (title_key, json::text(&markdown::plain_text(&page.title))),
            ("description", json::text(&page.description)),
            ("url", json::text(&url)),
            ("mainEntityOfPage", json::text(&url)),
            ("inLanguage", json::text(&site.language)),
            ("isAccessibleForFree", Json::Bool(true)),
            ("publisher", organisation(site)),
        ];
        if page.kind == Kind::Answer {
            members.push(("author", organisation(site)));
        }
        if let Some(updated) = &page.updated {
            members.push(("dateModified", json::text(&updated.iso())));
        }
        if !page.sources.is_empty() {
            let mut citations: Vec<Json> = Vec::new();
            for source in &page.sources {
                citations.push(json::object(vec![("@type", json::text("CreativeWork")), ("name", json::text(&source.title)), ("url", json::text(&source.target))]));
            }
            members.push(("citation", Json::List(citations)));
        }
        graph.push(json::object(members));
    }

    if crumbs.len() > 1 {
        let mut items: Vec<Json> = Vec::new();
        let mut i = 0;
        while i < crumbs.len() {
            items.push(json::object(vec![
                ("@type", json::text("ListItem")),
                ("position", Json::Number((i + 1) as i64)),
                ("name", json::text(&crumbs[i].title)),
                ("item", json::text(&format!("{}{}", site.canonical_base, crumbs[i].url))),
            ]));
            i += 1;
        }
        graph.push(json::object(vec![("@type", json::text("BreadcrumbList")), ("itemListElement", Json::List(items))]));
    }

    json::object(vec![("@context", json::text("https://schema.org")), ("@graph", Json::List(graph))])
}

fn head(site: &Site, page: &Page, links: &Links, crumbs: &[Crumb]) -> String {
    let title = escape::html(&head_title(site, page));
    let description = escape::html(&page.description);
    let url = escape::html(&canonical(site, page));
    let root = escape::html(&links.root);
    let mut out = String::new();
    out.push_str("<meta charset=\"utf-8\">\n");
    out.push_str(&format!("<meta http-equiv=\"Content-Security-Policy\" content=\"{CONTENT_SECURITY_POLICY}\">\n"));
    out.push_str("<meta name=\"referrer\" content=\"no-referrer\">\n");
    out.push_str("<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n");
    out.push_str(&format!("<title>{title}</title>\n"));
    out.push_str(&format!("<meta name=\"description\" content=\"{description}\">\n"));
    if page.noindex || site.draft {
        out.push_str("<meta name=\"robots\" content=\"noindex\">\n");
    } else {
        out.push_str(&format!("<link rel=\"canonical\" href=\"{url}\">\n"));
    }
    out.push_str("<meta name=\"color-scheme\" content=\"light dark\">\n");
    out.push_str(&format!("<link rel=\"stylesheet\" href=\"{root}assets/site.css\">\n"));
    out.push_str(&format!("<link rel=\"icon\" href=\"{root}favicon.svg\" type=\"image/svg+xml\">\n"));
    if !page.noindex {
        // The two links that the llms.txt proposal gives for finding a page's Markdown and the site's index.
        out.push_str("<link rel=\"alternate\" type=\"text/markdown\" href=\"index.md\" title=\"This page as Markdown\">\n");
        out.push_str(&format!("<link rel=\"describedby\" href=\"{root}llms.txt\" title=\"Index of this site for language models\">\n"));
        out.push_str(&format!(
            "<link rel=\"alternate\" type=\"application/atom+xml\" href=\"{root}feed.xml\" title=\"{} updates\">\n",
            escape::html(&site.name)
        ));
        out.push_str(&format!("<meta property=\"og:type\" content=\"{}\">\n", if page.kind == Kind::Answer { "article" } else { "website" }));
        out.push_str(&format!("<meta property=\"og:title\" content=\"{}\">\n", escape::html(&markdown::plain_text(&page.title))));
        out.push_str(&format!("<meta property=\"og:description\" content=\"{description}\">\n"));
        out.push_str(&format!("<meta property=\"og:url\" content=\"{url}\">\n"));
        out.push_str(&format!("<meta property=\"og:site_name\" content=\"{}\">\n", escape::html(&site.name)));
        out.push_str(&format!("<meta property=\"og:locale\" content=\"{}\">\n", escape::html(&site.language.replace('-', "_"))));
        if let Some(updated) = &page.updated {
            if page.kind == Kind::Answer {
                out.push_str(&format!("<meta property=\"article:modified_time\" content=\"{}\">\n", updated.iso()));
            }
        }
        out.push_str("<meta name=\"twitter:card\" content=\"summary\">\n");
        out.push_str("<script type=\"application/ld+json\">");
        out.push_str(&json::compact(&structured_data(site, page, crumbs)));
        out.push_str("</script>\n");
    }
    out
}

fn header(site: &Site, page: &Page, links: &Links) -> String {
    let mut out = String::new();
    out.push_str("<header class=\"site-header\"><div class=\"wrap\">\n");
    out.push_str(&format!("<a class=\"brand\" href=\"{}\">{}</a>\n", escape::html(&links.html("/")), escape::html(&site.name)));
    if !site.nav.is_empty() {
        out.push_str("<nav aria-label=\"Site\"><ul>\n");
        for item in &site.nav {
            // The link to the part of the site that the reader is in is marked, for the eye and for a screen reader.
            let here = item.target == page.url;
            let within = !here && item.target != "/" && item.target.ends_with('/') && page.url.starts_with(item.target.as_str());
            let current = if here {
                " aria-current=\"page\""
            } else if within {
                " aria-current=\"true\""
            } else {
                ""
            };
            let external = if item.target.starts_with("https://") { " rel=\"noopener noreferrer\"" } else { "" };
            out.push_str(&format!(
                "<li><a href=\"{}\"{current}{external}>{}</a></li>\n",
                escape::html(&links.html(&item.target)),
                escape::html(&item.title)
            ));
        }
        out.push_str("</ul></nav>\n");
    }
    out.push_str("</div></header>\n");
    out
}

fn footer(site: &Site, page: &Page, links: &Links) -> String {
    let mut out = String::new();
    out.push_str("<footer class=\"site-footer\"><div class=\"wrap\">\n");
    for line in &site.footer {
        out.push_str(&format!("<p>{}</p>\n", markdown::inline_html(line, links)));
    }
    out.push_str("<ul>\n");
    // For tools that read pages for a language model. The head of the page names both as well.
    if !page.noindex {
        out.push_str("<li><a href=\"index.md\">This page as Markdown</a></li>\n");
        out.push_str(&format!("<li><a href=\"{}\">llms.txt</a></li>\n", escape::html(&links.html("/llms.txt"))));
    }
    out.push_str(&format!("<li><a href=\"{}\">Updates feed</a></li>\n", escape::html(&links.html("/feed.xml"))));
    out.push_str(&format!("<li><a href=\"{}\">Sitemap</a></li>\n", escape::html(&links.html("/sitemap.xml"))));
    let source = site.source();
    if !source.is_empty() {
        out.push_str(&format!("<li><a href=\"{}\" rel=\"noopener noreferrer\">Source code</a></li>\n", escape::html(&source)));
    }
    if let Some(licence) = &site.licence {
        out.push_str(&format!(
            "<li><a href=\"{}\" rel=\"license noopener noreferrer\">{}</a></li>\n",
            escape::html(&links.html(&licence.target)),
            escape::html(&licence.title)
        ));
    }
    out.push_str("</ul>\n</div></footer>\n");
    out
}

fn time(date: &crate::date::Date) -> String {
    format!("<time datetime=\"{}\">{}</time>", date.iso(), date.long())
}

/// The whole page. `body` is the page's text as HTML, which the caller made from checked blocks.
pub fn render(site: &Site, page: &Page, links: &Links, crumbs: &[Crumb], body: &str, related: &[Related]) -> String {
    let mut out = String::new();
    out.push_str("<!doctype html>\n");
    out.push_str(&format!("<html lang=\"{}\">\n<head>\n", escape::html(&site.language)));
    out.push_str(&head(site, page, links, crumbs));
    out.push_str("</head>\n<body>\n<a class=\"skip\" href=\"#main\">Skip to the content</a>\n");
    out.push_str(&header(site, page, links));
    out.push_str("<main id=\"main\" class=\"wrap\">\n");
    if !site.notice.is_empty() {
        out.push_str(&format!("<p class=\"notice\" role=\"note\">{}</p>\n", markdown::inline_html(&site.notice, links)));
    }

    if crumbs.len() > 1 {
        out.push_str("<nav class=\"crumbs\" aria-label=\"Breadcrumb\"><ol>\n");
        let mut i = 0;
        while i < crumbs.len() {
            if i + 1 == crumbs.len() {
                out.push_str(&format!("<li aria-current=\"page\">{}</li>\n", escape::html(&crumbs[i].title)));
            } else {
                out.push_str(&format!("<li><a href=\"{}\">{}</a></li>\n", escape::html(&links.html(&crumbs[i].url)), escape::html(&crumbs[i].title)));
            }
            i += 1;
        }
        out.push_str("</ol></nav>\n");
    }

    out.push_str("<article>\n");
    out.push_str(&format!("<h1>{}</h1>\n", markdown::inline_html(&page.title, links)));
    if !page.answer.is_empty() {
        out.push_str(&format!("<p class=\"answer\">{}</p>\n", markdown::inline_html(&page.answer, links)));
    }
    let mut meta: Vec<String> = Vec::new();
    if let Some(updated) = &page.updated {
        if page.kind == Kind::Answer || page.kind == Kind::Plain {
            meta.push(format!("<span>Updated {}</span>", time(updated)));
        }
    }
    if let Some(checked) = &page.checked {
        meta.push(format!("<span>Checked against its sources on {}</span>", time(checked)));
    }
    if !page.applies.is_empty() {
        meta.push(format!("<span>Applies to: {}</span>", markdown::inline_html(&page.applies, links)));
    }
    if !meta.is_empty() {
        out.push_str(&format!("<p class=\"meta\">{}</p>\n", meta.join("")));
    }

    out.push_str(body);

    if page.has_sources() {
        out.push_str("<section class=\"sources\" aria-labelledby=\"sources\">\n<h2 id=\"sources\">Sources</h2>\n");
        if !page.sources.is_empty() {
            out.push_str("<ol>\n");
        }
        for source in &page.sources {
            // A source in the site's record says when it was read.
            let read = match (&source.read, source.recorded) {
                (Some(day), _) => format!(", read {}", time(day)),
                (None, true) => String::from(", not read yet"),
                (None, false) => String::new(),
            };
            out.push_str(&format!(
                "<li><a href=\"{}\" rel=\"noopener noreferrer\">{}</a>{read}</li>\n",
                escape::html(&source.target),
                escape::html(&source.title)
            ));
        }
        if !page.sources.is_empty() {
            out.push_str("</ol>\n");
        }
        if !page.source_note.is_empty() {
            out.push_str(&format!("<p>{}</p>\n", markdown::inline_html(&page.source_note, links)));
        }
        out.push_str("</section>\n");
    }
    if !related.is_empty() {
        out.push_str("<section class=\"related\" aria-labelledby=\"related\">\n<h2 id=\"related\">Related</h2>\n<ul>\n");
        for item in related {
            out.push_str(&format!(
                "<li><a href=\"{}\">{}</a>: {}</li>\n",
                escape::html(&links.html(&item.url)),
                escape::html(&item.title),
                escape::html(&item.description)
            ));
        }
        out.push_str("</ul>\n</section>\n");
    }
    out.push_str("</article>\n</main>\n");
    out.push_str(&footer(site, page, links));
    out.push_str("</body>\n</html>\n");
    out
}

/// The page as Markdown, for the readers and tools that would rather not parse HTML.
pub fn twin(site: &Site, page: &Page, links: &Links, body: &str, related: &[Related]) -> String {
    let mut out = String::new();
    out.push_str(&format!("# {}\n\n", page.title));
    if !site.notice.is_empty() {
        out.push_str(&format!("{}\n\n", markdown::inline_markdown(&site.notice, links)));
    }
    if !page.answer.is_empty() {
        out.push_str(&format!("> {}\n\n", markdown::inline_markdown(&page.answer, links)));
    }
    let mut meta: Vec<String> = Vec::new();
    if let Some(updated) = &page.updated {
        meta.push(format!("Updated {}", updated.long()));
    }
    if let Some(checked) = &page.checked {
        meta.push(format!("Checked against its sources on {}", checked.long()));
    }
    if !page.applies.is_empty() {
        meta.push(format!("Applies to: {}", markdown::inline_markdown(&page.applies, links)));
    }
    meta.push(format!("Web page: <{}>", canonical(site, page)));
    out.push_str(&meta.join(" · "));
    out.push_str("\n\n");
    out.push_str(&format!("Index of every page of {}: <{}/llms.txt>\n\n", site.name, site.base_url));
    out.push_str(body);
    if page.has_sources() {
        out.push_str("\n## Sources\n");
        if !page.sources.is_empty() {
            out.push('\n');
        }
        let mut number = 1;
        for source in &page.sources {
            let read = match (&source.read, source.recorded) {
                (Some(day), _) => format!(", read {}", day.long()),
                (None, true) => String::from(", not read yet"),
                (None, false) => String::new(),
            };
            out.push_str(&format!("{number}. [{}]({}){read}\n", source.title, source.target));
            number += 1;
        }
        if !page.source_note.is_empty() {
            out.push_str(&format!("\n{}\n", markdown::inline_markdown(&page.source_note, links)));
        }
    }
    if !related.is_empty() {
        out.push_str("\n## Related\n\n");
        for item in related {
            out.push_str(&format!("- [{}]({}): {}\n", item.title, links.absolute(&item.url), item.description));
        }
    }
    out
}

/// The site's icon: a small mark in its accent colour, with the first letter of its name.
pub fn favicon(site: &Site) -> String {
    let mut letter = String::new();
    match site.name.chars().next() {
        Some(c) => letter.push(c.to_ascii_uppercase()),
        None => letter.push('?'),
    }
    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 64 64\"><rect width=\"64\" height=\"64\" rx=\"14\" fill=\"#0a6b4d\"/>\
<text x=\"32\" y=\"45\" font-family=\"system-ui,sans-serif\" font-size=\"38\" font-weight=\"700\" text-anchor=\"middle\" fill=\"#fff\">{}</text></svg>\n",
        escape::html(&letter)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn site() -> Site {
        Site::parse(
            "name: Example & Co\ntagline: Tables you can check\ndescription: What the site is.\nbase_url: https://example.org\nlanguage: en-AU\n\
section: tables | Tables | Every table.\nnav: Tables | /tables/\nnav: About | /about/\nnav: Code | https://code.example/x\n\
footer: General information, **not advice**. See [the terms](/terms/).\nsource_url: https://code.example/x\nlicence: CC BY 4.0 | https://creativecommons.org/licenses/by/4.0/\n",
        )
        .unwrap()
    }

    fn page() -> Page {
        Page::parse(
            "tables/first.md",
            "---\ntitle: How big is the \"rebate\" for <13.5 kWh>?\nshort_title: Rebate\n\
description: A description that is long enough to say something useful about the page & more.\nanswer: About **$3,000**, see [the table](/tables/second/).\n\
updated: 2026-12-23\nchecked: 2026-12-20\napplies: Installed in 2026\nsource: The regulator's rules | https://example.org/rules?a=1&b=2\n---\nBody.\n",
        )
        .unwrap()
        .unwrap()
    }

    fn crumbs() -> Vec<Crumb> {
        vec![
            Crumb { title: String::from("Home"), url: String::from("/") },
            Crumb { title: String::from("Tables"), url: String::from("/tables/") },
            Crumb { title: String::from("Rebate"), url: String::from("/tables/first/") },
        ]
    }

    #[test]
    fn renders_a_whole_page() {
        let site = site();
        let page = page();
        let links = Links { root: page.root(&site.base_url), base: site.base_url.clone() };
        let related = vec![Related { title: String::from("Second <b>"), url: String::from("/tables/second/"), description: String::from("About it.") }];
        let html = render(&site, &page, &links, &crumbs(), "<p>Body.</p>\n", &related);
        for expected in [
            "<!doctype html>\n<html lang=\"en-AU\">\n<head>\n<meta charset=\"utf-8\">\n<meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none';",
            "<title>How big is the &quot;rebate&quot; for &lt;13.5 kWh&gt;? | Example &amp; Co</title>",
            "<meta name=\"description\" content=\"A description that is long enough to say something useful about the page &amp; more.\">",
            "<link rel=\"canonical\" href=\"https://example.org/tables/first/\">",
            "<link rel=\"stylesheet\" href=\"../../assets/site.css\">",
            "<a class=\"brand\" href=\"../../\">Example &amp; Co</a>",
            "<li><a href=\"../../tables/\" aria-current=\"true\">Tables</a></li>",
            "<li><a href=\"../../about/\">About</a></li>",
            "<li><a href=\"https://code.example/x\" rel=\"noopener noreferrer\">Code</a></li>",
            "<li><a href=\"../../tables/\">Tables</a></li>\n<li aria-current=\"page\">Rebate</li>",
            "<h1>How big is the &quot;rebate&quot; for &lt;13.5 kWh&gt;?</h1>",
            "<p class=\"answer\">About <strong>$3,000</strong>, see <a href=\"../../tables/second/\">the table</a>.</p>",
            "<span>Updated <time datetime=\"2026-12-23\">23 December 2026</time></span><span>Checked against its sources on <time datetime=\"2026-12-20\">20 December 2026</time></span><span>Applies to: Installed in 2026</span></p>",
            "<li><a href=\"index.md\">This page as Markdown</a></li>\n<li><a href=\"../../llms.txt\">llms.txt</a></li>",
            "<link rel=\"alternate\" type=\"text/markdown\" href=\"index.md\" title=\"This page as Markdown\">\n<link rel=\"describedby\" href=\"../../llms.txt\"",
            "<p>Body.</p>\n<section class=\"sources\"",
            "<li><a href=\"https://example.org/rules?a=1&amp;b=2\" rel=\"noopener noreferrer\">The regulator&#39;s rules</a></li>",
            "<li><a href=\"../../tables/second/\">Second &lt;b&gt;</a>: About it.</li>",
            "<p>General information, <strong>not advice</strong>. See <a href=\"../../terms/\">the terms</a>.</p>",
            "\"dateModified\":\"2026-12-23\"",
            "\"@type\":\"BreadcrumbList\"",
            "\"headline\":\"How big is the \\\"rebate\\\" for \\u003c13.5 kWh\\u003e?\"",
            "</body>\n</html>\n",
        ] {
            assert!(html.contains(expected), "missing: {expected}\n\n{html}");
        }
        // Nothing in a page runs or loads from elsewhere.
        assert_eq!(html.matches("<script").count(), 1);
        assert!(html.contains("<script type=\"application/ld+json\">{"));
        assert!(!html.contains("style=\""));
        assert!(!html.contains(" src="));
        assert!(!html.contains("http://"));
    }

    #[test]
    fn a_page_that_is_not_indexed_says_so_and_has_no_canonical() {
        let site = site();
        let page = Page::parse("404.md", "---\ntitle: Not found\ndescription: This address has no page, but the site's front page lists them all.\n---\nGone.\n").unwrap().unwrap();
        let links = Links { root: page.root(&site.base_url), base: site.base_url.clone() };
        let html = render(&site, &page, &links, &[], "<p>Gone.</p>\n", &[]);
        assert!(html.contains("<meta name=\"robots\" content=\"noindex\">"));
        assert!(!html.contains("rel=\"canonical\""));
        assert!(!html.contains("application/ld+json"));
        // It is shown at any depth, so its links are whole addresses.
        assert!(html.contains("<link rel=\"stylesheet\" href=\"https://example.org/assets/site.css\">"));
        assert!(html.contains("<a class=\"brand\" href=\"https://example.org/\">"));
    }

    #[test]
    fn a_mirror_points_at_the_main_site() {
        let mut site = site();
        site.base_url = String::from("https://mirror.example");
        let page = page();
        let links = Links { root: page.root(&site.base_url), base: site.base_url.clone() };
        let html = render(&site, &page, &links, &crumbs(), "", &[]);
        assert!(html.contains("<link rel=\"canonical\" href=\"https://example.org/tables/first/\">"));
        assert!(html.contains("<meta property=\"og:url\" content=\"https://example.org/tables/first/\">"));
    }

    #[test]
    fn twin_has_the_answer_first() {
        let site = site();
        let page = page();
        let links = Links { root: page.root(&site.base_url), base: site.base_url.clone() };
        let related = vec![Related { title: String::from("Second"), url: String::from("/tables/second/"), description: String::from("About it.") }];
        let text = twin(&site, &page, &links, "Body.\n", &related);
        assert_eq!(
            text,
            "# How big is the \"rebate\" for <13.5 kWh>?\n\n> About **$3,000**, see [the table](https://example.org/tables/second/).\n\n\
Updated 23 December 2026 · Checked against its sources on 20 December 2026 · Applies to: Installed in 2026 · Web page: <https://example.org/tables/first/>\n\n\
Index of every page of Example & Co: <https://example.org/llms.txt>\n\nBody.\n\n## Sources\n\n1. [The regulator's rules](https://example.org/rules?a=1&b=2)\n\n## Related\n\n- [Second](https://example.org/tables/second/): About it.\n"
        );
    }

    #[test]
    fn home_page_title_and_data() {
        let site = site();
        let home = Page::parse("index.md", "---\ntitle: Welcome\ndescription: A description that is long enough to say something useful about the site.\nupdated: 2026-12-23\n---\n").unwrap().unwrap();
        assert_eq!(head_title(&site, &home), "Example & Co: Tables you can check");
        let data = json::compact(&structured_data(&site, &home, &[]));
        assert!(data.starts_with("{\"@context\":\"https://schema.org\",\"@graph\":[{\"@type\":\"WebSite\""), "{data}");
        assert!(favicon(&site).contains(">E</text>"));
    }
}

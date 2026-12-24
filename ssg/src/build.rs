//! Builds the site: reads its settings and pages, checks them, and writes every file.
//!
//! The same input gives the same output, byte for byte: nothing here reads a clock, and nothing depends
//! on the order in which a folder lists its files. A mistake stops the build with a message that names
//! the page, so a broken link or a mistyped payment address never reaches a reader.

use crate::config;
use crate::data::Cell;
use crate::data::Dataset;
use crate::date::Date;
use crate::escape;
use crate::feeds;
use crate::files;
use crate::kernel::Kernel;
use crate::markdown;
use crate::markdown::Block;
use crate::markdown::Links;
use crate::page;
use crate::page::Cited;
use crate::page::Kind;
use crate::page::Page;
use crate::sha256;
use crate::site;
use crate::site::Site;
use crate::sources;
use crate::sources::Manifest;
use crate::support;
use crate::template;

/// The longest that a page's Markdown may be. Tools that read pages for a language model cut what is longer.
pub const PAGE_LIMIT: usize = 50_000;

pub struct Options {
    pub site_dir: String,
    pub out_dir: String,
    /// Replaces the settings' `base_url` if it isn't empty, as a build for a mirror or a preview does.
    pub base_url: String,
    /// Replaces the settings' `canonical_base` if it isn't empty.
    pub canonical_base: String,
    /// The day to give to new and changed pages, which are then recorded in `pages.lock`.
    pub accept: Option<Date>,
    /// Build the pages that wait for a source too, marked as a draft. Such a build is for looking at, and
    /// is never the one that is published.
    pub preview: bool,
}

/// One file of the built site.
#[derive(Debug, Clone, PartialEq)]
pub struct Output {
    pub path: String,
    pub bytes: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Report {
    pub pages: usize,
    pub files: usize,
    pub bytes: usize,
    /// A SHA-256 over every file's path and contents, so that two builds can be compared at a glance.
    pub digest: String,
    pub warnings: Vec<String>,
    /// How many pages were held back because a source that they rest on hasn't been read.
    pub held: usize,
    /// What was recorded in `pages.lock` by this build: each page that is new, changed or gone.
    pub accepted: Vec<String>,
}

/// The name in `pages.lock` of the mark that the settings share. What they say is on every page, in the
/// menu and at the foot, and isn't part of any page's own mark.
const SETTINGS: &str = "site.conf";

/// The file of the site's folder that holds its payment address, and nothing else. It isn't one of the files
/// that the site comes with, so a new copy of them never takes the address away.
const ADDRESS_FILE: &str = "bitcoin-address.txt";

/// Whether nothing reads a file of the site's folder, given its path from there. It is most likely a slip in a
/// name, and a slip in the payment address's file would leave the site without a way to pay and say nothing.
fn is_unread(file: &str) -> bool {
    // Names that start with a dot are some program's own.
    if file.starts_with('.') || file == ADDRESS_FILE {
        return false;
    }
    if file.ends_with(ADDRESS_FILE) {
        return true;
    }
    match file.split_once('/') {
        None => file != "site.conf" && file != "kernel.conf" && file != "pages.lock" && file != "sources.csv",
        Some((folder, _)) => !((folder == "pages" && file.ends_with(".md")) || (folder == "data" && file.ends_with(".csv")) || folder == "static"),
    }
}

/// What a page says, boiled down to a hash, with the day that the page gives as its last change. The
/// build keeps these in `pages.lock`, so that a page can't change without its date changing, and a date
/// can't change without its page changing. The payment address is the exception: it can change by itself, and
/// the support page says so.
#[derive(Debug, Clone, PartialEq)]
pub struct Mark {
    pub url: String,
    pub updated: String,
    pub hash: String,
}

/// How the build dates the pages that say `updated: auto`, and checks the dates that the others give.
#[derive(Debug, Clone, PartialEq)]
pub struct Dating {
    /// What `pages.lock` holds, if the site has one.
    pub lock: Option<Vec<Mark>>,
    /// Today, when new and changed pages are to be accepted. Without it, such a page stops the build.
    pub accept: Option<Date>,
}

impl Dating {
    /// For a site that has no lock yet and isn't making one, as in most tests.
    #[cfg(test)]
    pub fn none() -> Dating {
        Dating { lock: None, accept: None }
    }
}

/// A page that is written but not published, because it rests on a source that hasn't been read, or has
/// wording that hasn't been compared with its source.
#[derive(Debug, Clone, PartialEq)]
pub struct Held {
    pub url: String,
    pub title: String,
    /// The keys of the unread sources.
    pub waits: Vec<String>,
    /// How many notes of unchecked wording the page has.
    pub unchecked: usize,
    /// Whether another page is published at its address in the meantime.
    pub has_stand_in: bool,
}

/// What a preview says at the top of every page, unless the site has a notice of its own.
pub const PREVIEW_NOTICE: &str = "**Preview, not published.** It shows pages that wait for a source to be read, so some of its dates haven't been checked.";

#[derive(Debug, Clone, PartialEq)]
pub struct Composed {
    /// The pages that were held back, in the order of their files.
    pub held: Vec<Held>,
    pub outputs: Vec<Output>,
    pub warnings: Vec<String>,
    pub marks: Vec<Mark>,
}

fn contains(list: &[String], item: &str) -> bool {
    let mut i = 0;
    while i < list.len() {
        if list[i] == item {
            return true;
        }
        i += 1;
    }
    false
}

/// Replaces the directives in a page's source that stand for values, outside fenced code. Others are left
/// for the page's blocks.
fn expand_values(text: &str, kernel: &Kernel, sources: &Manifest) -> Result<String, String> {
    let mut out = String::with_capacity(text.len());
    let mut in_code = false;
    let mut number = 0;
    for line in text.lines() {
        number += 1;
        if line.trim_start().starts_with("```") {
            in_code = !in_code;
        }
        if in_code || !line.contains("{{") {
            out.push_str(line);
            out.push('\n');
            continue;
        }
        let found = match markdown::directives(line) {
            Ok(found) => found,
            Err(why) => return Err(format!("line {number}: {why}")),
        };
        let mut replacements: Vec<Option<String>> = Vec::new();
        for directive in &found {
            let made = if directive.name == "read-day" {
                Some(read_day(&directive.arguments, sources))
            } else {
                kernel.value(&directive.name, &directive.arguments)
            };
            match made {
                Some(Ok(value)) => replacements.push(Some(value)),
                Some(Err(why)) => return Err(format!("line {number}: {{{{{}}}}}: {why}", directive.name)),
                None => replacements.push(None),
            }
        }
        out.push_str(&markdown::replace_directives(line, &found, &replacements));
        out.push('\n');
    }
    Ok(out)
}

/// The day that a source was read: `{{read-day sg-act}}`.
fn read_day(arguments: &[String], sources: &Manifest) -> Result<String, String> {
    if arguments.len() != 1 {
        return Err(String::from("'read-day' takes the key of one source"));
    }
    match sources.get(&arguments[0]) {
        Some(source) => Ok(match source.read {
            Some(day) => day.long(),
            None => String::from("a day yet to come"),
        }),
        None => Err(format!("'{}' isn't a key in the record of sources", arguments[0])),
    }
}

/// A list of pages, each with a line on what it has.
fn page_list(items: &[&Page], links: &Links, with_dates: bool) -> Block {
    let mut html = String::from("<ul class=\"page-list\">\n");
    let mut text = String::new();
    for item in items {
        html.push_str(&format!("<li><a href=\"{}\">{}</a>", escape::html(&links.html(&item.url)), markdown::inline_html(&item.short_title, links)));
        text.push_str(&format!("- [{}]({})", item.short_title, links.absolute(&item.url)));
        if with_dates {
            if let Some(updated) = &item.updated {
                html.push_str(&format!(" <time datetime=\"{}\">{}</time>", updated.iso(), updated.long()));
                text.push_str(&format!(", {}", updated.long()));
            }
        }
        html.push_str(&format!("<p>{}</p></li>\n", escape::html(&item.description)));
        text.push_str(&format!(": {}\n", item.description));
    }
    html.push_str("</ul>");
    Block::Html { html, markdown: text }
}

/// The same, but only each page's whole title and the day of its last change. It is for a list so long that
/// a line on each page would bury the dates.
fn page_index(items: &[&Page], links: &Links) -> Block {
    let mut html = String::from("<ul class=\"page-index\">\n");
    let mut text = String::new();
    for item in items {
        html.push_str(&format!("<li><a href=\"{}\">{}</a>", escape::html(&links.html(&item.url)), markdown::inline_html(&item.title, links)));
        text.push_str(&format!("- [{}]({})", item.title, links.absolute(&item.url)));
        if let Some(updated) = &item.updated {
            html.push_str(&format!(" <time datetime=\"{}\">{}</time>", updated.iso(), updated.long()));
            text.push_str(&format!(", {}", updated.long()));
        }
        html.push_str("</li>\n");
        text.push('\n');
    }
    html.push_str("</ul>");
    Block::Html { html, markdown: text }
}

/// A page whose front matter says `each: month` stands for a family of pages, one for each month that
/// the kernel has. `MONTH` in the file's name and `$MONTH` in its text become that month. With two names,
/// such as `each: weekday, year`, there is a page for each pair.
fn families(sources: &[(String, String)], kernel: &Kernel) -> Result<Vec<(String, String)>, Vec<String>> {
    let mut out: Vec<(String, String)> = Vec::new();
    let mut errors: Vec<String> = Vec::new();
    for (file, text) in sources {
        let each = match config::front_matter(text) {
            Ok((entries, _)) => match config::get(&entries, "each") {
                Ok(each) => each,
                Err(why) => {
                    errors.push(format!("{file}: {why}"));
                    continue;
                }
            },
            // The page's own reading reports what is wrong with it.
            Err(_) => None,
        };
        let each = match each {
            Some(each) => each,
            None => {
                out.push((file.clone(), text.clone()));
                continue;
            }
        };
        // The line itself goes, since it is no part of any one page.
        let mut rest = String::with_capacity(text.len());
        let mut removed = false;
        for line in text.lines() {
            if !removed && line.starts_with("each:") {
                removed = true;
                continue;
            }
            rest.push_str(line);
            rest.push('\n');
        }
        let mut made: Vec<(String, String)> = vec![(file.clone(), rest)];
        let mut failed = false;
        for name in each.split(',') {
            let name = name.trim();
            let (token, values) = match kernel.family(name) {
                Some(Ok(family)) => family,
                Some(Err(why)) => {
                    errors.push(format!("{file}: each: {name}: {why}"));
                    failed = true;
                    break;
                }
                None => {
                    errors.push(format!("{file}: 'each: {name}' names no family of pages"));
                    failed = true;
                    break;
                }
            };
            if !file.contains(token.as_str()) {
                errors.push(format!("{file}: with 'each: {name}', the file's name needs {token} in it, which becomes each page's own name"));
                failed = true;
                break;
            }
            let variable = format!("${token}");
            let mut next: Vec<(String, String)> = Vec::new();
            for (made_file, made_text) in &made {
                for value in &values {
                    next.push((made_file.replace(token.as_str(), value), made_text.replace(variable.as_str(), value)));
                }
            }
            made = next;
        }
        if !failed {
            out.extend(made);
        }
    }
    if errors.is_empty() {
        Ok(out)
    } else {
        Err(errors)
    }
}

/// Gives each page that says `updated: auto` the day that its last change was accepted, and checks the
/// dates that the other pages give. A page that changed has to carry a later date, and a page that didn't
/// has to keep its date: otherwise the dates that readers and search engines see would lie.
fn date_pages(pages: &mut Vec<Page>, hashes: &[Option<String>], dating: &Dating, errors: &mut Vec<String>, warnings: &mut Vec<String>) -> Vec<Mark> {
    let mut marks: Vec<Mark> = Vec::new();
    let none: Vec<Mark> = Vec::new();
    let lock: &Vec<Mark> = match &dating.lock {
        Some(lock) => lock,
        None => &none,
    };
    let has_lock = dating.lock.is_some();
    let mut undated: Vec<String> = Vec::new();
    let mut unchecked = false;
    let mut i = 0;
    while i < pages.len() {
        let hash = match &hashes[i] {
            Some(hash) => hash.clone(),
            None => {
                i += 1;
                continue;
            }
        };
        if pages[i].noindex {
            i += 1;
            continue;
        }
        let url = pages[i].url.clone();
        let mut known: Option<&Mark> = None;
        for old in lock {
            if old.url == url {
                known = Some(old);
            }
        }
        if pages[i].auto {
            let mut date: Option<Date> = None;
            match known {
                Some(old) => {
                    if old.hash == hash {
                        date = Date::parse(&old.updated);
                    } else {
                        match dating.accept {
                            Some(today) => {
                                if today.iso().as_bytes() < old.updated.as_bytes() {
                                    errors.push(format!("{url}: it was last dated {}, so a change to it can't be dated {}", old.updated, today.iso()));
                                } else {
                                    date = Some(today);
                                }
                            }
                            None => errors.push(format!(
                                "{url} has changed since {}: build with --accept YYYY-MM-DD, giving today's date, to date the change",
                                old.updated
                            )),
                        }
                    }
                }
                None => match dating.accept {
                    Some(today) => date = Some(today),
                    None => undated.push(url.clone()),
                },
            }
            if let Some(date) = date {
                marks.push(Mark { url, updated: date.iso(), hash });
                pages[i].updated = Some(date);
            }
        } else if let Some(updated) = pages[i].updated {
            let updated = updated.iso();
            if let Some(today) = dating.accept {
                if today.iso().as_bytes() < updated.as_bytes() {
                    errors.push(format!("{url}: 'updated' says {updated}, which is after {}, the day given to --accept", today.iso()));
                }
            }
            match known {
                None => {
                    if has_lock && dating.accept.is_none() {
                        errors.push(format!("{url} is new: build with --accept YYYY-MM-DD, giving today's date, to record it in pages.lock"));
                    }
                    if !has_lock {
                        unchecked = true;
                    }
                }
                Some(old) => {
                    let same_text = old.hash == hash;
                    let same_date = old.updated == updated;
                    if same_text && !same_date {
                        errors.push(format!(
                            "{url}: 'updated' went from {} to {updated} but nothing that the page says changed; put the date back",
                            old.updated
                        ));
                    } else if !same_text && same_date {
                        errors.push(format!("{url}: the page changed but 'updated' still says {updated}; set it to the day of the change"));
                    } else if !same_text && updated.as_bytes() < old.updated.as_bytes() {
                        errors.push(format!("{url}: 'updated' went back from {} to {updated}", old.updated));
                    } else if !same_text && dating.accept.is_none() {
                        errors.push(format!("{url} changed: build with --accept YYYY-MM-DD, giving today's date, to record it in pages.lock"));
                    }
                }
            }
            marks.push(Mark { url, updated, hash });
        }
        i += 1;
    }
    if undated.len() == 1 {
        errors.push(format!("{} has no date yet: build with --accept YYYY-MM-DD, giving today's date", undated[0]));
    } else if undated.len() > 1 {
        errors.push(format!(
            "{} pages have no date yet, {} among them: build with --accept YYYY-MM-DD, giving today's date",
            undated.len(),
            undated[0]
        ));
    }
    if dating.accept.is_none() {
        for old in lock {
            let mut found = false;
            for page in pages.iter() {
                if page.url == old.url && !page.noindex {
                    found = true;
                }
            }
            if !found {
                errors.push(format!("{} is in pages.lock but is no longer a page: build with --accept YYYY-MM-DD to record that", old.url));
            }
        }
        if unchecked {
            warnings.push(String::from("the site has no pages.lock, so the pages' dates weren't checked; build with --accept YYYY-MM-DD to make one"));
        }
    }
    marks
}

struct Context<'a> {
    site: &'a Site,
    kernel: &'a Kernel,
    pages: &'a [Page],
    held: &'a [Held],
    datasets: &'a [Dataset],
}

/// The blocks that the generator itself knows how to make for a paragraph that is only a directive.
fn generic(name: &str, arguments: &[String], context: &Context, links: &Links) -> Option<Result<Vec<Block>, String>> {
    if name == "pages" {
        // `{{pages guides}}` lists a section's pages, and `{{pages guides 10 19}}` only those whose
        // `order` is from 10 to 19, so that a long section can be listed under headings.
        if arguments.len() != 1 && arguments.len() != 3 {
            return Some(Err(String::from("'pages' takes the name of one section, and then perhaps the first and last 'order' to list")));
        }
        if context.site.section(&arguments[0]).is_none() {
            return Some(Err(format!("'{}' isn't a section in site.conf", arguments[0])));
        }
        let mut range: Option<(u32, u32)> = None;
        if arguments.len() == 3 {
            range = match (arguments[1].parse::<u32>(), arguments[2].parse::<u32>()) {
                (Ok(first), Ok(last)) if first <= last => Some((first, last)),
                _ => return Some(Err(format!("'{} {}' should be two whole numbers, the first no larger than the second", arguments[1], arguments[2]))),
            };
        }
        let mut listed: Vec<Page> = Vec::new();
        for page in context.pages {
            let wanted = match range {
                Some((first, last)) => page.order >= first && page.order <= last,
                None => true,
            };
            if page.section == arguments[0] && page.kind != Kind::Index && !page.noindex && wanted {
                listed.push(page.clone());
            }
        }
        if listed.is_empty() && range.is_some() {
            return Some(Err(format!("no page of '{}' has an 'order' from {} to {}", arguments[0], arguments[1], arguments[2])));
        }
        page::sort(&mut listed);
        let mut items: Vec<&Page> = Vec::new();
        for page in &listed {
            items.push(page);
        }
        return Some(Ok(vec![page_list(&items, links, false)]));
    }
    if name == "sections" {
        let mut html = String::from("<ul class=\"page-list\">\n");
        let mut text = String::new();
        for section in &context.site.sections {
            let url = format!("/{}/", section.slug);
            // A section whose pages all wait for a source has no page to lead to.
            let mut published = false;
            for page in context.pages {
                if page.url == url {
                    published = true;
                }
            }
            if !published {
                continue;
            }
            html.push_str(&format!(
                "<li><a href=\"{}\">{}</a><p>{}</p></li>\n",
                escape::html(&links.html(&url)),
                escape::html(&section.title),
                escape::html(&section.blurb)
            ));
            text.push_str(&format!("- [{}]({}): {}\n", section.title, links.absolute(&url), section.blurb));
        }
        html.push_str("</ul>");
        return Some(Ok(vec![Block::Html { html, markdown: text }]));
    }
    if name == "recent" {
        let limit = match arguments.first().and_then(|text| text.parse::<usize>().ok()) {
            Some(limit) => limit,
            None => return Some(Err(String::from("'recent' takes how many pages to list"))),
        };
        let items = feeds::recent(context.pages, limit);
        return Some(Ok(vec![page_list(&items, links, true)]));
    }
    if name == "every-page" {
        if !arguments.is_empty() {
            return Some(Err(String::from("'every-page' takes nothing")));
        }
        return Some(Ok(vec![page_index(&feeds::every_page(context.pages), links)]));
    }
    if name == "report" {
        if !arguments.is_empty() {
            return Some(Err(String::from("'report' takes nothing")));
        }
        return Some(Ok(vec![report(context.site)]));
    }
    if name == "tips" {
        return Some(Ok(vec![support::block(context.site)]));
    }
    if name == "sources" {
        return Some(Ok(vec![source_list(&context.site.sources)]));
    }
    if name == "waiting" {
        return Some(Ok(waiting_list(context.held, &context.site.sources)));
    }
    if name == "data" {
        // `{{data holidays}}` shows a whole table, and `{{data holidays date name}}` two of its columns. The
        // files to download have them all.
        if arguments.is_empty() {
            return Some(Err(String::from("'data' takes the name of a table, and then perhaps the columns to show")));
        }
        for set in context.datasets {
            if set.name == arguments[0] {
                let csv = format!("/data/{}.csv", set.name);
                let json = format!("/data/{}.json", set.name);
                let downloads = Block::Html {
                    html: format!(
                        "<p class=\"downloads\">Download this table: <a href=\"{}\">CSV</a>, <a href=\"{}\">JSON</a></p>",
                        escape::html(&links.html(&csv)),
                        escape::html(&links.html(&json))
                    ),
                    markdown: format!("Download this table: [CSV]({}), [JSON]({})\n", links.absolute(&csv), links.absolute(&json)),
                };
                let table = if arguments.len() == 1 {
                    set.table()
                } else {
                    match set.table_of(&arguments[1..]) {
                        Ok(table) => table,
                        Err(why) => return Some(Err(why)),
                    }
                };
                return Some(Ok(vec![table, downloads]));
            }
        }
        return Some(Err(format!("no table is called '{}'", arguments[0])));
    }
    None
}

/// How a reader can tell the site's maker of a mistake. The only way is where the source is kept, if that is
/// public: the site has no form and gives no address, and it says so.
fn report(site: &Site) -> Block {
    let source = site.source();
    if source.is_empty() {
        return Block::Paragraph(String::from("There is no address here to write to about a mistake."));
    }
    let place = source.trim_end_matches('/');
    let address = if place.starts_with("https://github.com/") { format!("{place}/issues") } else { String::from(place) };
    Block::Paragraph(format!(
        "To report a mistake, [open an issue]({address}) where the site's source is kept. It takes an account there, and anyone can read what you write, so leave out anything about your own payroll."
    ))
}

/// The site's record of sources, as a list: where each one is, and when it was read.
fn source_list(manifest: &Manifest) -> Block {
    if manifest.sources.is_empty() {
        return Block::Paragraph(String::from("This site keeps no record of sources."));
    }
    let mut items: Vec<String> = Vec::new();
    for source in &manifest.sources {
        let mut item = format!("{}: [{}]({}).", source.publisher, source.title, source.address);
        match &source.read {
            Some(day) => {
                item.push_str(&format!(" Read on {}", day.long()));
                // The page that a reader is sent to may only frame the file that was read.
                if !source.document.is_empty() {
                    item.push_str(&format!(", in [this copy of the text]({})", source.document));
                }
                item.push_str(&format!(". The SHA-256 of what was read starts `{}`.", &source.sha256[..16]));
                if let Some(next) = &source.again {
                    item.push_str(&format!(" To be read again by {}.", next.long()));
                }
            }
            None => item.push_str(" **Not read yet.**"),
        }
        // What an unread source will be read for is no statement of what it says.
        if !source.covers.is_empty() {
            match &source.read {
                Some(_) => item.push_str(&format!(" Used for {}.", source.covers)),
                None => item.push_str(&format!(" Expected to cover: {}.", source.covers)),
            }
        }
        items.push(item);
    }
    Block::List { ordered: false, items }
}

/// The pages that are held back: each unread source with how many pages wait for it, and then the pages.
fn waiting_list(held: &[Held], manifest: &Manifest) -> Vec<Block> {
    if held.is_empty() {
        return vec![Block::Paragraph(String::from("No page is waiting for a source to be read."))];
    }
    let mut items: Vec<String> = Vec::new();
    for source in &manifest.sources {
        let mut count = 0;
        for page in held {
            if contains(&page.waits, &source.key) {
                count += 1;
            }
        }
        if count == 1 {
            items.push(format!("{}: 1 page waits for it.", source.label()));
        } else if count > 1 {
            items.push(format!("{}: {count} pages wait for it.", source.label()));
        }
    }
    // A page that waits is named by its address. Its title may state the very thing that is still to be read.
    let mut addresses: Vec<String> = Vec::new();
    let mut unchecked = 0;
    for page in held {
        if page.has_stand_in {
            addresses.push(format!("`{}` (a shorter page is there for now)", page.url));
        } else {
            addresses.push(format!("`{}`", page.url));
        }
        if page.unchecked > 0 {
            unchecked += 1;
        }
    }
    // A page is also held while its wording hasn't been compared with a source that it quotes or sums up.
    if unchecked == 1 {
        items.push(String::from("1 page has wording that hasn't been compared with its source yet."));
    } else if unchecked > 1 {
        items.push(format!("{unchecked} pages have wording that hasn't been compared with its source yet."));
    }
    let pages = if addresses.len() == 1 { String::from("The address of the page that is waiting") } else { format!("The addresses of the {} pages that are waiting", addresses.len()) };
    vec![Block::List { ordered: false, items }, Block::Paragraph(format!("{pages}: {}.", addresses.join("; ")))]
}

/// Whether a page's source uses anything that is worked out from the table of holidays.
fn uses_holidays(text: &str) -> bool {
    let mut in_code = false;
    for line in text.lines() {
        if line.trim_start().starts_with("```") {
            in_code = !in_code;
        }
        if in_code || !line.contains("{{") {
            continue;
        }
        // A line that can't be read is reported when the page's values are filled in.
        if let Ok(found) = markdown::directives(line) {
            for directive in &found {
                if Kernel::needs_holidays(&directive.name) {
                    return true;
                }
                if directive.name == "data" && !directive.arguments.is_empty() && Kernel::table_needs_holidays(&directive.arguments[0]) {
                    return true;
                }
            }
        }
    }
    false
}

/// Reads a page from its source. Beside the page it gives the keys of the sources that the page rests on
/// and that haven't been read: while there are any, the page isn't published.
fn read_page(file: &str, text: &str, site: &Site, kernel: &Kernel, errors: &mut Vec<String>) -> Option<(Page, Vec<String>)> {
    let expanded = match expand_values(text, kernel, &site.sources) {
        Ok(expanded) => expanded,
        Err(why) => {
            errors.push(format!("{file}: {why}"));
            return None;
        }
    };
    let mut page = match Page::parse(file, &expanded) {
        Ok(Some(page)) => page,
        Ok(None) => return None,
        Err(why) => {
            errors.push(why);
            return None;
        }
    };
    if !page.sources.is_empty() && !site.sources.sources.is_empty() {
        errors.push(format!("{file}: the site keeps a record of sources, so put each source there and cite it by its key"));
    }
    let mut rests_on: Vec<String> = Vec::new();
    for key in &page.source_keys {
        match site.sources.get(key) {
            Some(source) => {
                page.sources.push(Cited { title: source.label(), target: source.address.clone(), recorded: true, read: source.read });
                if !contains(&rests_on, key) {
                    rests_on.push(key.clone());
                }
            }
            None => errors.push(format!("{file}: 'source: {key}' isn't a key in the record of sources")),
        }
    }
    let from_table = uses_holidays(text);
    if from_table {
        for key in kernel.holiday_sources() {
            if !contains(&rests_on, &key) {
                rests_on.push(key);
            }
        }
    }
    let mut waits: Vec<String> = Vec::new();
    for key in &rests_on {
        if !site.sources.is_read(key) {
            waits.push(key.clone());
        }
    }
    if !rests_on.is_empty() {
        if page.checked.is_some() {
            errors.push(format!("{file}: leave out 'checked', which comes from the record of sources"));
        }
        page.checked = site.sources.read_by(&rests_on);
        page.source_note = source_note(site, kernel, &page.url, from_table, &rests_on);
    }
    Some((page, waits))
}

/// What a reader should know about the reading of a page's sources: where its holidays come from, who did
/// the reading, and the day after which it needs doing again. None of it is part of the page's mark, so a
/// new reading that changes nothing else isn't a change to the page.
fn source_note(site: &Site, kernel: &Kernel, url: &str, from_table: bool, keys: &[String]) -> String {
    let again = match site.sources.again_by(keys) {
        Some(day) => day,
        None => return String::new(),
    };
    let mut text = String::new();
    let table = kernel.holidays_page();
    if from_table && !table.is_empty() && table != url {
        text.push_str(&format!("The public holidays come from [this site's table of them]({table}), which gives the source of each. "));
    }
    if !site.source_note.is_empty() {
        text.push_str(&format!("{} ", site.source_note));
    }
    text.push_str(&format!("To be read again by {}: after that day, treat what this page says as unconfirmed.", again.long()));
    text
}

/// The name of the file that stands in for a page while the page is held back.
fn stand_in_name(file: &str) -> String {
    match file.strip_suffix(".md") {
        Some(base) => format!("{base}.held.md"),
        None => format!("{file}.held"),
    }
}

/// Whether a block's own text still holds a directive, which would otherwise be shown to readers as braces.
fn leftover(block: &Block) -> Result<(), String> {
    let mut texts: Vec<&String> = Vec::new();
    match block {
        Block::Heading { level: _, text, id: _ } => texts.push(text),
        Block::Paragraph(text) => texts.push(text),
        Block::List { ordered: _, items } => {
            for item in items {
                texts.push(item);
            }
        }
        Block::Table { header, rows, ids: _ } => {
            for cell in header {
                texts.push(cell);
            }
            for row in rows {
                for cell in row {
                    texts.push(cell);
                }
            }
        }
        Block::Quote { kind: _, text } => texts.push(text),
        Block::Code { lang: _, title: _, text: _ } => {}
        Block::Rule => {}
        Block::Html { html: _, markdown: _ } => {}
    }
    for text in texts {
        let found = markdown::directives(text)?;
        if let Some(first) = found.first() {
            return Err(format!("nothing is called '{{{{{}}}}}', or it has to be a paragraph of its own", first.name));
        }
    }
    Ok(())
}

/// Replaces each paragraph that is only a directive. The second list says, for each block of the result,
/// whether it is made from other pages, from the address that the site is served at or from the ways to pay:
/// such a block isn't part of what the page itself says, so it is left out of the page's mark. The site's
/// owner can then add a payment address or change it alone. What the pages show is held against the one that
/// the owner gave by tools/support_check.py.
fn expand_blocks(blocks: Vec<Block>, context: &Context, links: &Links) -> Result<(Vec<Block>, Vec<bool>), String> {
    let mut out: Vec<Block> = Vec::new();
    let mut derived: Vec<bool> = Vec::new();
    for block in blocks {
        if let Block::Paragraph(text) = &block {
            let found = markdown::directives(text)?;
            if found.len() == 1 && found[0].start == 0 && found[0].end == text.chars().count() {
                let mut from_generator = true;
                let made = match generic(&found[0].name, &found[0].arguments, context, links) {
                    Some(made) => Some(made),
                    None => {
                        from_generator = false;
                        context.kernel.blocks(&found[0].name, &found[0].arguments)
                    }
                };
                match made {
                    Some(Ok(blocks)) => {
                        for block in blocks {
                            // What the generator itself makes as markup is a list of other pages, links to
                            // downloads or the ways to pay: none is what this page says. Where to report a
                            // mistake follows from the site's address.
                            let markup = match &block {
                                Block::Html { html: _, markdown: _ } => true,
                                _ => false,
                            };
                            derived.push(from_generator && (markup || found[0].name == "report"));
                            out.push(block);
                        }
                    }
                    Some(Err(why)) => return Err(format!("{{{{{}}}}}: {why}", found[0].name)),
                    None => return Err(format!("nothing is called '{{{{{}}}}}'", found[0].name)),
                }
                continue;
            }
        }
        leftover(&block)?;
        out.push(block);
        derived.push(false);
    }
    Ok((out, derived))
}

/// The mark of a page: a hash of what it says. It leaves out the address that the site is served at, so
/// that a copy at another address has the same marks.
fn mark(page: &Page, blocks: &[Block], derived: &[bool]) -> String {
    let mut text = String::new();
    for part in [&page.title, &page.description, &page.answer, &page.applies] {
        text.push_str(part);
        text.push('\n');
    }
    for source in &page.sources {
        text.push_str(&source.title);
        text.push(' ');
        text.push_str(&source.target);
        text.push('\n');
    }
    for url in &page.related {
        text.push_str(url);
        text.push('\n');
    }
    // The ways to pay are left out below, but not that the page has them.
    if page.body.contains("{{tips}}") {
        text.push_str("{{tips}}\n");
    }
    let mut own: Vec<Block> = Vec::new();
    let mut i = 0;
    while i < blocks.len() {
        if !derived[i] {
            own.push(blocks[i].clone());
        }
        i += 1;
    }
    text.push_str(&markdown::to_markdown(&own, &Links { root: String::new(), base: String::new() }));
    sha256::hex(&sha256::digest(text.as_bytes()))
}

/// The names that a page's own parts have: its headings, and the rows of a table that names them.
fn heading_ids(blocks: &[Block]) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    for block in blocks {
        match block {
            Block::Heading { level: _, text: _, id } => found.push(id.clone()),
            Block::Table { header: _, rows: _, ids } => {
                for id in ids {
                    found.push(id.clone());
                }
            }
            _ => {}
        }
    }
    found
}

/// The ids that the page's frame has, which a link may point at and a heading may not reuse.
fn frame_ids(page: &Page, site: &Site) -> Vec<String> {
    let mut ids = vec![String::from("main")];
    if page.has_sources() {
        ids.push(String::from("sources"));
    }
    if !page.related.is_empty() {
        ids.push(String::from("related"));
    }
    for tip in &site.tips {
        ids.push(format!("pay-{}", escape::slug(&tip.kind)));
    }
    ids
}

struct Target {
    path: String,
    fragments: Vec<String>,
}

fn find_target<'a>(targets: &'a [Target], path: &str) -> Option<&'a Target> {
    let mut i = 0;
    while i < targets.len() {
        if targets[i].path == path {
            return Some(&targets[i]);
        }
        i += 1;
    }
    None
}

/// Checks one link of a page. `own` has the ids on the page itself.
fn check_link(link: &str, own: &[String], targets: &[Target]) -> Result<(), String> {
    if let Some(fragment) = link.strip_prefix('#') {
        if !contains(own, fragment) {
            return Err(format!("the link '{link}' points at a part of this page that doesn't exist"));
        }
        return Ok(());
    }
    if markdown::is_site_path(link) {
        let (path, fragment) = match link.split_once('#') {
            Some((path, fragment)) => (path, fragment),
            None => (link, ""),
        };
        let target = match find_target(targets, path) {
            Some(target) => target,
            None => return Err(format!("the link '{link}' leads to nothing that this site has")),
        };
        if !fragment.is_empty() && !contains(&target.fragments, fragment) {
            return Err(format!("the link '{link}' points at a part of {path} that doesn't exist"));
        }
        return Ok(());
    }
    if link.starts_with("http://") {
        return Err(format!("the link '{link}' isn't secure: use https"));
    }
    if link.starts_with("https://") || link.starts_with("mailto:") || link.contains(':') {
        return Ok(());
    }
    Err(format!("the link '{link}' should be a path from the site's root, such as /tables/first/, or a whole address"))
}

fn text_output(path: &str, text: &str) -> Output {
    Output { path: String::from(path), bytes: text.as_bytes().to_vec() }
}

/// Makes every file of the site from its settings, its pages' sources and its static files.
/// On failure it gives every mistake that it found, not only the first.
pub fn compose(site: &Site, kernel: &Kernel, sources: &[(String, String)], statics: &[Output], dating: &Dating) -> Result<Composed, Vec<String>> {
    let mut errors: Vec<String> = Vec::new();
    let mut warnings: Vec<String> = Vec::new();
    let sources = &families(sources, kernel)?;

    // A file named like `index.held.md` stands in for `index.md` while that page waits for a source.
    let mut stand_ins: Vec<(String, String)> = Vec::new();
    let mut own: Vec<(String, String)> = Vec::new();
    for (file, text) in sources {
        match file.strip_suffix(".held.md") {
            Some(base) => stand_ins.push((format!("{base}.md"), text.clone())),
            None => own.push((file.clone(), text.clone())),
        }
    }
    for (base, _) in &stand_ins {
        let mut found = false;
        for (file, _) in &own {
            if file == base {
                found = true;
            }
        }
        if !found {
            errors.push(format!("{}: there is no {base} for it to stand in for", stand_in_name(base)));
        }
    }

    // The pages, in the order of their addresses. One that rests on an unread source is held back, and
    // its stand-in, if it has one, is published at its address.
    let mut pages: Vec<Page> = Vec::new();
    let mut held: Vec<Held> = Vec::new();
    // The addresses of pages that are left out because the site has no way to pay.
    let mut absent: Vec<String> = Vec::new();
    for (file, text) in &own {
        let mut stand_in: Option<&String> = None;
        for (base, other) in &stand_ins {
            if base == file {
                stand_in = Some(other);
            }
        }
        // A mistake in a stand-in is found on every build, and not only on the day that it is needed.
        let mut second: Option<(Page, Vec<String>)> = None;
        if let Some(other) = stand_in {
            let mut found: Vec<String> = Vec::new();
            second = read_page(file, other, site, kernel, &mut found);
            for why in found {
                errors.push(why.replace(file.as_str(), &stand_in_name(file)));
            }
        }
        let (page, waits) = match read_page(file, text, site, kernel, &mut errors) {
            Some(read) => read,
            None => continue,
        };
        if page.needs_support && !site.has_support() {
            absent.push(page.url.clone());
            // It is read, marked and dated with the others all the same, and left out after that. So a payment
            // address can be added later, in its own file, without anything else having to change.
            if waits.is_empty() && page.unchecked.is_empty() {
                pages.push(page);
            }
            continue;
        }
        if site.preview || (waits.is_empty() && page.unchecked.is_empty()) {
            let mut page = page;
            // A preview shows what is still to be compared with a source, above the page.
            if !page.unchecked.is_empty() {
                let note = format!("> [!WARNING]\n> Still to be compared with the source before this page is published: {}.\n", page.unchecked.join("; "));
                page.body = format!("{note}\n{}", page.body);
            }
            pages.push(page);
            continue;
        }
        let mut entry = Held { url: page.url.clone(), title: markdown::plain_text(&page.short_title), waits, unchecked: page.unchecked.len(), has_stand_in: false };
        if let Some((mut other, other_waits)) = second {
            if !other_waits.is_empty() {
                errors.push(format!("{}: a stand-in can't wait for a source itself, and this one waits for {}", stand_in_name(file), other_waits.join(", ")));
            }
            if !other.unchecked.is_empty() {
                errors.push(format!("{}: a stand-in can't have unchecked wording itself", stand_in_name(file)));
            }
            other.file = stand_in_name(file);
            entry.has_stand_in = true;
            pages.push(other);
        }
        held.push(entry);
    }

    // The site's own links at the top of each page leave out a page that is held back.
    let mut shown = site.clone();
    shown.nav = Vec::new();
    for item in &site.nav {
        let mut waiting = false;
        for page in &held {
            if page.url == item.target && !page.has_stand_in {
                waiting = true;
            }
        }
        if !waiting && !contains(&absent, &item.target) {
            shown.nav.push(item.clone());
        }
    }
    if site.has_support() && !site.footer_support.is_empty() {
        shown.footer.push(site.footer_support.clone());
    }
    if !held.is_empty() {
        if !site.tagline_held.is_empty() {
            shown.tagline = site.tagline_held.clone();
        }
        if !site.description_held.is_empty() {
            shown.description = site.description_held.clone();
        }
    }
    let site = &shown;

    let mut i = 1;
    while i < pages.len() {
        let mut j = i;
        while j > 0 && pages[j].url.as_bytes() < pages[j - 1].url.as_bytes() {
            pages.swap(j - 1, j);
            j -= 1;
        }
        i += 1;
    }

    let mut has_home = false;
    let mut has_not_found = false;
    let mut i = 0;
    while i < pages.len() {
        let page = &pages[i];
        if page.kind == Kind::Home && !contains(&absent, &page.url) {
            has_home = true;
        }
        if page.kind == Kind::NotFound {
            has_not_found = true;
        }
        let mut j = 0;
        while j < i {
            if pages[j].url == page.url {
                errors.push(format!("{} and {} would both be at {}", pages[j].file, page.file, page.url));
            }
            if !page.noindex && !pages[j].noindex {
                if pages[j].title == page.title {
                    errors.push(format!("{} and {} have the same title, and each page should answer its own question", pages[j].file, page.file));
                }
                if pages[j].description == page.description {
                    errors.push(format!("{} and {} have the same description", pages[j].file, page.file));
                }
            }
            j += 1;
        }
        if !page.section.is_empty() {
            if site.section(&page.section).is_none() {
                errors.push(format!("{}: the section '{}' isn't in site.conf", page.file, page.section));
            }
            let index = format!("/{}/", page.section);
            let mut found = false;
            for other in &pages {
                if other.url == index && !contains(&absent, &other.url) {
                    found = true;
                }
            }
            if !found {
                errors.push(format!("{}: the section '{}' has no page of its own; add pages/{}/index.md", page.file, page.section, page.section));
            }
        }
        i += 1;
    }
    if !has_home {
        errors.push(String::from("pages/index.md, the front page, is missing"));
    }
    if !has_not_found {
        warnings.push(String::from("pages/404.md is missing, so the host will show its own page for a wrong address"));
    }

    // The tables. One that is worked out from the holidays waits until every list has been read.
    let publishes_holidays = kernel.holidays_are_read() || site.preview;
    let mut datasets: Vec<Dataset> = Vec::new();
    match kernel.datasets() {
        Ok(all) => {
            for set in all {
                if publishes_holidays || !Kernel::table_needs_holidays(&set.name) {
                    datasets.push(set);
                }
            }
        }
        Err(why) => errors.push(why),
    }
    if !site.sources.sources.is_empty() {
        let mut rows: Vec<Vec<Cell>> = Vec::new();
        for source in &site.sources.sources {
            rows.push(vec![
                Cell::Text(source.key.clone()),
                Cell::Text(source.publisher.clone()),
                Cell::Text(source.title.clone()),
                Cell::Text(source.address.clone()),
                Cell::Text(source.document.clone()),
                Cell::Text(match &source.read {
                    Some(day) => day.iso(),
                    None => String::new(),
                }),
                Cell::Text(match &source.again {
                    Some(day) => day.iso(),
                    None => String::new(),
                }),
                Cell::Text(source.sha256.clone()),
                Cell::Text(source.covers.clone()),
            ]);
        }
        let mut header: Vec<String> = Vec::new();
        for name in &sources::HEADER {
            header.push(String::from(*name));
        }
        datasets.push(Dataset {
            name: String::from("sources"),
            title: String::from("Sources"),
            description: String::from("Each source that the site's facts were read from, with the file that was read if it isn't the page itself, the day that it was read, the day by which it is to be read again, and the SHA-256 of the bytes that were read. A source with no day hasn't been read."),
            header,
            rows,
        });
    }
    let mut i = 0;
    while i < datasets.len() {
        if !files::is_plain(&datasets[i].name) || datasets[i].name.contains('/') {
            errors.push(format!("the table name '{}' can't be a file's name", datasets[i].name));
        }
        if !datasets[i].is_rectangular() {
            errors.push(format!("the table '{}' has a row with too many or too few cells", datasets[i].name));
        }
        let mut j = 0;
        while j < i {
            if datasets[j].name == datasets[i].name {
                errors.push(format!("two tables are called '{}'", datasets[i].name));
            }
            j += 1;
        }
        i += 1;
    }

    // A first reading of every page, for a hash of what it says. The pages' dates come from it.
    let mut hashes: Vec<Option<String>> = Vec::new();
    {
        let context = Context { site, kernel, pages: &pages, held: &held, datasets: &datasets };
        for page in &pages {
            let links = Links { root: page.root(&site.base_url), base: site.base_url.clone() };
            match expand_blocks(markdown::parse(&page.body), &context, &links) {
                Ok((blocks, derived)) => hashes.push(Some(mark(page, &blocks, &derived))),
                Err(why) => {
                    errors.push(format!("{}: {why}", page.file));
                    hashes.push(None);
                }
            }
        }
    }
    let marks = date_pages(&mut pages, &hashes, dating, &mut errors, &mut warnings);
    let mut built: Vec<Page> = Vec::new();
    for page in pages {
        if !contains(&absent, &page.url) {
            built.push(page);
        }
    }
    let pages = built;

    // Every page's blocks, with directives replaced. The lists of other pages now have their dates.
    let context = Context { site, kernel, pages: &pages, held: &held, datasets: &datasets };
    let mut bodies: Vec<Vec<Block>> = Vec::new();
    for page in &pages {
        let links = Links { root: page.root(&site.base_url), base: site.base_url.clone() };
        match expand_blocks(markdown::parse(&page.body), &context, &links) {
            Ok((blocks, _)) => bodies.push(blocks),
            // The first reading reported it, unless it comes from a page that has been left out since.
            Err(why) => {
                let line = format!("{}: {why}", page.file);
                if !contains(&errors, &line) {
                    errors.push(line);
                }
                bodies.push(Vec::new());
            }
        }
    }

    // Everything that a link may lead to.
    let mut targets: Vec<Target> = Vec::new();
    let mut i = 0;
    while i < pages.len() {
        let mut fragments = heading_ids(&bodies[i]);
        let frame = frame_ids(&pages[i], site);
        for id in &fragments {
            if contains(&frame, id) {
                errors.push(format!("{}: a heading would get the id '{id}', which the page's frame already uses; reword the heading", pages[i].file));
            }
        }
        fragments.extend(frame);
        targets.push(Target { path: pages[i].url.clone(), fragments });
        if !pages[i].noindex {
            targets.push(Target { path: pages[i].twin_url(), fragments: Vec::new() });
        }
        i += 1;
    }
    for path in ["/feed.xml", "/sitemap.xml", "/llms.txt", "/llms-full.txt", "/robots.txt", "/assets/site.css", "/favicon.svg"] {
        targets.push(Target { path: String::from(path), fragments: Vec::new() });
    }
    // The addresses as plain text, beside the page that shows them.
    if !site.tips.is_empty() {
        for page in &pages {
            if page.needs_support {
                targets.push(Target { path: format!("{}address.txt", page.url), fragments: Vec::new() });
            }
        }
    }
    for set in &datasets {
        targets.push(Target { path: format!("/data/{}.csv", set.name), fragments: Vec::new() });
        targets.push(Target { path: format!("/data/{}.json", set.name), fragments: Vec::new() });
    }
    // The kernel's other files are all worked out from the holidays.
    let extra = if publishes_holidays {
        match kernel.files(site) {
            Ok(extra) => extra,
            Err(why) => {
                errors.push(why);
                Vec::new()
            }
        }
    } else {
        Vec::new()
    };
    for file in &extra {
        targets.push(Target { path: format!("/{}", file.path), fragments: Vec::new() });
    }
    for file in statics {
        targets.push(Target { path: format!("/{}", file.path), fragments: Vec::new() });
    }

    // The links of the site's own frame, which every page shows.
    let mut frame_links: Vec<String> = Vec::new();
    for item in &site.nav {
        frame_links.push(item.target.clone());
    }
    for line in &site.footer {
        frame_links.extend(markdown::inline_targets(line));
    }
    frame_links.extend(markdown::inline_targets(&site.notice));
    for link in &frame_links {
        if let Err(why) = check_link(link, &[], &targets) {
            errors.push(format!("site.conf: {why}"));
        }
    }

    // Each page and its Markdown twin.
    let mut outputs: Vec<Output> = Vec::new();
    let mut twins: Vec<String> = Vec::new();
    let mut i = 0;
    while i < pages.len() {
        let page = &pages[i];
        let links = Links { root: page.root(&site.base_url), base: site.base_url.clone() };
        let own = &targets[find_index(&targets, &page.url)].fragments;

        let mut page_links = markdown::targets(&bodies[i]);
        page_links.extend(markdown::inline_targets(&page.answer));
        page_links.extend(markdown::inline_targets(&page.applies));
        for link in &page_links {
            if let Err(why) = check_link(link, own, &targets) {
                let mut waiting = false;
                for other in &held {
                    if !other.has_stand_in && (link == &other.url || link.starts_with(&format!("{}#", other.url))) {
                        waiting = true;
                    }
                }
                let mut left_out = false;
                for url in &absent {
                    if link == url || link.starts_with(&format!("{url}#")) {
                        left_out = true;
                    }
                }
                if left_out {
                    errors.push(format!(
                        "{}: it links to {link}, which is built only while the site has a way to pay; link to it from footer_support in site.conf or from 'related:', which are left out with it",
                        page.file
                    ));
                } else if waiting {
                    errors.push(format!(
                        "{}: it links to {link}, which is held back until its sources are read; a page that is published can't lead there, so give this page a stand-in or leave the link to a list that the build makes",
                        page.file
                    ));
                } else {
                    errors.push(format!("{}: {why}", page.file));
                }
            }
        }

        let mut related: Vec<template::Related> = Vec::new();
        for url in &page.related {
            let mut found = false;
            for other in &pages {
                if &other.url == url {
                    related.push(template::Related { title: markdown::plain_text(&other.short_title), url: other.url.clone(), description: other.description.clone() });
                    found = true;
                }
            }
            for other in &held {
                if &other.url == url && !other.has_stand_in {
                    // It is listed again once it is published.
                    found = true;
                }
            }
            if contains(&absent, url) {
                found = true;
            }
            if !found {
                errors.push(format!("{}: 'related: {url}' isn't a page of this site", page.file));
            }
        }

        let mut crumbs: Vec<template::Crumb> = Vec::new();
        if page.kind != Kind::Home && page.kind != Kind::NotFound {
            crumbs.push(template::Crumb { title: String::from("Home"), url: String::from("/") });
            if !page.section.is_empty() && page.kind != Kind::Index {
                if let Some(section) = site.section(&page.section) {
                    crumbs.push(template::Crumb { title: section.title.clone(), url: format!("/{}/", section.slug) });
                }
            }
            crumbs.push(template::Crumb { title: markdown::plain_text(&page.short_title), url: page.url.clone() });
        }

        let html = template::render(site, page, &links, &crumbs, &markdown::to_html(&bodies[i], &links), &related);
        outputs.push(text_output(&page.out, &html));
        if !page.noindex {
            let twin = template::twin(site, page, &links, &markdown::to_markdown(&bodies[i], &links), &related);
            let length = twin.chars().count();
            if length > PAGE_LIMIT {
                errors.push(format!(
                    "{}: its Markdown has {length} characters, over the {PAGE_LIMIT} that tools reading for language models keep; split the page",
                    page.file
                ));
            }
            outputs.push(text_output(&page.twin_out(), &twin));
            // An address to pay is in as few files as possible, so that there is less to check.
            if !page.needs_support {
                twins.push(twin);
            }
        }
        i += 1;
    }

    // The files about the site as a whole.
    outputs.push(text_output("sitemap.xml", &feeds::sitemap(site, &pages)));
    outputs.push(text_output("feed.xml", &feeds::atom(site, &pages, 30)));
    outputs.push(text_output("robots.txt", &feeds::robots(site)));
    let llms = feeds::llms(site, &pages, &datasets, &extra);
    if llms.chars().count() > feeds::LLMS_LIMIT {
        errors.push(format!("llms.txt would have over {} characters; shorten the pages' descriptions or list fewer pages", feeds::LLMS_LIMIT));
    }
    outputs.push(text_output("llms.txt", &llms));
    outputs.push(text_output("llms-full.txt", &feeds::llms_full(site, &twins)));
    outputs.push(text_output("_headers", &feeds::headers()));
    outputs.push(text_output(".nojekyll", ""));
    outputs.push(text_output("assets/site.css", include_str!("site.css")));
    outputs.push(text_output("favicon.svg", &template::favicon(site)));
    if !site.tips.is_empty() {
        for page in &pages {
            if page.needs_support {
                if let Some(folder) = page.out.strip_suffix("index.html") {
                    outputs.push(text_output(&format!("{folder}address.txt"), &support::address_file(site)));
                }
            }
        }
    }
    if !site.indexnow.is_empty() {
        outputs.push(text_output(&format!("{}.txt", site.indexnow), &site.indexnow));
    }
    for set in &datasets {
        outputs.push(text_output(&format!("data/{}.csv", set.name), &set.csv()));
        outputs.push(text_output(&format!("data/{}.json", set.name), &set.json(&format!("{}/", site.canonical_base))));
    }
    for file in &extra {
        outputs.push(text_output(&file.path, &file.text));
    }
    for file in statics {
        outputs.push(file.clone());
    }

    // No two files at one path, and no path that leaves the folder.
    let mut i = 1;
    while i < outputs.len() {
        let mut j = i;
        while j > 0 && outputs[j].path.as_bytes() < outputs[j - 1].path.as_bytes() {
            outputs.swap(j - 1, j);
            j -= 1;
        }
        i += 1;
    }
    let mut i = 0;
    while i < outputs.len() {
        if !files::is_plain(&outputs[i].path) {
            errors.push(format!("'{}' can't be a file of the site", outputs[i].path));
        }
        if i > 0 && outputs[i].path == outputs[i - 1].path {
            errors.push(format!("two files would be written to {}", outputs[i].path));
        }
        i += 1;
    }

    if errors.is_empty() {
        Ok(Composed { held, outputs, warnings, marks })
    } else {
        Err(errors)
    }
}

/// What differs between two states of `pages.lock`, one line for each page.
fn differences(before: &[Mark], after: &[Mark]) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for mark in after {
        let mut old: Option<&Mark> = None;
        for other in before {
            if other.url == mark.url {
                old = Some(other);
            }
        }
        match old {
            Some(old) if old.hash == mark.hash => {}
            Some(old) => lines.push(format!("changed since {}: {}", old.updated, mark.url)),
            None => lines.push(format!("new: {}", mark.url)),
        }
    }
    for mark in before {
        let mut kept = false;
        for other in after {
            if other.url == mark.url {
                kept = true;
            }
        }
        if !kept {
            lines.push(format!("gone: {}", mark.url));
        }
    }
    lines
}

/// Reads `pages.lock`: a line for each page with its hash, its date and its address.
pub fn read_lock(text: &str) -> Result<Vec<Mark>, String> {
    let mut marks: Vec<Mark> = Vec::new();
    let mut number = 0;
    for line in text.lines() {
        number += 1;
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        let mut parts: Vec<&str> = Vec::new();
        for part in line.split_whitespace() {
            parts.push(part);
        }
        if parts.len() != 3 || parts[0].len() != 64 || Date::parse(parts[1]).is_none() || !(parts[2].starts_with('/') || parts[2] == SETTINGS) {
            return Err(format!("pages.lock, line {number}: it should hold a hash, a date and a page's address"));
        }
        marks.push(Mark { hash: String::from(parts[0]), updated: String::from(parts[1]), url: String::from(parts[2]) });
    }
    Ok(marks)
}

pub fn write_lock(marks: &[Mark]) -> String {
    let mut out = String::from(
        "# What each page said, as a hash, on the day that its last change was accepted. The build writes this\n# file (ssg build --accept YYYY-MM-DD) and checks every page against it. Don't edit it by hand.\n",
    );
    for mark in marks {
        out.push_str(&format!("{}  {}  {}\n", mark.hash, mark.updated, mark.url));
    }
    out
}

fn find_index(targets: &[Target], path: &str) -> usize {
    let mut i = 0;
    while i < targets.len() {
        if targets[i].path == path {
            return i;
        }
        i += 1;
    }
    0
}

/// A digest of every file's path and contents, in the order of the paths.
pub fn digest(outputs: &[Output]) -> String {
    sha256::hex(&sha256::digest(listing(outputs).as_bytes()))
}

/// The same listing as `sha256sum` prints, so that anyone can check a copy of the site against it.
pub fn listing(outputs: &[Output]) -> String {
    let mut listing = String::new();
    for output in outputs {
        listing.push_str(&sha256::hex(&sha256::digest(&output.bytes)));
        listing.push_str("  ");
        listing.push_str(&output.path);
        listing.push('\n');
    }
    listing
}

fn fail(errors: Vec<String>) -> String {
    errors.join("\n")
}

/// Reads the site from disk, builds it and writes it.
pub fn build(options: &Options) -> Result<Report, String> {
    let settings = files::read(&files::join(&options.site_dir, "site.conf"))?;
    for file in files::list_sources(&options.site_dir)? {
        if is_unread(&file) {
            // Two names can look the same.
            let odd = if file.is_ascii() { "" } else { ", whose name has a character that isn't a plain letter, digit or sign," };
            return Err(format!("nothing reads '{file}'{odd} in the site's folder. A payment address goes in '{ADDRESS_FILE}', beside site.conf; pages are .md files in pages/, tables are .csv files in data/, and any other file goes in static/"));
        }
    }
    let mut site = match Site::parse(&settings) {
        Ok(site) => site,
        Err(why) => return Err(format!("site.conf: {why}")),
    };
    let given = match files::read_optional(&files::join(&options.site_dir, ADDRESS_FILE)) {
        Ok(given) => given,
        Err(_) => return Err(format!("{ADDRESS_FILE}: it isn't plain text in UTF-8; delete it, and make it again on GitHub's website, with the address in it and nothing else. If it held a wallet's recovery words or a private key, move everything out of that wallet now, and never use it again: the file's history keeps them")),
    };
    if let Some(text) = given {
        if let Err(why) = site.add_bitcoin_address(&text) {
            return Err(format!("{ADDRESS_FILE}: {why}"));
        }
    }
    if !options.base_url.is_empty() {
        if !site::is_base_url(&options.base_url) {
            return Err(format!("'{}' should look like https://example.org, with no slash at its end", options.base_url));
        }
        // A build for another address is a copy of the site, unless it is told otherwise.
        site.base_url = options.base_url.clone();
    }
    if !options.canonical_base.is_empty() {
        if !site::is_base_url(&options.canonical_base) {
            return Err(format!("'{}' should look like https://example.org, with no slash at its end", options.canonical_base));
        }
        site.canonical_base = options.canonical_base.clone();
    }

    let pages_dir = files::join(&options.site_dir, "pages");
    let mut sources: Vec<(String, String)> = Vec::new();
    for file in files::list_sources(&pages_dir)? {
        let text = files::read(&files::join(&pages_dir, &file))?;
        sources.push((file, text));
    }
    let static_dir = files::join(&options.site_dir, "static");
    let mut statics: Vec<Output> = Vec::new();
    for file in files::list_sources(&static_dir)? {
        let bytes = files::read_bytes(&files::join(&static_dir, &file))?;
        statics.push(Output { path: file, bytes });
    }

    if let Some(text) = files::read_optional(&files::join(&options.site_dir, "sources.csv"))? {
        site.sources = match Manifest::parse(&text) {
            Ok(manifest) => manifest,
            Err(why) => return Err(format!("sources.csv: {why}")),
        };
    }
    if options.preview {
        site.preview = true;
        site.draft = true;
        if site.notice.is_empty() {
            site.notice = String::from(PREVIEW_NOTICE);
        }
    }
    let mut kernel = Kernel::load(&options.site_dir)?;
    let problems = kernel.read_sources(&site.sources);
    if !problems.is_empty() {
        return Err(fail(problems));
    }
    let lock_path = files::join(&options.site_dir, "pages.lock");
    let mut known: Vec<Mark> = Vec::new();
    let lock = match files::read_optional(&lock_path)? {
        Some(text) => {
            known = read_lock(&text)?;
            let mut pages: Vec<Mark> = Vec::new();
            for mark in &known {
                if mark.url != SETTINGS {
                    pages.push(mark.clone());
                }
            }
            Some(pages)
        }
        None => None,
    };
    let mut both = settings.clone();
    if let Some(text) = files::read_optional(&files::join(&options.site_dir, "kernel.conf"))? {
        both.push('\n');
        both.push_str(&text);
    }
    let settings_mark = sha256::hex(&sha256::digest(both.as_bytes()));
    // A preview isn't published and leaves pages.lock alone, so it needs no day of its own: pages that
    // are new or changed in it carry the latest day that the lock has.
    let mut accept = options.accept;
    if options.preview && accept.is_none() {
        if let Some(marks) = &lock {
            for mark in marks {
                if let Some(marked) = Date::parse(&mark.updated) {
                    let later = match accept {
                        Some(day) => day.is_before(&marked),
                        None => true,
                    };
                    if later {
                        accept = Some(marked);
                    }
                }
            }
        }
    }
    let dating = Dating { lock, accept };
    let Composed { held, outputs, warnings, marks } = match compose(&site, &kernel, &sources, &statics, &dating) {
        Ok(made) => made,
        Err(errors) => return Err(fail(errors)),
    };
    // A preview's pages aren't the ones that are published, so it leaves their dates alone.
    let mut accepted: Vec<String> = Vec::new();
    if !options.preview {
        let mut same: Option<&Mark> = None;
        for mark in &known {
            if mark.url == SETTINGS && mark.hash == settings_mark {
                same = Some(mark);
            }
        }
        if let Some(today) = options.accept {
            let mut marks = marks;
            marks.push(match same {
                Some(mark) => mark.clone(),
                None => Mark { url: String::from(SETTINGS), updated: today.iso(), hash: settings_mark },
            });
            accepted = differences(&known, &marks);
            files::write(&lock_path, &write_lock(&marks))?;
        } else if same.is_none() && !known.is_empty() {
            return Err(String::from("site.conf or kernel.conf has changed since pages.lock was written: build with --accept YYYY-MM-DD, giving today's date, to record it"));
        }
    }

    // An old build is removed first, so that a page that was deleted doesn't stay on the site. Only a
    // folder that this program wrote is ever removed.
    if files::is_dir(&options.out_dir) {
        let existing = files::list(&options.out_dir)?;
        if !existing.is_empty() {
            let ours = contains(&existing, ".nojekyll") && contains(&existing, "llms.txt") && !contains(&existing, "site.conf");
            if !ours {
                return Err(format!("{} has files that this program didn't write, so it was left alone; choose an empty folder", options.out_dir));
            }
            files::remove_all(&options.out_dir)?;
        }
    } else if files::is_file(&options.out_dir) {
        return Err(format!("{} is a file, not a folder", options.out_dir));
    }

    let mut bytes = 0;
    let mut pages = 0;
    for output in &outputs {
        files::write_bytes(&files::join(&options.out_dir, &output.path), &output.bytes)?;
        bytes += output.bytes.len();
        if output.path.ends_with(".html") {
            pages += 1;
        }
    }
    Ok(Report { pages, files: outputs.len(), bytes, digest: digest(&outputs), warnings, held: held.len(), accepted })
}

#[cfg(test)]
mod tests {
    use super::*;

    const CONF: &str = "name: Example\ntagline: Tables you can check\ndescription: What the site is.\nbase_url: https://example.org\nlanguage: en-AU\n\
section: tables | Tables | Every table.\nnav: Tables | /tables/\nnav: Support | /support/\nfooter: Not advice. [Terms](/terms/).\n\
tip: bitcoin | bc1qar0srrr7xfkvy5l643lydnw9re59gtzzwf5mdq\nindexnow: 0123456789abcdef\n";

    fn source(file: &str, title: &str, extra: &str, body: &str) -> (String, String) {
        (
            String::from(file),
            format!("---\ntitle: {title}\ndescription: A description of {title} that is long enough to be useful to a reader.\nupdated: 2026-12-23\n{extra}---\n{body}"),
        )
    }

    fn sources() -> Vec<(String, String)> {
        vec![
            source("index.md", "Home", "", "Welcome.\n\n{{sections}}\n\n{{recent 5}}\n"),
            source("404.md", "Not found", "", "Nothing here. [Home](/).\n"),
            source("terms.md", "Terms", "", "## The terms\n\nBe kind.\n"),
            source("support.md", "Support", "", "{{tips}}\n\nSee [the pages](/llms.txt).\n"),
            source("tables/index.md", "Tables", "", "{{pages tables}}\n"),
            source(
                "tables/first.md",
                "First table",
                "answer: It is {{double 21}} units, see [below](#the-table).\nrelated: /tables/second/\nsource: Rules | https://example.org/rules\n",
                "## The table\n\n{{data sample}}\n\nTwice 1200 is {{double 1200}}. See [the terms](/terms/#the-terms) and [the data](/data/sample.csv).\n\n```rust\nlet text = format!(\"{{}}\");\n```\n",
            ),
            source("tables/second.md", "Second table", "order: 1\n", "Text with `{{double 4}}` kept as code.\n"),
            source("draft.md", "Draft", "draft: yes\n", "{{nothing}}\n"),
        ]
    }

    fn find<'a>(outputs: &'a [Output], path: &str) -> &'a str {
        for output in outputs {
            if output.path == path {
                return std::str::from_utf8(&output.bytes).unwrap();
            }
        }
        panic!("no output at {path}");
    }

    #[test]
    fn builds_a_whole_site() {
        let site = Site::parse(CONF).unwrap();
        let statics = vec![Output { path: String::from("img/logo.bin"), bytes: vec![0, 255] }];
        let kernel = Kernel::empty();
        let composed = compose(&site, &kernel, &sources(), &statics, &Dating::none()).unwrap();
        let (outputs, warnings) = (composed.outputs, composed.warnings);
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert!(warnings[0].contains("no pages.lock"));
        let mut paths: Vec<&str> = Vec::new();
        for output in &outputs {
            paths.push(&output.path);
        }
        assert_eq!(
            paths,
            vec![
                ".nojekyll", "0123456789abcdef.txt", "404.html", "_headers", "assets/site.css", "data/sample.csv", "data/sample.json", "favicon.svg", "feed.xml",
                "img/logo.bin", "index.html", "index.md", "llms-full.txt", "llms.txt", "robots.txt", "sitemap.xml", "support/index.html",
                "support/index.md", "tables/first/index.html", "tables/first/index.md", "tables/index.html", "tables/index.md", "tables/second/index.html",
                "tables/second/index.md", "terms/index.html", "terms/index.md",
            ]
        );

        let first = find(&outputs, "tables/first/index.html");
        assert!(first.contains("<p class=\"answer\">It is 42 units, see <a href=\"#the-table\">below</a>.</p>"), "{first}");
        assert!(first.contains("<th scope=\"row\" class=\"num\">13.5</th><td class=\"num\">$5,022</td>"));
        assert!(first.contains("<p class=\"downloads\">Download this table: <a href=\"../../data/sample.csv\">CSV</a>, <a href=\"../../data/sample.json\">JSON</a></p>"));
        assert!(first.contains("Twice 1200 is 2,400. See <a href=\"../../terms/#the-terms\">the terms</a>"));
        assert!(first.contains("<span class=\"m\">format!</span>(<span class=\"s\">&quot;{{}}&quot;</span>);"), "{first}");
        assert!(first.contains("<li><a href=\"../../tables/second/\">Second table</a>: A description of Second table"));
        assert!(first.contains("<li><a href=\"../../tables/\">Tables</a></li>\n<li aria-current=\"page\">First table</li>"));

        let twin = find(&outputs, "tables/first/index.md");
        assert!(twin.starts_with("# First table\n\n> It is 42 units, see [below](#the-table).\n\n"), "{twin}");
        assert!(twin.contains("| Size | Amount |\n| ---: | ---: |\n| 13.5 | $5,022 |\n| 10 | $3,720 |\n"));
        assert!(twin.contains("Download this table: [CSV](https://example.org/data/sample.csv), [JSON](https://example.org/data/sample.json)"));
        assert!(twin.contains("[the terms](https://example.org/terms/#the-terms)"));

        assert!(find(&outputs, "tables/second/index.html").contains("<code>{{double 4}}</code>"));
        let index = find(&outputs, "tables/index.html");
        let second = index.find("Second table").unwrap();
        let first_at = index.find("First table").unwrap();
        assert!(second < first_at, "a page with a lower order comes first");
        let home = find(&outputs, "index.html");
        assert!(home.contains("<li><a href=\"tables/\">Tables</a><p>Every table.</p></li>"));
        assert!(home.contains("<time datetime=\"2026-12-23\">23 December 2026</time>"));
        assert!(find(&outputs, "support/index.html").contains("<code>bc1qar0srrr7xfkvy5l643lydnw9re59gtzzwf5mdq</code>"));
        assert!(find(&outputs, "404.html").contains("href=\"https://example.org/\""));
        assert!(find(&outputs, "llms.txt").contains("- [First table](https://example.org/tables/first/index.md):"));
        assert!(find(&outputs, "llms-full.txt").contains("# Second table\n"));
        assert_eq!(find(&outputs, "0123456789abcdef.txt"), "0123456789abcdef");
        assert!(find(&outputs, "data/sample.csv").starts_with("Size,Amount\r\n13.5,\"$5,022\"\r\n"));
        assert!(!find(&outputs, "sitemap.xml").contains("404"));
        assert!(!find(&outputs, "llms-full.txt").contains("Draft"));

        // A draft carries its notice on every page, and asks not to be listed.
        let draft = Site::parse(&format!("{CONF}notice: A draft. See [the terms](/terms/).\ndraft: yes\n")).unwrap();
        let drafted = compose(&draft, &kernel, &sources(), &statics, &Dating::none()).unwrap().outputs;
        let page = find(&drafted, "tables/first/index.html");
        assert!(page.contains("<p class=\"notice\" role=\"note\">A draft. See <a href=\"../../terms/\">the terms</a>.</p>"));
        assert!(page.contains("<meta name=\"robots\" content=\"noindex\">") && !page.contains("rel=\"canonical\""));
        assert!(find(&drafted, "tables/first/index.md").contains("\n\nA draft. See [the terms](https://example.org/terms/).\n\n"));
        assert_eq!(find(&drafted, "robots.txt"), "User-agent: *\nDisallow: /\n");
        assert!(!first.contains("class=\"notice\""));

        // The same input gives the same bytes.
        let again = compose(&site, &kernel, &sources(), &statics, &Dating::none()).unwrap().outputs;
        assert_eq!(digest(&outputs), digest(&again));
        assert_eq!(digest(&outputs).len(), 64);
        assert!(listing(&outputs).contains("  tables/first/index.html\n"));
        // The order in which the pages are read doesn't matter.
        let mut reversed = sources();
        reversed.reverse();
        let shuffled = compose(&site, &kernel, &reversed, &statics, &Dating::none()).unwrap().outputs;
        assert_eq!(digest(&outputs), digest(&shuffled));
    }

    fn errors_of(change: fn(&mut Vec<(String, String)>)) -> String {
        let site = Site::parse(CONF).unwrap();
        let mut list = sources();
        change(&mut list);
        match compose(&site, &Kernel::empty(), &list, &[], &Dating::none()) {
            Ok(_) => String::from("(no error)"),
            Err(errors) => errors.join("\n"),
        }
    }

    #[test]
    fn the_support_page_exists_only_with_a_way_to_pay() {
        // The site of these tests has an address in site.conf, so its support page is built.
        let with = Site::parse(&format!("{CONF}nav: Support | /support/\nfooter_support: Free to use. [Support it](/support/).\n")).unwrap();
        let mut list = sources();
        list[3] = source("support.md", "Support", "when: support\n", "{{tips}}\n");
        list.push(source("more.md", "More", "related: /support/\n", "More.\n"));
        let composed = compose(&with, &Kernel::empty(), &list, &[], &Dating::none()).unwrap();
        assert!(has_path(&composed.outputs, "support/index.html") && has_path(&composed.outputs, "support/address.txt"));
        let home = find(&composed.outputs, "index.html");
        assert!(home.contains("Free to use. <a href=\"support/\">Support it</a>.") && home.contains(">Support</a></li>"), "{home}");

        // Without one, the page, its links at the top and the foot, and its place in lists are left out.
        let conf = CONF.replace("tip: bitcoin | bc1qar0srrr7xfkvy5l643lydnw9re59gtzzwf5mdq\n", "").replace("shop: Offline pack | https://shop.example/pack\n", "");
        assert!(!conf.contains("tip:") && !conf.contains("shop:"));
        let without = Site::parse(&format!("{conf}nav: Support | /support/\nfooter_support: Free to use. [Support it](/support/).\n")).unwrap();
        let composed = compose(&without, &Kernel::empty(), &list, &[], &Dating::none()).unwrap();
        assert!(!has_path(&composed.outputs, "support/index.html") && !has_path(&composed.outputs, "support/address.txt"));
        for output in &composed.outputs {
            if let Ok(text) = std::str::from_utf8(&output.bytes) {
                assert!(!text.contains("/support/") && !text.contains("support/\"") && !text.contains("Support it"), "{}", output.path);
            }
        }
        // A page that is published can't lead to it by an ordinary link.
        let mut broken = list.clone();
        broken.push(source("other.md", "Other", "", "[Support](/support/)\n"));
        let why = compose(&without, &Kernel::empty(), &broken, &[], &Dating::none()).unwrap_err().join("\n");
        assert!(why.contains("other.md: it links to /support/, which is built only while the site has a way to pay"), "{why}");

        // The address is in three files and no other.
        const FIRST: &str = "bc1qar0srrr7xfkvy5l643lydnw9re59gtzzwf5mdq";
        const SECOND: &str = "bc1qw508d6qejxtdg4y5r3zarvary0c5xw7kv8f3t4";
        let composed = compose(&with, &Kernel::empty(), &list, &[], &Dating::none()).unwrap();
        let mut holders: Vec<String> = Vec::new();
        for output in &composed.outputs {
            if let Ok(text) = std::str::from_utf8(&output.bytes) {
                if text.contains(FIRST) {
                    holders.push(output.path.clone());
                }
            }
        }
        holders.sort();
        assert_eq!(holders, vec![String::from("support/address.txt"), String::from("support/index.html"), String::from("support/index.md")]);
        assert_eq!(find(&composed.outputs, "support/address.txt"), format!("bitcoin {FIRST}\n"));
        // The marks are the same with another address and with none, so adding one needs no accepting.
        let other = Site::parse(&CONF.replace(FIRST, SECOND)).unwrap();
        let changed = compose(&other, &Kernel::empty(), &list, &[], &Dating::none()).unwrap();
        assert!(find(&changed.outputs, "support/address.txt").contains(SECOND));
        assert_eq!(changed.marks, composed.marks);
        let bare = compose(&without, &Kernel::empty(), &list, &[], &Dating::none()).unwrap();
        assert_eq!(bare.marks, composed.marks);
        assert!(bare.marks.iter().any(|mark| mark.url == "/support/"));

        // The page's own words are marked like any other page's, also while it is left out.
        let locked = Dating { lock: Some(bare.marks.clone()), accept: None };
        assert!(compose(&without, &Kernel::empty(), &list, &[], &locked).is_ok() && compose(&with, &Kernel::empty(), &list, &[], &locked).is_ok());
        list[3] = source("support.md", "Support", "when: support\n", "{{tips}}\n\nAnother word.\n");
        for site in [&without, &with] {
            let why = compose(site, &Kernel::empty(), &list, &[], &locked).unwrap_err();
            assert_eq!(why, vec![String::from("/support/: the page changed but 'updated' still says 2026-12-23; set it to the day of the change")]);
        }
        // So is having the ways to pay on a page, or no longer.
        list[3] = source("support.md", "Support", "when: support\n", "{{tips}}\n");
        assert!(compose(&without, &Kernel::empty(), &list, &[], &locked).is_ok());
        let terms = list[2].clone();
        list[2] = source("terms.md", "Terms", "", "## The terms\n\nBe kind.\n\n{{tips}}\n");
        assert!(compose(&without, &Kernel::empty(), &list, &[], &locked).unwrap_err().join("\n").contains("/terms/: the page changed"));
        list[2] = terms;
        list[3] = source("support.md", "Support", "when: support\n", "");
        assert!(compose(&without, &Kernel::empty(), &list, &[], &locked).unwrap_err().join("\n").contains("/support/: the page changed"));
    }

    #[test]
    fn a_page_that_is_left_out_is_missed_where_it_is_needed() {
        let conf = CONF.replace("tip: bitcoin | bc1qar0srrr7xfkvy5l643lydnw9re59gtzzwf5mdq\n", "").replace("shop: Offline pack | https://shop.example/pack\n", "");
        let site = Site::parse(&conf).unwrap();
        for (at, page, why) in [
            (0, source("index.md", "Home", "when: support\n", "Welcome.\n"), "pages/index.md, the front page, is missing"),
            (4, source("tables/index.md", "Tables", "when: support\n", "{{pages tables}}\n"), "tables/second.md: the section 'tables' has no page of its own; add pages/tables/index.md"),
        ] {
            let mut list = sources();
            list[at] = page;
            let said = compose(&site, &Kernel::empty(), &list, &[], &Dating::none()).unwrap_err().join("\n");
            assert!(said.contains(why), "{said}");
        }
        // A list with nothing left in it is told once, and the page that has it isn't built without its text.
        let mut list = sources();
        list[4] = source("tables/index.md", "Tables", "", "{{pages tables 1 9}}\n");
        assert!(compose(&site, &Kernel::empty(), &list, &[], &Dating::none()).is_ok());
        list[6] = source("tables/second.md", "Second table", "order: 1\nwhen: support\n", "Text.\n");
        list[5] = source("tables/first.md", "First table", "", "Text.\n");
        let said = compose(&site, &Kernel::empty(), &list, &[], &Dating::none()).unwrap_err();
        assert_eq!(said, vec![String::from("tables/index.md: {{pages}}: no page of 'tables' has an 'order' from 1 to 9")]);
    }

    #[test]
    fn the_payment_address_has_a_file_of_its_own() {
        const FIRST: &str = "bc1qar0srrr7xfkvy5l643lydnw9re59gtzzwf5mdq";
        const SECOND: &str = "bc1qw508d6qejxtdg4y5r3zarvary0c5xw7kv8f3t4";
        let root = format!("{}/ssg-address-test-{}", std::env::temp_dir().display(), std::process::id());
        let site_dir = files::join(&root, "site");
        let out_dir = files::join(&root, "out");
        let conf = CONF.replace(&format!("tip: bitcoin | {FIRST}\n"), "");
        files::write(&files::join(&site_dir, "site.conf"), &conf).unwrap();
        let mut list = sources();
        list[3] = source("support.md", "Support", "when: support\n", "{{tips}}\n");
        for (file, text) in list {
            files::write(&files::join(&files::join(&site_dir, "pages"), &file), &text).unwrap();
        }
        let options = |accept: Option<Date>| Options { site_dir: site_dir.clone(), out_dir: out_dir.clone(), base_url: String::new(), canonical_base: String::new(), accept, preview: false };
        let bare = build(&options(Some(Date::parse("2026-12-23").unwrap()))).unwrap();
        let locked = files::read(&files::join(&site_dir, "pages.lock")).unwrap();
        assert!(locked.contains("  2026-12-23  /support/\n") && !files::is_dir(&files::join(&out_dir, "support")));

        // The file alone adds the page, and another address in it changes the page: neither has to be accepted.
        let address = files::join(&site_dir, ADDRESS_FILE);
        let grouped = "bc1q w508 d6qe jxtd g4y5 r3za\r\nrvar y0c5 xw7k v8f3 t4\r\n";
        for (text, shown) in [(format!("{FIRST}\n"), FIRST), (format!("\n  {SECOND}\r\n\n"), SECOND), (SECOND.to_ascii_uppercase(), SECOND), (String::from(grouped), SECOND)] {
            files::write(&address, &text).unwrap();
            let with = build(&options(None)).unwrap();
            assert_eq!(with.pages, bare.pages + 1);
            assert_eq!(files::read(&files::join(&out_dir, "support/address.txt")).unwrap(), format!("bitcoin {shown}\n"));
            assert_eq!(files::read(&files::join(&site_dir, "pages.lock")).unwrap(), locked);
        }

        // Anything else in it stops the build, and is never repeated in what the build says.
        let words = "legal winner thank year wave sausage worth useful legal winner thank yellow";
        for (text, why) in [
            (String::new(), "it is empty; give one address, or delete the file"),
            (format!("{FIRST}\n{SECOND}\n"), "one address and nothing else"),
            (format!("tip: bitcoin | {FIRST}"), "one address and nothing else"),
            (String::from(words), "recovery words"),
            (format!("{FIRST} {words}"), "recovery words"),
            (grouped.replace("w508", "w580"), "its checksum is wrong"),
            (format!("{FIRST} (the wallet on my phone)"), "one address and nothing else"),
            (String::from("3J98t1WpEZ73CNmQviecrnyiWrnqRhWNLy"), "of an older kind"),
        ] {
            files::write(&address, &text).unwrap();
            let said = build(&options(None)).unwrap_err();
            assert!(said.starts_with("bitcoin-address.txt: ") && said.contains(why), "{said}");
            assert!(!said.contains("winner") && !said.contains(FIRST), "{said}");
        }
        // What Windows saves when it isn't asked for UTF-8.
        std::fs::write(&address, [0xff, 0xfe, 0x62, 0x00, 0x63, 0x00, 0x31, 0x00]).unwrap();
        assert!(build(&options(None)).unwrap_err().starts_with("bitcoin-address.txt: it isn't plain text in UTF-8"));
        // A slip in the file's name, or the wrong folder, is told and not passed over.
        std::fs::remove_file(&address).unwrap();
        for name in ["bitcoin-adress.txt", "Bitcoin-Address.txt", "bitcoin-address", "bitcoin-address.txt.txt", "site/bitcoin-address.txt", "pages/bitcoin-address.txt", "static/bitcoin-address.txt", "data/address.txt"] {
            let slip = files::join(&site_dir, name);
            files::write(&slip, FIRST).unwrap();
            let said = build(&options(None)).unwrap_err();
            assert!(said.starts_with(&format!("nothing reads '{name}'")) && said.contains("goes in 'bitcoin-address.txt', beside site.conf"), "{said}");
            std::fs::remove_file(&slip).unwrap();
        }
        files::write(&files::join(&site_dir, "bitcoin-address\u{200b}.txt"), FIRST).unwrap();
        assert!(build(&options(None)).unwrap_err().contains("whose name has a character that isn't a plain letter"));
        std::fs::remove_file(&files::join(&site_dir, "bitcoin-address\u{200b}.txt")).unwrap();
        // What a Mac and Windows leave in a folder.
        for name in [".DS_Store", "data/.DS_Store", "Thumbs.db", "pages/desktop.ini", "static/._logo.svg"] {
            files::write(&files::join(&site_dir, name), "a file manager's own").unwrap();
        }
        assert_eq!(build(&options(None)).unwrap().pages, bare.pages);
        // The settings can still give one, and then the file can't give another.
        files::write(&address, SECOND).unwrap();
        files::write(&files::join(&site_dir, "site.conf"), CONF).unwrap();
        assert!(build(&options(None)).unwrap_err().contains("two addresses of the kind bitcoin"));
        files::remove_all(&root).unwrap();
    }

    #[test]
    fn a_section_is_listed_in_parts() {
        // The second table has `order: 1`, and the first has none, which counts as 1000.
        let site = Site::parse(CONF).unwrap();
        let mut list = sources();
        list.push(source("tables/parts.md", "Parts", "noindex: yes\n", "## Early\n\n{{pages tables 1 9}}\n\n## Late\n\n{{pages tables 10 2000}}\n"));
        let composed = compose(&site, &Kernel::empty(), &list, &[], &Dating::none()).unwrap();
        let page = find(&composed.outputs, "tables/parts/index.html");
        let early = page.find("id=\"early\"").unwrap();
        let late = page.find("id=\"late\"").unwrap();
        let first = page.find("First table").unwrap();
        let second = page.find("Second table").unwrap();
        assert!(early < second && second < late && late < first, "{page}");
        // Each page is listed once: its title is a link, and its description names it again.
        assert_eq!(page.matches("Second table</a>").count(), 1);
        assert_eq!(page.matches("First table</a>").count(), 1);
        assert!(errors_of(|list| list.push(source("tables/third.md", "Third", "", "{{pages tables 2 9}}\n"))).contains("no page of 'tables' has an 'order' from 2 to 9"));
        assert!(errors_of(|list| list.push(source("tables/third.md", "Third", "", "{{pages tables 9 2}}\n"))).contains("should be two whole numbers"));
        assert!(errors_of(|list| list.push(source("tables/third.md", "Third", "", "{{pages tables 1}}\n"))).contains("takes the name of one section"));
    }

    #[test]
    fn refuses_broken_sites() {
        assert!(errors_of(|list| list.push(source("tables/third.md", "Third", "", "[gone](/nowhere/)\n"))).contains("tables/third.md: the link '/nowhere/' leads to nothing"));
        assert!(errors_of(|list| list.push(source("tables/third.md", "Third", "", "[part](/terms/#missing)\n"))).contains("points at a part of /terms/ that doesn't exist"));
        assert!(errors_of(|list| list.push(source("tables/third.md", "Third", "", "[part](#missing)\n"))).contains("a part of this page that doesn't exist"));
        assert!(errors_of(|list| list.push(source("tables/third.md", "Third", "", "[plain](http://example.org/)\n"))).contains("isn't secure"));
        assert!(errors_of(|list| list.push(source("tables/third.md", "Third", "", "[relative](second/)\n"))).contains("should be a path from the site's root"));
        assert!(errors_of(|list| list.push(source("tables/third.md", "Third", "", "{{unknown thing}}\n"))).contains("tables/third.md: nothing is called '{{unknown}}'"));
        assert!(errors_of(|list| list.push(source("tables/third.md", "Third", "", "Inline {{pages tables}} here.\n"))).contains("has to be a paragraph of its own"));
        assert!(errors_of(|list| list.push(source("tables/third.md", "Third", "", "{{data missing}}\n"))).contains("no table is called 'missing'"));
        assert!(errors_of(|list| list.push(source("tables/third.md", "Third", "", "{{data sample missing}}\n"))).contains("the table 'sample' has no column called 'missing'"));
        assert!(errors_of(|list| list.push(source("tables/third.md", "Third", "", "{{double x}}\n"))).contains("'double' takes a whole number"));
        assert!(errors_of(|list| list.push(source("tables/third.md", "Third", "related: /nowhere/\n", "Text.\n"))).contains("'related: /nowhere/' isn't a page"));
        assert!(errors_of(|list| list.push(source("tables/third.md", "First table", "", "Text.\n"))).contains("have the same title"));
        assert!(errors_of(|list| list.push(source("guides/a.md", "Guide", "", "Text.\n"))).contains("the section 'guides' isn't in site.conf"));
        assert!(errors_of(|list| list.push(source("tables/third.md", "Third", "source: S | https://example.org/s\n", "## Sources\n\nText.\n"))).contains("which the page's frame already uses"));
        assert!(errors_of(|list| {
            list.remove(0);
        })
        .contains("the front page, is missing"));
        assert!(errors_of(|list| {
            list.remove(4);
        })
        .contains("has no page of its own"));
        assert!(errors_of(|list| {
            list.remove(2);
        })
        .contains("site.conf: the link '/terms/' leads to nothing"));
        // Several mistakes are all reported.
        let both = errors_of(|list| {
            list.push(source("tables/third.md", "Third", "", "[gone](/nowhere/)\n"));
            list.push(source("tables/fourth.md", "Fourth", "", "{{unknown}}\n"));
        });
        assert!(both.contains("third.md") && both.contains("fourth.md"), "{both}");
    }

    fn day(text: &str) -> Date {
        Date::parse(text).unwrap()
    }

    /// The marks of a site, or what stopped the build, joined into one text.
    fn dated(sources: &[(String, String)], lock: Option<&Vec<Mark>>, accept: Option<&str>) -> Result<Vec<Mark>, String> {
        let site = Site::parse(CONF).unwrap();
        let dating = Dating {
            lock: match lock {
                Some(lock) => Some(lock.clone()),
                None => None,
            },
            accept: match accept {
                Some(text) => Some(day(text)),
                None => None,
            },
        };
        match compose(&site, &Kernel::empty(), sources, &[], &dating) {
            Ok(composed) => Ok(composed.marks),
            Err(errors) => Err(errors.join("\n")),
        }
    }

    #[test]
    fn dates_have_to_follow_the_pages() {
        let site = Site::parse(CONF).unwrap();
        let kernel = Kernel::empty();
        let before = dated(&sources(), None, None).unwrap();
        assert_eq!(before.len(), 6);
        assert_eq!(before[0].url, "/");
        assert_eq!(before[0].updated, "2026-12-23");
        assert_eq!(read_lock(&write_lock(&before)).unwrap(), before);
        assert_eq!(dated(&sources(), Some(&before), None).unwrap(), before);
        // New pages have to be accepted, on a day that isn't before their dates.
        let empty: Vec<Mark> = Vec::new();
        assert!(dated(&sources(), Some(&empty), None).unwrap_err().contains("/terms/ is new: build with --accept"));
        assert_eq!(dated(&sources(), Some(&empty), Some("2026-12-23")).unwrap(), before);
        assert!(dated(&sources(), Some(&empty), Some("2026-12-22")).unwrap_err().contains("'updated' says 2026-12-23, which is after 2026-12-22"));

        // The address that the site is served at, and which payment address is shown, change no mark.
        let mut moved = site.clone();
        moved.base_url = String::from("https://mirror.example");
        assert_eq!(compose(&moved, &kernel, &sources(), &[], &Dating::none()).unwrap().marks, before);

        // Nor does the repository that the address names, though the page then leads to it.
        let mut asking = sources();
        asking[2].1.push_str("\n\n{{report}}\n");
        let here = compose(&site, &kernel, &asking, &[], &Dating::none()).unwrap();
        moved.base_url = String::from("https://name.github.io");
        moved.canonical_base = moved.base_url.clone();
        let there = compose(&moved, &kernel, &asking, &[], &Dating::none()).unwrap();
        assert_eq!(there.marks, here.marks);
        assert!(find(&here.outputs, "terms/index.html").contains("There is no address here to write to"));
        assert!(find(&there.outputs, "terms/index.html").contains("<a href=\"https://github.com/name/name.github.io/issues\""));
        assert!(find(&there.outputs, "terms/index.html").contains("<a href=\"https://github.com/name/name.github.io\" rel=\"noopener noreferrer\">Source code</a>"));

        // A page that changes without a new date is refused, even when accepting.
        let mut edited = sources();
        edited[2].1 = edited[2].1.replace("Be kind.", "Be very kind.");
        for accept in [None, Some("2026-12-24")] {
            let problems = dated(&edited, Some(&before), accept).unwrap_err();
            assert_eq!(problems.lines().count(), 1, "{problems}");
            assert!(problems.contains("/terms/: the page changed but 'updated' still says 2026-12-23"));
        }
        // With a later date it has to be accepted once, and then passes.
        edited[2].1 = edited[2].1.replace("updated: 2026-12-23", "updated: 2026-12-24");
        assert!(dated(&edited, Some(&before), None).unwrap_err().contains("/terms/ changed: build with --accept"));
        let after = dated(&edited, Some(&before), Some("2026-12-24")).unwrap();
        assert_eq!(dated(&edited, Some(&after), None).unwrap(), after);
        // The front page lists the recent pages, and that list isn't part of its own mark.
        assert_eq!(after[0], before[0]);
        // An earlier date is refused, and so is a new date on a page that didn't change.
        edited[2].1 = edited[2].1.replace("updated: 2026-12-24", "updated: 2026-12-01");
        assert!(dated(&edited, Some(&before), Some("2026-12-24")).unwrap_err().contains("went back from 2026-12-23 to 2026-12-01"));
        let mut fresh = sources();
        fresh[2].1 = fresh[2].1.replace("updated: 2026-12-23", "updated: 2027-01-01");
        assert!(dated(&fresh, Some(&before), Some("2027-01-01")).unwrap_err().contains("nothing that the page says changed"));
        // A page that is gone has to be accepted too.
        let mut more = sources();
        more.push(source("extra.md", "Extra", "", "An extra page.\n"));
        let with_extra = dated(&more, None, None).unwrap();
        assert_eq!(with_extra.len(), 7);
        assert!(dated(&sources(), Some(&with_extra), None).unwrap_err().contains("/extra/ is in pages.lock but is no longer a page"));
        assert_eq!(dated(&sources(), Some(&with_extra), Some("2026-12-24")).unwrap(), before);
        assert!(read_lock("nonsense\n").is_err());
        assert!(read_lock("# a comment\n\n").unwrap().is_empty());
    }

    #[test]
    fn pages_can_leave_their_dates_to_the_build() {
        let mut auto = sources();
        auto[2].1 = auto[2].1.replace("updated: 2026-12-23", "updated: auto");
        // Without a day to give it, a page with no date stops the build.
        assert!(dated(&auto, None, None).unwrap_err().contains("/terms/ has no date yet: build with --accept"));
        let first = dated(&auto, None, Some("2026-12-25")).unwrap();
        let terms = |marks: &Vec<Mark>| -> Mark {
            for mark in marks {
                if mark.url == "/terms/" {
                    return mark.clone();
                }
            }
            panic!("no mark for the terms");
        };
        assert_eq!(terms(&first).updated, "2026-12-25");
        // It keeps that date for as long as it says the same thing, whatever day it is built or accepted.
        assert_eq!(dated(&auto, Some(&first), None).unwrap(), first);
        assert_eq!(dated(&auto, Some(&first), Some("2027-03-01")).unwrap(), first);
        // A change stops the build until it is accepted, and then carries the day that it was accepted.
        auto[2].1 = auto[2].1.replace("Be kind.", "Be very kind.");
        assert!(dated(&auto, Some(&first), None).unwrap_err().contains("/terms/ has changed since 2026-12-25: build with --accept"));
        assert!(dated(&auto, Some(&first), Some("2026-12-24")).unwrap_err().contains("it was last dated 2026-12-25"));
        let second = dated(&auto, Some(&first), Some("2027-01-05")).unwrap();
        assert_eq!(terms(&second).updated, "2027-01-05");
        assert!(terms(&second).hash != terms(&first).hash);

        // The page shows the date, and the lists of recent pages and the sitemap use it.
        let site = Site::parse(CONF).unwrap();
        let dating = Dating { lock: Some(second.clone()), accept: None };
        let outputs = compose(&site, &Kernel::empty(), &auto, &[], &dating).unwrap().outputs;
        assert!(find(&outputs, "terms/index.html").contains("Updated <time datetime=\"2027-01-05\">5 January 2027</time>"));
        assert!(find(&outputs, "sitemap.xml").contains("<loc>https://example.org/terms/</loc><lastmod>2027-01-05</lastmod>"));
    }

    #[test]
    fn a_family_of_pages_comes_from_one_file() {
        let site = Site::parse(CONF).unwrap();
        let kernel = Kernel::empty();
        let mut family = sources();
        family.push(source(
            "tables/size-SAMPLE.md",
            "The table for size $SAMPLE",
            "each: sample\n",
            "Twice $SAMPLE is {{double $SAMPLE}}.\n",
        ));
        let outputs = compose(&site, &kernel, &family, &[], &Dating::none()).unwrap().outputs;
        let small = find(&outputs, "tables/size-3/index.html");
        assert!(small.contains("<h1>The table for size 3</h1>"));
        assert!(small.contains("<p>Twice 3 is 6.</p>"));
        assert!(find(&outputs, "tables/size-40/index.md").contains("Twice 40 is 80."));
        assert!(find(&outputs, "tables/index.html").contains("size-3/"));

        let mut unnamed = sources();
        unnamed.push(source("tables/sizes.md", "The table for size $SAMPLE", "each: sample\n", "Text.\n"));
        assert!(compose(&site, &kernel, &unnamed, &[], &Dating::none()).unwrap_err()[0].contains("the file's name needs SAMPLE in it"));
        let mut unknown = sources();
        unknown.push(source("tables/size-SAMPLE.md", "The table for size $SAMPLE", "each: nothing\n", "Text.\n"));
        assert!(compose(&site, &kernel, &unknown, &[], &Dating::none()).unwrap_err()[0].contains("'each: nothing' names no family of pages"));
    }

    const HASH: &str = "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08";

    /// A record with one source that was read, and one that was read only if asked.
    fn record(second_is_read: bool) -> Manifest {
        let second = if second_is_read { format!("2026-12-22,2027-03-31,{HASH}") } else { String::from(",,") };
        Manifest::parse(&format!(
            "key,publisher,title,address,document,read,again,sha256,covers\n\
rules,The Office,The rules,https://example.org/rules,https://example.org/rules.txt,2026-12-23,2027-06-30,{HASH},the count\n\
lists,A State,Its holidays,https://example.org/lists,,{second},each holiday\n"
        ))
        .unwrap()
    }

    /// The usual pages, changed so that the front page and the second table rest on the second source.
    /// The front page has a stand-in, and a new page lists the sources and what waits for them.
    fn gated() -> Vec<(String, String)> {
        let mut list: Vec<(String, String)> = Vec::new();
        for (file, text) in sources() {
            if file == "tables/first.md" {
                list.push((file, text.replace("source: Rules | https://example.org/rules\n", "source: rules\n")));
            } else if file == "tables/second.md" {
                list.push((file, text.replace("order: 1\n", "order: 1\nsource: lists\nsource: rules\n")));
            } else if file == "index.md" {
                list.push((file, text.replace("Welcome.", "Welcome. Start with [the second table](/tables/second/).").replace("updated: ", "source: lists\nupdated: ")));
            } else {
                list.push((file, text));
            }
        }
        list.push(source("index.held.md", "Home for now", "", "Some tables are on their way.\n\n{{sections}}\n"));
        list.push(source("sources.md", "Sources", "", "{{sources}}\n\n## Waiting\n\n{{waiting}}\n"));
        list
    }

    fn gated_site(second_is_read: bool) -> Site {
        let mut site = Site::parse(&format!("{CONF}nav: Second | /tables/second/\ndescription_held: Some of what the site will be.\n")).unwrap();
        site.sources = record(second_is_read);
        site
    }

    fn has_path(outputs: &[Output], path: &str) -> bool {
        for output in outputs {
            if output.path == path {
                return true;
            }
        }
        false
    }

    #[test]
    fn a_page_waits_until_its_sources_are_read() {
        let kernel = Kernel::empty();
        let composed = compose(&gated_site(false), &kernel, &gated(), &[], &Dating::none()).unwrap();
        // Two pages are held back, and one of them has a stand-in.
        assert_eq!(composed.held.len(), 2);
        assert_eq!(composed.held[0], Held { url: String::from("/"), title: String::from("Home"), waits: vec![String::from("lists")], unchecked: 0, has_stand_in: true });
        assert_eq!(composed.held[1].url, "/tables/second/");
        assert!(!composed.held[1].has_stand_in);
        let outputs = composed.outputs;
        assert!(!has_path(&outputs, "tables/second/index.html") && !has_path(&outputs, "tables/second/index.md"));
        let home = find(&outputs, "index.html");
        assert!(home.contains("<h1>Home for now</h1>") && home.contains("Some tables are on their way."), "{home}");
        // While a page waits, the site describes itself by what it has published.
        assert!(find(&outputs, "llms.txt").contains("> Some of what the site will be.") && !find(&outputs, "llms.txt").contains("What the site is."));
        assert!(!home.contains("the second table"));
        // Nothing leads to the page that is held back: not the links at the top, a list, or the index.
        assert!(home.contains(">Tables</a>") && !home.contains(">Second</a>"), "{home}");
        let first = find(&outputs, "tables/first/index.html");
        assert!(!first.contains("tables/second") && !first.contains("Second table"), "{first}");
        assert!(!find(&outputs, "tables/index.html").contains("Second table"));
        assert!(!find(&outputs, "llms.txt").contains("Second table"));
        assert!(!find(&outputs, "sitemap.xml").contains("/tables/second/"));
        // A page that is published says when its sources were read.
        assert!(first.contains("<a href=\"https://example.org/rules\" rel=\"noopener noreferrer\">The rules (The Office)</a>, read <time datetime=\"2026-12-23\">23 December 2026</time></li>"), "{first}");
        assert!(first.contains("<span>Checked against its sources on <time datetime=\"2026-12-23\">23 December 2026</time></span>"), "{first}");
        assert!(find(&outputs, "tables/first/index.md").contains("1. [The rules (The Office)](https://example.org/rules), read 23 December 2026\n"));
        // The record is a page's list and a table to download, and it says what is waiting.
        let listed = find(&outputs, "sources/index.md");
        assert!(
            listed.contains(
                "- The Office: [The rules](https://example.org/rules). Read on 23 December 2026, in [this copy of the text](https://example.org/rules.txt). \
The SHA-256 of what was read starts `9f86d081884c7d65`. To be read again by 30 June 2027. Used for the count.\n"
            ),
            "{listed}"
        );
        assert!(listed.contains("- A State: [Its holidays](https://example.org/lists). **Not read yet.** Expected to cover: each holiday.\n"), "{listed}");
        assert!(listed.contains("- Its holidays (A State): 2 pages wait for it.\n\nThe addresses of the 2 pages that are waiting: `/` (a shorter page is there for now); `/tables/second/`.\n"), "{listed}");
        assert!(find(&outputs, "data/sources.csv").starts_with(
            "key,publisher,title,address,document,read,again,sha256,covers\r\nrules,The Office,The rules,https://example.org/rules,https://example.org/rules.txt,2026-12-23,2027-06-30,"
        ));

        // A preview shows everything, and says which sources weren't read.
        let mut preview = gated_site(false);
        preview.preview = true;
        let composed = compose(&preview, &kernel, &gated(), &[], &Dating::none()).unwrap();
        assert!(composed.held.is_empty());
        let second = find(&composed.outputs, "tables/second/index.html");
        assert!(second.contains("Its holidays (A State)</a>, not read yet</li>") && !second.contains("Checked against"), "{second}");
        assert!(find(&composed.outputs, "index.html").contains("<h1>Home</h1>"));
        assert!(find(&composed.outputs, "index.html").contains(">Second</a>"));
        assert!(find(&composed.outputs, "sources/index.md").contains("No page is waiting for a source to be read."));

        // Once the source is read, the pages are published. The day is the earliest that any source was read on.
        let composed = compose(&gated_site(true), &kernel, &gated(), &[], &Dating::none()).unwrap();
        assert!(composed.held.is_empty());
        let second = find(&composed.outputs, "tables/second/index.html");
        assert!(second.contains("<span>Checked against its sources on <time datetime=\"2026-12-22\">22 December 2026</time></span>"), "{second}");
        assert!(find(&composed.outputs, "index.html").contains("Start with <a href=\"tables/second/\">the second table</a>"));
        assert!(find(&composed.outputs, "llms.txt").contains("> What the site is."));
        assert!(find(&composed.outputs, "tables/first/index.html").contains("Second table"));
    }

    #[test]
    fn a_page_with_unchecked_wording_waits_too() {
        let kernel = Kernel::empty();
        // Every source is read, and one page still says that some of its wording hasn't been compared.
        let mut list = gated();
        list.push(source("tables/third.md", "Third table", "source: rules\nunchecked: the conditions for the longer count\nunchecked: the example\n", "Third.\n"));
        let composed = compose(&gated_site(true), &kernel, &list, &[], &Dating::none()).unwrap();
        assert_eq!(composed.held.len(), 1);
        assert_eq!(composed.held[0], Held { url: String::from("/tables/third/"), title: String::from("Third table"), waits: Vec::new(), unchecked: 2, has_stand_in: false });
        assert!(!has_path(&composed.outputs, "tables/third/index.html"));
        assert!(!find(&composed.outputs, "sitemap.xml").contains("/tables/third/"));
        let listed = find(&composed.outputs, "sources/index.md");
        assert!(listed.contains("- 1 page has wording that hasn't been compared with its source yet.\n\nThe address of the page that is waiting: `/tables/third/`.\n"), "{listed}");
        // A preview shows the page with its notes above it, and nothing else does.
        let mut preview = gated_site(true);
        preview.preview = true;
        let composed = compose(&preview, &kernel, &list, &[], &Dating::none()).unwrap();
        assert!(composed.held.is_empty());
        let third = find(&composed.outputs, "tables/third/index.html");
        assert!(third.contains("<p>Still to be compared with the source before this page is published: the conditions for the longer count; the example.</p>"), "{third}");
        assert!(!find(&composed.outputs, "tables/first/index.html").contains("Still to be compared"));
        // A stand-in is what is published meanwhile, so it can't be unchecked itself.
        let mut list = gated();
        list.push(source("tables/third.md", "Third table", "unchecked: the example\n", "Third.\n"));
        list.push(source("tables/third.held.md", "Third for now", "unchecked: this too\n", "Soon.\n"));
        let errors = compose(&gated_site(true), &kernel, &list, &[], &Dating::none()).unwrap_err();
        let errors = errors.join("\n");
        assert!(errors.contains("tables/third.held.md: a stand-in can't have unchecked wording itself"), "{errors}");
    }

    fn gate_errors(site: &Site, change: fn(&mut Vec<(String, String)>)) -> String {
        let mut list = gated();
        change(&mut list);
        match compose(site, &Kernel::empty(), &list, &[], &Dating::none()) {
            Ok(_) => String::from("it was built"),
            Err(errors) => errors.join("\n"),
        }
    }

    #[test]
    fn the_gate_refuses_ways_around_it() {
        let site = gated_site(false);
        // A page that is published can't lead to one that is held back.
        let why = gate_errors(&site, |list| list.push(source("more.md", "More", "", "See [the second table](/tables/second/#top).\n")));
        assert!(why.contains("more.md: it links to /tables/second/#top, which is held back until its sources are read"), "{why}");
        // A stand-in can't wait for a source, and needs a page to stand in for.
        let why = gate_errors(&site, |list| list.push(source("tables/second.held.md", "Second for now", "source: lists\n", "Soon.\n")));
        assert!(why.contains("tables/second.held.md: a stand-in can't wait for a source itself, and this one waits for lists"), "{why}");
        let why = gate_errors(&site, |list| list.push(source("other.held.md", "Other for now", "", "Soon.\n")));
        assert!(why.contains("other.held.md: there is no other.md for it to stand in for"), "{why}");
        // A mistake in a stand-in is found even when the stand-in isn't used.
        let read = gated_site(true);
        let why = gate_errors(&read, |list| list.push(source("terms.held.md", "Terms for now", "", "{{nothing}}\n")));
        assert!(why.contains("terms.held.md") && why.contains("nothing is called") || why == "it was built", "{why}");
        // Sources are cited by their keys, which have to be in the record, and the day comes from there.
        let why = gate_errors(&site, |list| list.push(source("more.md", "More", "source: Rules | https://example.org/rules\n", "Text.\n")));
        assert!(why.contains("more.md: the site keeps a record of sources, so put each source there and cite it by its key"), "{why}");
        let why = gate_errors(&site, |list| list.push(source("more.md", "More", "source: unknown\n", "Text.\n")));
        assert!(why.contains("more.md: 'source: unknown' isn't a key in the record of sources"), "{why}");
        let why = gate_errors(&site, |list| list.push(source("more.md", "More", "source: rules\nchecked: 2026-12-01\n", "Text.\n")));
        assert!(why.contains("more.md: leave out 'checked', which comes from the record of sources"), "{why}");
    }

    #[test]
    fn what_is_worked_out_from_the_holidays_waits_for_every_list() {
        let settings = "holidays: data/public-holidays.csv\nholidays_first: 2026-07-01\nholidays_last: 2028-01-31\n\
paydays_first: 2026-07-01\npaydays_last: 2027-11-30\ndue_pages: /due-dates/\n";
        let table = include_str!("fixtures/holidays.csv");
        let mut lines = String::from("key,publisher,title,address,document,read,again,sha256,covers\n");
        let mut read_lines = lines.clone();
        for place in ["act", "nsw", "nt", "qld", "sa", "tas", "vic", "wa"] {
            lines.push_str(&format!("{place}-holidays,A Government,Public holidays,https://example.org/{place},,,,,\n"));
            read_lines.push_str(&format!("{place}-holidays,A Government,Public holidays,https://example.org/{place},,2026-12-23,2027-03-31,{HASH},\n"));
        }
        // The pages that need the test's own figures are left out, as this kernel has the real ones.
        let mut list: Vec<(String, String)> = Vec::new();
        for (file, text) in sources() {
            if file != "tables/first.md" && file != "tables/second.md" {
                list.push((file, text));
            }
        }
        list.push(source("due.md", "Due", "", "Pay on 6 July 2026 and the super is due on {{due 2026-07-06}}.\n"));
        list.push(source("counts.md", "Counts", "", "The year has {{weekday-count 2026-27 wednesday}} Wednesdays.\n"));

        // With no list read, the table is a draft and nothing that comes from it is published.
        let mut site = Site::parse(CONF).unwrap();
        site.sources = Manifest::parse(&lines).unwrap();
        let mut kernel = Kernel::parse(settings, &table.replace(",confirmed,", ",drafted,")).unwrap();
        assert!(kernel.read_sources(&site.sources).is_empty());
        let composed = compose(&site, &kernel, &list, &[], &Dating::none()).unwrap();
        assert_eq!(composed.held.len(), 1);
        assert_eq!(composed.held[0].url, "/due/");
        assert_eq!(composed.held[0].waits.len(), 8);
        let outputs = composed.outputs;
        assert!(find(&outputs, "counts/index.html").contains("The year has 53 Wednesdays."));
        for output in &outputs {
            assert!(!output.path.starts_with("calendars/") && !output.path.starts_with("due/"), "{}", output.path);
            assert!(!output.path.contains("due-dates") && !output.path.contains("holidays") && !output.path.contains("non-business"), "{}", output.path);
        }
        assert!(has_path(&outputs, "data/sources.csv"));

        // A preview has them, as a draft.
        site.preview = true;
        let preview = compose(&site, &kernel, &list, &[], &Dating::none()).unwrap().outputs;
        assert!(find(&preview, "due/index.html").contains("the super is due on Wednesday 15 July 2026."));
        assert!(has_path(&preview, "calendars/weekly-monday.ics") && has_path(&preview, "data/public-holidays.csv"));

        // With every list read and every row confirmed, they are published.
        let mut site = Site::parse(CONF).unwrap();
        site.sources = Manifest::parse(&read_lines).unwrap();
        let mut kernel = Kernel::parse(settings, table).unwrap();
        assert!(kernel.read_sources(&site.sources).is_empty());
        let composed = compose(&site, &kernel, &list, &[], &Dating::none()).unwrap();
        assert!(composed.held.is_empty());
        let due = find(&composed.outputs, "due/index.html");
        assert!(due.contains("the super is due on Wednesday 15 July 2026."), "{due}");
        assert!(due.contains("<span>Checked against its sources on <time datetime=\"2026-12-23\">23 December 2026</time></span>"), "{due}");
        // The page names no source of its own, so what is said of the lists stands alone under the heading.
        assert!(due.contains("<h2 id=\"sources\">Sources</h2>\n<p>To be read again by 31 March 2027: after that day, treat what this page says as unconfirmed.</p>\n</section>"), "{due}");
        site.source_note = String::from("A person read them.");
        let mut kernel = Kernel::parse(&format!("{settings}holidays_page: /counts/\n"), table).unwrap();
        assert!(kernel.read_sources(&site.sources).is_empty());
        let noted = compose(&site, &kernel, &list, &[], &Dating::none()).unwrap().outputs;
        let due = find(&noted, "due/index.md");
        assert!(due.contains("\n## Sources\n\nThe public holidays come from [this site's table of them](https://example.org/counts/), which gives the source of each. A person read them. To be read again by 31 March 2027: after that day, treat what this page says as unconfirmed.\n"), "{due}");
        assert!(!find(&noted, "counts/index.md").contains("## Sources"));
        assert!(Kernel::parse(&format!("{settings}holidays_page: counts\n"), table).is_err());
        assert!(has_path(&composed.outputs, "calendars/non-business-days.ics") && has_path(&composed.outputs, "data/payday-super-due-dates-2026-27.csv"));
    }

    #[test]
    fn a_page_that_is_too_long_is_refused() {
        let site = Site::parse(CONF).unwrap();
        let mut list = sources();
        let mut body = String::new();
        let mut i = 0;
        while i < 1200 {
            body.push_str("A sentence that is repeated to make a very long page.\n\n");
            i += 1;
        }
        list.push(source("tables/long.md", "Long", "", &body));
        assert!(compose(&site, &Kernel::empty(), &list, &[], &Dating::none()).unwrap_err().join("\n").contains("split the page"));
    }

    #[test]
    fn writes_to_disk_and_cleans_only_its_own_folder() {
        let root = format!("{}/ssg-build-test-{}", std::env::temp_dir().display(), std::process::id());
        let site_dir = files::join(&root, "site");
        files::write(&files::join(&site_dir, "site.conf"), CONF).unwrap();
        for (file, text) in sources() {
            files::write(&files::join(&files::join(&site_dir, "pages"), &file), &text).unwrap();
        }
        files::write_bytes(&files::join(&site_dir, "static/img/logo.bin"), &[0, 255]).unwrap();
        let out_dir = files::join(&root, "out");
        let options = Options { site_dir: site_dir.clone(), out_dir: out_dir.clone(), base_url: String::new(), canonical_base: String::new(), accept: None, preview: false };
        let report = build(&options).unwrap();
        assert_eq!(report.pages, 7);
        assert_eq!(report.files, 26);
        assert!(files::is_file(&files::join(&out_dir, "tables/first/index.html")));
        assert_eq!(files::read_bytes(&files::join(&out_dir, "img/logo.bin")).unwrap(), vec![0, 255]);

        assert!(report.warnings[0].contains("no pages.lock"));
        // Accepting records the pages, and then a change without a new date stops the build.
        let accepting = Options { site_dir: site_dir.clone(), out_dir: out_dir.clone(), base_url: String::new(), canonical_base: String::new(), accept: Some(Date::parse("2026-12-23").unwrap()), preview: false };
        let accepted = build(&accepting).unwrap();
        assert!(accepted.warnings.is_empty());
        assert!(accepted.accepted.contains(&String::from("new: /tables/first/")) && accepted.accepted.contains(&String::from("new: site.conf")));
        assert!(build(&accepting).unwrap().accepted.is_empty());
        assert!(files::read(&files::join(&site_dir, "pages.lock")).unwrap().contains("  2026-12-23  /tables/first/\n"));
        assert!(build(&options).unwrap().warnings.is_empty());
        // The settings have a mark of their own, since what they say is on every page.
        let conf = files::join(&site_dir, "site.conf");
        let settings = files::read(&conf).unwrap();
        files::write(&conf, &format!("{settings}\n# A note.\n")).unwrap();
        assert!(build(&options).unwrap_err().contains("site.conf or kernel.conf has changed"));
        assert_eq!(build(&accepting).unwrap().accepted, vec![String::from("changed since 2026-12-23: site.conf")]);
        files::write(&conf, &settings).unwrap();
        build(&accepting).unwrap();
        let one = Mark { url: String::from("/a/"), updated: String::from("2026-12-01"), hash: String::from("1") };
        let two = Mark { url: String::from("/a/"), updated: String::from("2026-12-02"), hash: String::from("2") };
        assert_eq!(differences(&[one.clone()], &[two.clone()]), vec![String::from("changed since 2026-12-01: /a/")]);
        assert_eq!(differences(&[one.clone()], &[]), vec![String::from("gone: /a/")]);
        assert!(differences(&[one.clone()], &[one]).is_empty());
        let terms = files::join(&site_dir, "pages/terms.md");
        let original = files::read(&terms).unwrap();
        files::write(&terms, &original.replace("Be kind.", "Be very kind.")).unwrap();
        assert!(build(&options).unwrap_err().contains("/terms/: the page changed but 'updated' still says"));
        files::write(&terms, &original).unwrap();

        // A second build removes what the first left behind.
        files::write(&files::join(&out_dir, "stale/index.html"), "old").unwrap();
        let again = build(&options).unwrap();
        assert_eq!(again.digest, report.digest);
        assert!(!files::is_file(&files::join(&out_dir, "stale/index.html")));

        // A mirror's pages name the main site as the original.
        // A preview needs no day, writes nothing to the lock, and says on every page what it is.
        let preview_dir = files::join(&root, "preview");
        let locked = files::read(&files::join(&site_dir, "pages.lock")).unwrap();
        let preview = Options { site_dir: site_dir.clone(), out_dir: preview_dir.clone(), base_url: String::new(), canonical_base: String::new(), accept: None, preview: true };
        build(&preview).unwrap();
        assert_eq!(files::read(&files::join(&site_dir, "pages.lock")).unwrap(), locked);
        assert!(files::read(&files::join(&preview_dir, "index.html")).unwrap().contains("Preview, not published."));
        assert!(files::read(&files::join(&preview_dir, "robots.txt")).unwrap().contains("Disallow: /"));

        let mirror = Options { site_dir: site_dir.clone(), out_dir: out_dir.clone(), base_url: String::from("https://mirror.example"), canonical_base: String::from("https://example.org"), accept: None, preview: false };
        build(&mirror).unwrap();
        let page = files::read(&files::join(&out_dir, "tables/first/index.html")).unwrap();
        assert!(page.contains("<link rel=\"canonical\" href=\"https://example.org/tables/first/\">"));
        assert!(files::read(&files::join(&out_dir, "robots.txt")).unwrap().contains("Sitemap: https://mirror.example/sitemap.xml"));

        // A folder with someone else's files is never removed.
        let other = files::join(&root, "other");
        files::write(&files::join(&other, "precious.txt"), "keep").unwrap();
        let wrong = Options { site_dir: site_dir.clone(), out_dir: other.clone(), base_url: String::new(), canonical_base: String::new(), accept: None, preview: false };
        assert!(build(&wrong).unwrap_err().contains("left alone"));
        assert_eq!(files::read(&files::join(&other, "precious.txt")).unwrap(), "keep");
        let itself = Options { site_dir: site_dir.clone(), out_dir: site_dir.clone(), base_url: String::new(), canonical_base: String::new(), accept: None, preview: false };
        assert!(build(&itself).is_err());
        assert!(files::is_file(&files::join(&site_dir, "site.conf")));

        files::remove_all(&root).unwrap();
    }
}

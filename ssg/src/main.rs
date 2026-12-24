mod address;
mod build;
mod calendar;
mod config;
mod csv;
mod data;
mod date;
mod escape;
mod feeds;
mod files;
mod highlight;
mod ical;
mod json;
mod kernel;
mod keccak;
mod markdown;
mod page;
mod payday;
mod qr;
mod sha256;
mod site;
mod sources;
mod support;
mod template;

use std::process::ExitCode;

const USAGE: &str = "usage:
  ssg build SITE OUT [--base-url URL] [--canonical-base URL] [--accept YYYY-MM-DD] [--preview]
      Builds the site whose settings and pages are in the folder SITE, and writes it to the folder OUT.
      A page that rests on a source that SITE/sources.csv doesn't record as read is left out.
      --base-url        the address the copy will be served from, if not the one in site.conf
      --canonical-base  the address of the original, which a copy's pages name as their source
      --accept          give today's date: new and changed pages are dated with it and recorded in
                        SITE/pages.lock, which later builds check every page against
      --preview         build the pages that wait for a source too, to look at them: every page is
                        marked as a draft that search engines should leave alone, and pages.lock
                        isn't written
  ssg address-check KIND TEXT
      Checks a payment address as the build does. KIND is one of the kinds that site.conf accepts.
  ssg qr-text LEVEL TEXT
      Draws a QR code as text. LEVEL is L, M, Q or H.
  ssg qr-capacities
      Lists how many bytes each version of QR code holds at each level.
";

fn build_command(args: &[String]) -> ExitCode {
    let mut places: Vec<String> = Vec::new();
    let mut base_url = String::new();
    let mut canonical_base = String::new();
    let mut accept: Option<date::Date> = None;
    let mut preview = false;
    let mut i = 0;
    while i < args.len() {
        let arg = args[i].as_str();
        if arg == "--base-url" || arg == "--canonical-base" || arg == "--accept" {
            if i + 1 >= args.len() {
                eprintln!("{arg} needs a value after it");
                return ExitCode::FAILURE;
            }
            let value = args[i + 1].clone();
            if arg == "--base-url" {
                base_url = value;
            } else if arg == "--canonical-base" {
                canonical_base = value;
            } else {
                accept = match date::Date::parse(&value) {
                    Some(day) => Some(day),
                    None => {
                        eprintln!("--accept takes today's date, like 2026-12-23, not '{value}'");
                        return ExitCode::FAILURE;
                    }
                };
            }
            i += 2;
            continue;
        }
        if arg == "--preview" {
            preview = true;
            i += 1;
            continue;
        }
        if arg.starts_with("--") {
            eprintln!("'{arg}' isn't an option of build\n\n{USAGE}");
            return ExitCode::FAILURE;
        }
        places.push(args[i].clone());
        i += 1;
    }
    if places.len() != 2 {
        eprintln!("build takes two folders: the site and where to write it\n\n{USAGE}");
        return ExitCode::FAILURE;
    }
    let options = build::Options { site_dir: places[0].clone(), out_dir: places[1].clone(), base_url, canonical_base, accept, preview };
    match build::build(&options) {
        Ok(report) => {
            for warning in &report.warnings {
                eprintln!("warning: {warning}");
            }
            for line in &report.accepted {
                println!("accepted: {line}");
            }
            println!("built {} pages ({} files, {} bytes) in {}", report.pages, report.files, report.bytes, options.out_dir);
            if report.held > 0 {
                println!("held back {} pages that rest on a source that hasn't been read", report.held);
            }
            println!("digest {}", report.digest);
            ExitCode::SUCCESS
        }
        Err(why) => {
            eprintln!("{why}");
            ExitCode::FAILURE
        }
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    if args.len() >= 2 && args[1] == "build" {
        return build_command(&args[2..]);
    }
    if args.len() >= 4 && args[1] == "address-check" {
        match address::check(&args[2], &args[3]) {
            Ok(checked) => {
                println!("ok\t{}\t{}\t{}\t{}", checked.address, checked.uri, checked.qr_text, checked.form);
                return ExitCode::SUCCESS;
            }
            Err(why) => {
                println!("refused\t{why}");
                return ExitCode::FAILURE;
            }
        }
    }
    if args.len() >= 2 && args[1] == "qr-capacities" {
        for version in 1..41 {
            println!(
                "{version} {} {} {} {}",
                qr::capacity(version, qr::Level::Low),
                qr::capacity(version, qr::Level::Medium),
                qr::capacity(version, qr::Level::Quartile),
                qr::capacity(version, qr::Level::High)
            );
        }
        return ExitCode::SUCCESS;
    }
    if args.len() >= 4 && args[1] == "qr-text" {
        let level = match args[2].as_str() {
            "L" => qr::Level::Low,
            "Q" => qr::Level::Quartile,
            "H" => qr::Level::High,
            _ => qr::Level::Medium,
        };
        match qr::encode(args[3].as_bytes(), level) {
            Some(code) => {
                println!("version={} mask={} level={:?}", code.version, code.mask, code.level);
                print!("{}", qr::text(&code));
                return ExitCode::SUCCESS;
            }
            None => {
                eprintln!("too long for a QR code");
                return ExitCode::FAILURE;
            }
        }
    }
    eprint!("{USAGE}");
    ExitCode::FAILURE
}

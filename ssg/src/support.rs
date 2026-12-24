//! The ways to pay that a page shows: each address as text, as a link for a wallet and as a QR code.
//!
//! Everything here is made when the site is built. A page has no script, calls no payment service and
//! learns nothing about who pays.

use crate::escape;
use crate::markdown::Block;
use crate::qr;
use crate::site::Site;

/// What a kind of address is called on a page.
pub fn title(kind: &str) -> &'static str {
    match kind {
        "bitcoin" => "Bitcoin",
        "silent-payment" => "Bitcoin silent payment",
        "lightning" => "Bitcoin Lightning",
        "monero" => "Monero",
        "ethereum" => "Ethereum",
        "litecoin" => "Litecoin",
        _ => "Other",
    }
}

/// One line on what a payer should know about a kind of address.
pub fn note(kind: &str) -> &'static str {
    match kind {
        "bitcoin" => "An ordinary on-chain address, which any Bitcoin wallet or exchange can pay. Payments on the Bitcoin chain are public: anyone can see what this address has received.",
        "silent-payment" => "One address that stays the same, while each payment lands on a fresh address that only the receiver can link to it. It needs a wallet that supports BIP 352.",
        "lightning" => "For small amounts with low fees, from a Lightning wallet.",
        "monero" => "Private by default: amounts and addresses aren't public.",
        "ethereum" => "An account on Ethereum's main network. Check the network before you send.",
        "litecoin" => "An on-chain Litecoin address.",
        _ => "",
    }
}

/// The addresses of the site, as a block for a page.
pub fn block(site: &Site) -> Block {
    let mut html = String::new();
    let mut markdown = String::new();
    if !site.tips.is_empty() {
        html.push_str("<div class=\"tips\">\n");
        for tip in &site.tips {
            let checked = &tip.checked;
            let name = title(&tip.kind);
            let id = format!("pay-{}", escape::slug(&tip.kind));
            html.push_str(&format!("<section class=\"tip\" aria-labelledby=\"{id}\">\n<h3 id=\"{id}\">{name}</h3>\n"));
            // The code holds exactly what the link does, so a phone's camera and a click lead to the same payment.
            if let Some(code) = qr::encode(checked.qr_text.as_bytes(), qr::Level::Medium) {
                html.push_str(&format!("<a class=\"qr\" href=\"{}\">", escape::html(&checked.uri)));
                html.push_str(&qr::svg(&code, 4, &format!("QR code of the {name} address")));
                html.push_str("</a>\n");
            }
            html.push_str(&format!("<p class=\"address\"><code>{}</code></p>\n", escape::html(&checked.address)));
            html.push_str(&format!(
                "<p>{} <a href=\"{}\">Open in a wallet</a>. Kind: {}.</p>\n",
                escape::html(note(&tip.kind)),
                escape::html(&checked.uri),
                escape::html(&checked.form)
            ));
            html.push_str("</section>\n");
            markdown.push_str(&format!("### {name}\n\n`{}`\n\n{} [Open in a wallet]({}). Kind: {}.\n\n", checked.address, note(&tip.kind), checked.uri, checked.form));
        }
        html.push_str("</div>");
    }
    // A mirror shows no link to a checkout, as some hosts allow a link for gifts but not a shop.
    if !site.is_mirror() {
        for shop in &site.shops {
            if !html.is_empty() {
                html.push('\n');
            }
            html.push_str(&format!(
                "<p><a class=\"button\" href=\"{}\" rel=\"noopener noreferrer\">{}</a></p>",
                escape::html(&shop.target),
                escape::html(&shop.title)
            ));
            markdown.push_str(&format!("[{}]({})\n\n", shop.title, shop.target));
        }
    }
    if html.is_empty() {
        html.push_str("<p>No way to pay has been published yet.</p>");
        markdown.push_str("No way to pay has been published yet.\n");
    }
    // One line feed ends the block, however many parts it has.
    while markdown.ends_with("\n\n") {
        markdown.pop();
    }
    Block::Html { html, markdown }
}

/// The addresses as plain text, a line each of the kind and the address.
pub fn address_file(site: &Site) -> String {
    let mut out = String::new();
    for tip in &site.tips {
        out.push_str(&format!("{} {}\n", tip.kind, tip.checked.address));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEAD: &str = "name: Example\ntagline: T\ndescription: D\nbase_url: https://example.org\n";

    #[test]
    fn shows_each_kind() {
        let site = Site::parse(&format!(
            "{HEAD}tip: bitcoin | bc1qar0srrr7xfkvy5l643lydnw9re59gtzzwf5mdq\n\
tip: silent-payment | sp1qqgste7k9hx0qftg6qmwlkqtwuy6cycyavzmzj85c6qdfhjdpdjtdgqjuexzk6murw56suy3e0rd2cgqvycxttddwsvgxe2usfpxumr70xc9pkqwv\n\
shop: Support <us> | https://shop.example/x?a=1&b=2\n"
        ))
        .unwrap();
        let (html, markdown) = match block(&site) {
            Block::Html { html, markdown } => (html, markdown),
            _ => panic!("not generated markup"),
        };
        assert!(html.starts_with("<div class=\"tips\">\n<section class=\"tip\" aria-labelledby=\"pay-bitcoin\">\n<h3 id=\"pay-bitcoin\">Bitcoin</h3>\n<a class=\"qr\" href=\"bitcoin:bc1qar0srrr7xfkvy5l643lydnw9re59gtzzwf5mdq\"><svg "), "{html}");
        assert!(html.contains("<p class=\"address\"><code>bc1qar0srrr7xfkvy5l643lydnw9re59gtzzwf5mdq</code></p>"));
        assert!(html.contains("<h3 id=\"pay-silent-payment\">Bitcoin silent payment</h3>"));
        assert!(html.contains("href=\"bitcoin:?sp=sp1qqgste7k9"));
        assert!(html.contains("<p><a class=\"button\" href=\"https://shop.example/x?a=1&amp;b=2\" rel=\"noopener noreferrer\">Support &lt;us&gt;</a></p>"));
        assert_eq!(html.matches("<svg").count(), 2);
        assert!(
            markdown.starts_with("### Bitcoin\n\n`bc1qar0srrr7xfkvy5l643lydnw9re59gtzzwf5mdq`\n\nAn ordinary on-chain address, which any Bitcoin wallet or exchange can pay."),
            "{markdown}"
        );
        assert!(markdown.contains("Payments on the Bitcoin chain are public: anyone can see what this address has received. [Open in a wallet](bitcoin:bc1qar0srrr7xfkvy5l643lydnw9re59gtzzwf5mdq). Kind: native SegWit (P2WPKH).\n\n### Bitcoin silent payment\n\n`sp1qqgste7k9"), "{markdown}");
        assert!(markdown.ends_with("[Support <us>](https://shop.example/x?a=1&b=2)\n") && !markdown.ends_with("\n\n"));
        assert_eq!(address_file(&site), "bitcoin bc1qar0srrr7xfkvy5l643lydnw9re59gtzzwf5mdq\nsilent-payment sp1qqgste7k9hx0qftg6qmwlkqtwuy6cycyavzmzj85c6qdfhjdpdjtdgqjuexzk6murw56suy3e0rd2cgqvycxttddwsvgxe2usfpxumr70xc9pkqwv\n");
    }

    #[test]
    fn a_mirror_has_no_shop_and_an_empty_site_says_so() {
        let mirror = Site::parse(&format!("{HEAD}canonical_base: https://main.example\nshop: Support | https://shop.example/x\n")).unwrap();
        assert_eq!(
            block(&mirror),
            Block::Html { html: String::from("<p>No way to pay has been published yet.</p>"), markdown: String::from("No way to pay has been published yet.\n") }
        );
    }
}

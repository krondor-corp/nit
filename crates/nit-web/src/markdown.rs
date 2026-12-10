//! Messages as Markdown, safely.
//!
//! What is said in a thread comes from you, from agents, and from GitHub
//! reviewers, any of whom may write HTML. So no HTML in a message is
//! kept as HTML: it is shown as the text it is. A link or image goes
//! only to `http`, `https` or `mailto` (or within the page); any other
//! (`javascript:`, `data:`) is dropped to its text. The page's CSP runs
//! no inline script whatever this lets through.

use pulldown_cmark::{html, CowStr, Event, Options, Parser, Tag};

/// `markdown` as HTML that is safe to put in the page.
pub fn to_html(markdown: &str) -> String {
    let options =
        Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS;
    let events = Parser::new_ext(markdown, options).map(|event| match event {
        Event::Html(raw) | Event::InlineHtml(raw) => Event::Text(raw),
        Event::Start(Tag::Link {
            link_type,
            dest_url,
            title,
            id,
        }) => Event::Start(Tag::Link {
            link_type,
            dest_url: safe(dest_url),
            title,
            id,
        }),
        Event::Start(Tag::Image {
            link_type,
            dest_url,
            title,
            id,
        }) => Event::Start(Tag::Image {
            link_type,
            dest_url: safe(dest_url),
            title,
            id,
        }),
        other => other,
    });
    let mut out = String::new();
    html::push_html(&mut out, events);
    out
}

/// `url` if it goes somewhere harmless, else nowhere.
fn safe(url: CowStr<'_>) -> CowStr<'_> {
    let lower = url.trim().to_ascii_lowercase();
    let scheme = lower.split_once(':').map(|(scheme, _)| scheme);
    let harmless = match scheme {
        // No scheme before any `/`, `?` or `#`: a path, within the page.
        Some(scheme) if scheme.contains(['/', '?', '#']) => true,
        Some(scheme) => matches!(scheme, "http" | "https" | "mailto"),
        None => true,
    };
    match harmless {
        true => url,
        false => CowStr::Borrowed(""),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reviewer_s_html_is_shown_as_text_not_run() {
        let html = to_html("look <img src=x onerror=alert(1)> here\n\n<script>alert(1)</script>");
        assert!(!html.contains("<img"), "{html}");
        assert!(!html.contains("<script"), "{html}");
        assert!(html.contains("&lt;img"), "{html}");
    }

    #[test]
    fn links_go_to_the_web_and_nowhere_else() {
        let web = to_html("[pr](https://github.com/k/app/pull/3)");
        assert!(
            web.contains(r#"href="https://github.com/k/app/pull/3""#),
            "{web}"
        );
        for bad in [
            "javascript:alert(1)",
            "JaVaScRiPt:alert(1)",
            "data:text/html,x",
        ] {
            let html = to_html(&format!("[x]({bad})"));
            assert!(html.contains(r#"href="""#), "{bad}: {html}");
        }
        let within = to_html("[readme](docs/README.md#top)");
        assert!(within.contains(r#"href="docs/README.md#top""#), "{within}");
    }

    #[test]
    fn what_agents_write_reads_as_markdown() {
        let html = to_html(
            "Done:\n\n- `make check` passes\n- fixed **two** bugs\n\n```rust\nfn x() {}\n```",
        );
        assert!(
            html.contains("<li><code>make check</code> passes</li>"),
            "{html}"
        );
        assert!(html.contains("<strong>two</strong>"), "{html}");
        assert!(
            html.contains("<pre><code class=\"language-rust\">"),
            "{html}"
        );
    }
}

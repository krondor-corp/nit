//! Markdown → HTML for the editor's preview, made safe to put in the page.
//!
//! Documents are written by people and by agents, and the preview sets
//! the result as HTML. So anything in the source that would be *markup*
//! rather than Markdown is shown as text, and a link or image can only
//! point somewhere harmless.

use pulldown_cmark::{html, CowStr, Event, Options, Parser, Tag};

/// Render `source` as HTML that carries no markup of its own.
pub fn render(source: &str) -> String {
    let options =
        Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS;
    let events = Parser::new_ext(source, options).map(|event| match event {
        // Raw HTML in the document is text, not markup.
        Event::Html(raw) | Event::InlineHtml(raw) => Event::Text(raw),
        Event::Start(Tag::Link {
            link_type,
            dest_url,
            title,
            id,
        }) => Event::Start(Tag::Link {
            link_type,
            dest_url: safe_url(dest_url),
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
            dest_url: safe_url(dest_url),
            title,
            id,
        }),
        other => other,
    });
    let mut out = String::new();
    html::push_html(&mut out, events);
    out
}

/// `url` if it is http(s), mail, an anchor or a relative path; else `#`.
/// That rules out `javascript:` and `data:` in any spelling.
fn safe_url(url: CowStr<'_>) -> CowStr<'_> {
    let lower = url.trim_start().to_ascii_lowercase();
    let scheme = lower
        .split_once(':')
        .map(|(scheme, _)| scheme)
        .filter(|s| !s.contains('/') && !s.contains('?') && !s.contains('#'));
    match scheme {
        None | Some("http") | Some("https") | Some("mailto") => url,
        Some(_) => CowStr::Borrowed("#"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn markdown_becomes_html() {
        let html = render("# Title\n\nSome **bold** text and `code`.\n\n- one\n- two\n");
        assert!(html.contains("<h1>Title</h1>"), "{html}");
        assert!(html.contains("<strong>bold</strong>"), "{html}");
        assert!(html.contains("<code>code</code>"), "{html}");
        assert!(html.contains("<li>one</li>"), "{html}");
    }

    #[test]
    fn tables_and_task_lists_render() {
        let html = render("| a | b |\n|---|---|\n| 1 | 2 |\n\n- [x] done\n");
        assert!(html.contains("<table>"), "{html}");
        assert!(html.contains("type=\"checkbox\""), "{html}");
    }

    #[test]
    fn html_in_a_document_is_shown_as_text_never_as_markup() {
        // A document is written by people and by agents; the preview must
        // not run or render what it carries.
        for hostile in [
            "<script>alert(1)</script>",
            "<img src=x onerror=\"alert(1)\">",
            "text <b onmouseover=\"alert(1)\">inline</b> text",
            "<iframe src=\"https://evil.example\"></iframe>",
            "<style>body{display:none}</style>",
        ] {
            let html = render(hostile);
            for tag in ["<script", "<img", "<b ", "<iframe", "<style"] {
                assert!(!html.contains(tag), "{hostile:?} -> {html}");
            }
            assert!(html.contains("&lt;"), "{hostile:?} -> {html}");
        }
    }

    #[test]
    fn a_link_can_only_go_somewhere_harmless() {
        for (source, expected) in [
            (
                "[x](https://example.com/a)",
                "href=\"https://example.com/a\"",
            ),
            ("[x](http://example.com)", "href=\"http://example.com\""),
            (
                "[x](mailto:ada@example.com)",
                "href=\"mailto:ada@example.com\"",
            ),
            ("[x](/docs/skills/a.md)", "href=\"/docs/skills/a.md\""),
            ("[x](other.md#part)", "href=\"other.md#part\""),
            ("[x](#part)", "href=\"#part\""),
            ("[x](javascript:alert(1))", "href=\"#\""),
            ("[x](JaVaScRiPt:alert(1))", "href=\"#\""),
            (
                "[x](data:text/html,<script>alert(1)</script>)",
                "href=\"#\"",
            ),
            ("[x](vbscript:msgbox(1))", "href=\"#\""),
        ] {
            let html = render(source);
            assert!(html.contains(expected), "{source} -> {html}");
        }
    }

    #[test]
    fn an_image_source_is_held_to_the_same_rule() {
        let html = render("![alt](javascript:alert(1))");
        assert!(html.contains("src=\"#\""), "{html}");
        let html = render("![alt](https://example.com/a.png)");
        assert!(html.contains("src=\"https://example.com/a.png\""), "{html}");
    }

    #[test]
    fn a_colon_later_in_a_relative_link_is_not_a_scheme() {
        // `a/b:c` and `?q=a:b` are paths and queries, not `a/b` schemes.
        for relative in ["notes/a:b.md", "page?time=10:30", "page#a:b"] {
            let html = render(&format!("[x]({relative})"));
            assert!(html.contains(&format!("href=\"{relative}\"")), "{html}");
        }
    }
}

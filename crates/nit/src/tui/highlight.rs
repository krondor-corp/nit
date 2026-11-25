//! Syntax highlighting for the diff pane, with syntect's own grammars
//! and a dark theme, picked by each file's name.

use std::path::Path;

use ratatui::style::{Color, Style};
use ratatui::text::Span;
use syntect::easy::HighlightLines;
use syntect::highlighting::{Theme, ThemeSet};
use syntect::parsing::{SyntaxReference, SyntaxSet};

use crate::tui::diff::Row;

/// The theme the code is coloured with.
const THEME: &str = "base16-ocean.dark";
/// Past this many rows a diff is shown uncoloured: highlighting is done
/// once, when it loads, and should not hold the screen up.
const MOST_ROWS: usize = 20_000;

pub struct Highlighter {
    syntaxes: SyntaxSet,
    theme: Theme,
}

impl Default for Highlighter {
    /// syntect's grammars and [`THEME`]: loaded once, as the TUI starts.
    fn default() -> Self {
        let mut themes = ThemeSet::load_defaults();
        Self {
            syntaxes: SyntaxSet::load_defaults_newlines(),
            theme: themes.themes.remove(THEME).unwrap_or_default(),
        }
    }
}

impl Highlighter {
    /// Each row's code, coloured: empty for a row that isn't code. Each
    /// file is read in order from its first row, so a construct that
    /// spans lines (a block comment) is coloured as one.
    pub fn rows(&self, rows: &[Row]) -> Vec<Vec<Span<'static>>> {
        if rows.len() > MOST_ROWS {
            return rows.iter().map(|row| plain(&row.text)).collect();
        }
        let mut file: Option<(&str, HighlightLines)> = None;
        rows.iter()
            .map(|row| {
                let Some(path) = row.path.as_deref().filter(|_| row.is_line()) else {
                    return Vec::new();
                };
                if file.as_ref().is_none_or(|(at, _)| *at != path) {
                    file = Some((path, HighlightLines::new(self.syntax(path), &self.theme)));
                }
                let (_, lines) = file.as_mut().expect("set just above");
                let line = format!("{}\n", row.text);
                match lines.highlight_line(&line, &self.syntaxes) {
                    Ok(parts) => parts
                        .into_iter()
                        .map(|(style, text)| {
                            let fg = style.foreground;
                            Span::styled(
                                text.trim_end_matches('\n').to_string(),
                                Style::new().fg(Color::Rgb(fg.r, fg.g, fg.b)),
                            )
                        })
                        .collect(),
                    Err(_) => plain(&row.text),
                }
            })
            .collect()
    }

    /// The grammar for a file, by its whole name (`Makefile`) or its
    /// extension; plain text when neither is known.
    fn syntax(&self, path: &str) -> &SyntaxReference {
        let path = Path::new(path);
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        let extension = path.extension().and_then(|x| x.to_str()).unwrap_or("");
        self.syntaxes
            .find_syntax_by_extension(name)
            .or_else(|| self.syntaxes.find_syntax_by_extension(extension))
            .unwrap_or_else(|| self.syntaxes.find_syntax_plain_text())
    }
}

fn plain(text: &str) -> Vec<Span<'static>> {
    vec![Span::raw(text.to_string())]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tui::diff::Diff;

    #[test]
    fn code_is_coloured_by_its_file_s_language_and_nothing_else_is() {
        let diff = Diff::parse(
            "\
diff --git a/src/main.rs b/src/main.rs
--- a/src/main.rs
+++ b/src/main.rs
@@ -1 +1 @@
-fn main() {}
+fn main() { println!(\"hi\"); }
",
        );
        let coloured = Highlighter::default().rows(diff.rows());
        assert_eq!(coloured.len(), diff.rows().len());
        // The worker, file and hunk rows have no code.
        assert!(coloured[..3].iter().all(Vec::is_empty));
        let added = &coloured[4];
        let text: String = added.iter().map(|span| span.content.as_ref()).collect();
        assert_eq!(text, "fn main() { println!(\"hi\"); }");
        // Rust's grammar splits it into more than one colour.
        assert!(added.len() > 1, "{added:?}");
    }
}

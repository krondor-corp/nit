//! [`Screen`] — the terminal while the TUI has it: raw, on the alternate
//! screen, and given back as it was however the TUI ends, a panic
//! included.

use std::io::{self, Stdout, Write};
use std::panic;

use ratatui::backend::CrosstermBackend;
use ratatui::crossterm::execute;
use ratatui::crossterm::terminal::{
    disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen,
};
use ratatui::Terminal;

use base64::engine::general_purpose::STANDARD;
use base64::Engine;

pub struct Screen {
    pub terminal: Terminal<CrosstermBackend<Stdout>>,
}

impl Screen {
    pub fn enter() -> io::Result<Self> {
        // A panic prints over a terminal given back, not a raw one.
        let report = panic::take_hook();
        panic::set_hook(Box::new(move |info| {
            let _ = leave();
            report(info);
        }));
        take()?;
        Ok(Self {
            terminal: Terminal::new(CrosstermBackend::new(io::stdout()))?,
        })
    }

    /// Give the terminal to something else (your editor, a session) while
    /// `then` runs, and take it back after.
    pub fn lend<T>(&mut self, then: impl FnOnce() -> T) -> io::Result<T> {
        leave()?;
        let result = then();
        take()?;
        self.terminal.clear()?;
        Ok(result)
    }

    /// Put `text` on the clipboard of whoever is at this terminal (OSC
    /// 52): it travels with the screen, over ssh or a multiplexer, so it
    /// needs nothing installed where nit runs. A terminal that won't take
    /// it ignores it.
    pub fn copy(&mut self, text: &str) -> io::Result<()> {
        let backend = self.terminal.backend_mut();
        write!(backend, "\x1b]52;c;{}\x07", STANDARD.encode(text))?;
        Write::flush(backend)
    }
}

impl Drop for Screen {
    fn drop(&mut self) {
        let _ = leave();
    }
}

fn take() -> io::Result<()> {
    enable_raw_mode()?;
    execute!(io::stdout(), EnterAlternateScreen)
}

fn leave() -> io::Result<()> {
    disable_raw_mode()?;
    execute!(io::stdout(), LeaveAlternateScreen)
}

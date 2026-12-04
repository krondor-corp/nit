//! Keys: vim's where vim has one. What each key does is [`Action`]; the
//! help screen ([`HELP`]) is the same table, read by a person. What a key
//! means can depend on where you are (`c` starts a thread on a worker's
//! diff, and replies inside one); `App::handle` decides.

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

/// Something a key asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Quit,
    Help,
    Down,
    Up,
    HalfPageDown,
    HalfPageUp,
    Top,
    Bottom,
    NextFile,
    PrevFile,
    /// Go into what is under the cursor: a thread, a message's changes.
    Open,
    /// Leave a selection, or go back up.
    Back,
    /// Start or end selecting lines.
    Select,
    /// Write: a new thread, or the next message in the one you are in.
    Comment,
    Resolve,
    Ignore,
    /// Start a review, or send the open one.
    Review,
    /// Look again: a new snapshot of the worker.
    Update,
    /// Open the worker's session in its multiplexer.
    Session,
    /// Open the worker's PR in the browser.
    OpenPr,
    /// Choose the repo the TUI is on.
    Repos,
    /// Start a worker in it: a task, or one of its issues.
    NewWork,
    /// In new work: the next agent to start it with.
    Agent,
    NextWorker,
    PrevWorker,
    /// The repo's nth worker, from 1.
    Worker(usize),
    /// The worker's whole diff, from its base to now.
    WorkerDiff,
    /// The next way to sort threads.
    Sort,
}

/// The help screen: keys, and what they do.
pub const HELP: &[(&str, &str)] = &[
    ("j k", "down, up"),
    ("ctrl-d ctrl-u", "half a page down, up"),
    ("g G", "top, bottom"),
    ("tab shift-tab", "next, previous worker"),
    ("1-9", "the worker with that number"),
    ("enter l", "into a thread; into a message's changes"),
    ("esc h", "leave a selection, or go back"),
    ("c", "write: a new thread on a worker, a reply in a thread"),
    ("v", "select lines (c then quotes them)"),
    ("x", "resolve the thread"),
    ("i", "ignore the thread"),
    ("s", "sort threads: by state, or most recent"),
    ("d", "the worker's whole diff, base to now"),
    ("] [", "next, previous file"),
    ("R", "start a review on the worker's diff, or send it"),
    ("u", "look again (a new snapshot)"),
    ("o", "open the worker's session"),
    ("P", "open the worker's PR in your browser"),
    ("S", "new work: a task, or one of the repo's issues"),
    ("a", "in new work: which agent starts it"),
    ("p", "choose the repo"),
    ("?", "this help"),
    ("q", "quit"),
];

/// What `key` asks for, if anything.
pub fn action(key: KeyEvent) -> Option<Action> {
    let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
    Some(match key.code {
        KeyCode::Char('c') if ctrl => Action::Quit,
        KeyCode::Char('d') if ctrl => Action::HalfPageDown,
        KeyCode::Char('u') if ctrl => Action::HalfPageUp,
        _ if ctrl => return None,
        KeyCode::Char('q') => Action::Quit,
        KeyCode::Char('?') => Action::Help,
        KeyCode::Tab => Action::NextWorker,
        KeyCode::BackTab => Action::PrevWorker,
        KeyCode::Char(n @ '1'..='9') => Action::Worker(n as usize - '0' as usize),
        KeyCode::Char('j') | KeyCode::Down => Action::Down,
        KeyCode::Char('k') | KeyCode::Up => Action::Up,
        KeyCode::PageDown => Action::HalfPageDown,
        KeyCode::PageUp => Action::HalfPageUp,
        KeyCode::Char('g') | KeyCode::Home => Action::Top,
        KeyCode::Char('G') | KeyCode::End => Action::Bottom,
        KeyCode::Char(']') => Action::NextFile,
        KeyCode::Char('[') => Action::PrevFile,
        KeyCode::Enter | KeyCode::Char('l') | KeyCode::Right => Action::Open,
        KeyCode::Esc | KeyCode::Char('h') | KeyCode::Left => Action::Back,
        KeyCode::Char('v') => Action::Select,
        KeyCode::Char('c') => Action::Comment,
        KeyCode::Char('x') => Action::Resolve,
        KeyCode::Char('i') => Action::Ignore,
        KeyCode::Char('s') => Action::Sort,
        KeyCode::Char('d') => Action::WorkerDiff,
        KeyCode::Char('R') => Action::Review,
        KeyCode::Char('u') => Action::Update,
        KeyCode::Char('o') => Action::Session,
        KeyCode::Char('P') => Action::OpenPr,
        KeyCode::Char('p') => Action::Repos,
        KeyCode::Char('S') => Action::NewWork,
        KeyCode::Char('a') => Action::Agent,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }

    fn ctrl(c: char) -> KeyEvent {
        KeyEvent::new(KeyCode::Char(c), KeyModifiers::CONTROL)
    }

    #[test]
    fn vim_keys_move_and_control_keys_page() {
        assert_eq!(action(key(KeyCode::Char('j'))), Some(Action::Down));
        assert_eq!(action(key(KeyCode::Char('k'))), Some(Action::Up));
        assert_eq!(action(ctrl('d')), Some(Action::HalfPageDown));
        assert_eq!(action(ctrl('u')), Some(Action::HalfPageUp));
        assert_eq!(action(ctrl('c')), Some(Action::Quit));
    }

    #[test]
    fn a_control_key_is_never_mistaken_for_the_letter_alone() {
        // Ctrl-R is not R: a review is not sent by accident.
        assert_eq!(action(ctrl('r')), None);
        assert_eq!(action(key(KeyCode::Char('R'))), Some(Action::Review));
    }

    #[test]
    fn a_number_is_that_worker() {
        assert_eq!(action(key(KeyCode::Char('3'))), Some(Action::Worker(3)));
        assert_eq!(action(key(KeyCode::Char('0'))), None);
    }

    #[test]
    fn every_key_on_the_help_screen_does_something() {
        for (keys, what) in HELP {
            for word in keys.split(' ') {
                let event = match word {
                    "enter" => key(KeyCode::Enter),
                    "esc" => key(KeyCode::Esc),
                    "tab" => key(KeyCode::Tab),
                    "shift-tab" => key(KeyCode::BackTab),
                    w if w.starts_with("ctrl-") => ctrl(w.chars().last().unwrap()),
                    w => key(KeyCode::Char(w.chars().next().unwrap())),
                };
                assert!(action(event).is_some(), "`{word}` ({what})");
            }
        }
    }
}

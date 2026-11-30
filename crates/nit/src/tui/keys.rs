//! Keys: vim's where vim has one. What each key does is [`Action`]; the
//! help screen ([`HELP`]) is the same table, read by a person.

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

/// Something a key asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Quit,
    Help,
    /// Between the list and the diff.
    SwitchPane,
    Down,
    Up,
    HalfPageDown,
    HalfPageUp,
    Top,
    Bottom,
    NextFile,
    PrevFile,
    NextThread,
    PrevThread,
    /// Open what is under the cursor: a worker's diff, or a thread in it.
    Open,
    /// Leave a selection, or the diff for the list.
    Back,
    /// Start or end selecting lines.
    Select,
    /// Comment on what is under the cursor or selected.
    Comment,
    /// Comment on the worker, not on code.
    CommentWorker,
    /// Say more in the thread shown: it goes back to the agent, and a
    /// closed thread is reopened.
    Reply,
    Resolve,
    Ignore,
    MarkRead,
    /// The next of the threads shown, when more than one is on a line.
    NextOfHere,
    /// Start a review, or send the open one.
    Review,
    /// What changed since the snapshot shown, or back to everything
    /// since the base.
    Since,
    /// Take a new snapshot.
    Update,
    /// Open the worker's session in its multiplexer.
    Session,
    /// Choose the repo the TUI is on.
    Repos,
    /// Start a worker in it: a task, or one of its issues.
    NewWork,
    /// In new work: the next agent to start it with.
    Agent,
}

/// The help screen: keys, and what they do.
pub const HELP: &[(&str, &str)] = &[
    ("j k", "down, up"),
    ("ctrl-d ctrl-u", "half a page down, up"),
    ("g G", "top, bottom"),
    ("] [", "next, previous file"),
    ("n N", "next, previous thread"),
    ("enter l", "open a worker, or a thread in its diff"),
    ("esc h", "leave a selection, or go back to the list"),
    ("tab", "the other pane"),
    ("v", "select lines"),
    ("c", "comment on the line, lines, file or worker"),
    ("C", "comment on the worker"),
    ("r", "reply in the thread (reopens a closed one)"),
    ("x", "resolve the thread"),
    ("i", "ignore the thread"),
    ("m", "mark the thread read"),
    ("t", "the next thread on this line"),
    ("R", "start a review, or send it"),
    ("s", "what changed since this snapshot, or all of it"),
    ("u", "take a new snapshot"),
    ("o", "open the worker's session"),
    ("p", "choose the repo"),
    ("S", "new work: a task, or one of the repo's issues"),
    ("a", "in new work: which agent starts it"),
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
        KeyCode::Tab => Action::SwitchPane,
        KeyCode::Char('j') | KeyCode::Down => Action::Down,
        KeyCode::Char('k') | KeyCode::Up => Action::Up,
        KeyCode::PageDown => Action::HalfPageDown,
        KeyCode::PageUp => Action::HalfPageUp,
        KeyCode::Char('g') | KeyCode::Home => Action::Top,
        KeyCode::Char('G') | KeyCode::End => Action::Bottom,
        KeyCode::Char(']') => Action::NextFile,
        KeyCode::Char('[') => Action::PrevFile,
        KeyCode::Char('n') => Action::NextThread,
        KeyCode::Char('N') => Action::PrevThread,
        KeyCode::Enter | KeyCode::Char('l') | KeyCode::Right => Action::Open,
        KeyCode::Esc | KeyCode::Char('h') | KeyCode::Left => Action::Back,
        KeyCode::Char('v') => Action::Select,
        KeyCode::Char('c') => Action::Comment,
        KeyCode::Char('C') => Action::CommentWorker,
        KeyCode::Char('r') => Action::Reply,
        KeyCode::Char('x') => Action::Resolve,
        KeyCode::Char('i') => Action::Ignore,
        KeyCode::Char('m') => Action::MarkRead,
        KeyCode::Char('t') => Action::NextOfHere,
        KeyCode::Char('R') => Action::Review,
        KeyCode::Char('s') => Action::Since,
        KeyCode::Char('u') => Action::Update,
        KeyCode::Char('o') => Action::Session,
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
    fn every_key_on_the_help_screen_does_something() {
        for (keys, what) in HELP {
            for word in keys.split(' ') {
                let event = match word {
                    "enter" => key(KeyCode::Enter),
                    "esc" => key(KeyCode::Esc),
                    "tab" => key(KeyCode::Tab),
                    w if w.starts_with("ctrl-") => ctrl(w.chars().last().unwrap()),
                    w => key(KeyCode::Char(w.chars().next().unwrap())),
                };
                assert!(action(event).is_some(), "`{word}` ({what})");
            }
        }
    }
}

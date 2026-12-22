//! Keys: vim's where vim has one. What each key does is [`Action`]; the
//! help screen ([`HELP`]) is the same table, read by a person. What a key
//! means can depend on where you are (`c` starts a thread on a worker's
//! changes, and replies inside one); `App::handle` decides.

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
    /// In a thread's changes: the next message in it, quoting the lines.
    Reply,
    Resolve,
    Ignore,
    /// Start a review: comments are held in it until it is sent.
    Review,
    /// Send the open review.
    SendReview,
    /// Throw the open review away (twice, to be sure).
    DiscardReview,
    /// Look again: a new snapshot of the worker.
    Update,
    /// Open the worker's session in its multiplexer.
    Session,
    /// Open the worker's PR in the browser, else copy its link.
    OpenPr,
    /// Look at the worker's PR on GitHub now.
    LookAtPr,
    /// Choose the repo the TUI is on.
    Repos,
    /// Start a worker in it: a task, or one of its issues.
    NewWork,
    /// In new work: the next agent to start it with.
    Agent,
    /// The leader: the next key is its (`space w`: the workers).
    Leader,
    /// A worker's next tab: threads, steps, changes, reviews.
    Tab,
    /// Changed files as a list, or a tree.
    Tree,
    /// In new work: a draft PR, or one ready for review.
    Draft,
    /// On the workers: end the worker under the cursor (twice, to be
    /// sure).
    Prune,
}

/// The help screen: keys, and what they do.
pub const HELP: &[(&str, &str)] = &[
    ("j k", "down, up"),
    ("ctrl-d ctrl-u", "half a page down, up"),
    ("g G", "top, bottom"),
    ("space w", "your workers"),
    ("tab", "a worker's threads, steps, changes, reviews"),
    ("enter l", "into a thread, a file, a message's changes"),
    ("esc h", "leave a selection, or go back"),
    ("c", "comment; inside a conversation, reply"),
    ("r", "in a thread's changes: reply in it, quoting the lines"),
    ("v V", "select lines (c then comments on them)"),
    ("x", "resolve the thread"),
    ("i", "ignore the thread"),
    ("t", "changed files as a list, or a tree"),
    ("] [", "next, previous file"),
    ("R", "start a review: comments are held until you send it"),
    ("s", "send the open review"),
    ("X", "throw the open review away (X again to be sure)"),
    ("u", "look again (a new snapshot)"),
    ("o", "open the worker's session"),
    (
        "P",
        "open the worker's PR in your browser (else copy its link)",
    ),
    ("f", "look at the worker's PR on GitHub now"),
    (
        "D",
        "on the workers: end the worker, its session and worktree (D again to be sure)",
    ),
    ("S", "new work: a task, an issue, a worktree to attach"),
    ("enter", "in new work: start it, or open the worker on it"),
    ("a", "in new work: which agent starts it"),
    ("d", "in new work: a draft PR, or ready"),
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
        KeyCode::Char(' ') => Action::Leader,
        KeyCode::Tab | KeyCode::BackTab => Action::Tab,
        KeyCode::Char('t') => Action::Tree,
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
        KeyCode::Char('v') | KeyCode::Char('V') => Action::Select,
        KeyCode::Char('c') => Action::Comment,
        KeyCode::Char('r') => Action::Reply,
        KeyCode::Char('x') => Action::Resolve,
        KeyCode::Char('i') => Action::Ignore,
        KeyCode::Char('d') => Action::Draft,
        KeyCode::Char('R') => Action::Review,
        KeyCode::Char('s') => Action::SendReview,
        KeyCode::Char('X') => Action::DiscardReview,
        KeyCode::Char('u') => Action::Update,
        KeyCode::Char('o') => Action::Session,
        KeyCode::Char('P') => Action::OpenPr,
        KeyCode::Char('f') => Action::LookAtPr,
        KeyCode::Char('p') => Action::Repos,
        KeyCode::Char('S') => Action::NewWork,
        KeyCode::Char('D') => Action::Prune,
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
            // A leader's sequence: the leader is a key; what follows is its.
            if let Some(after) = keys.strip_prefix("space ") {
                assert_eq!(
                    action(key(KeyCode::Char(' '))),
                    Some(Action::Leader),
                    "{after}"
                );
                continue;
            }
            for word in keys.split(' ') {
                let event = match word {
                    "enter" => key(KeyCode::Enter),
                    "tab" => key(KeyCode::Tab),
                    "esc" => key(KeyCode::Esc),
                    w if w.starts_with("ctrl-") => ctrl(w.chars().last().unwrap()),
                    w => key(KeyCode::Char(w.chars().next().unwrap())),
                };
                assert!(action(event).is_some(), "`{word}` ({what})");
            }
        }
    }
}

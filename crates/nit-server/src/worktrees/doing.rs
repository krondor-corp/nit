//! [`Doing`] — what a worker is doing, from what its hooks have said: its
//! own agent's, and those of the subagents that agent runs.
//!
//! A subagent may work on after the agent that started it has ended its
//! turn, and its hooks run in the same session. What the worker is doing
//! is its own agent's turn; a subagent changes that only while it has a
//! permission prompt open, which is on the session's screen whoever asks.

use nit_api::worktrees::Activity;

/// One report of a hook's, as far as it says what the worker is doing.
#[derive(Debug, Clone, Copy, Default)]
pub struct Heard<'a> {
    pub activity: Option<Activity>,
    /// The subagent it is from; `None` for the worker's own agent.
    pub subagent: Option<&'a str>,
    /// What still runs in the background, when the hook was told.
    pub background: Option<&'a [String]>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Doing {
    /// Where the worker's own agent is: in its turn, or out of it.
    pub(super) turn: Option<Activity>,
    /// Who has a question open that only a person can answer: subagents
    /// by id, `None` for the worker's own agent.
    pub(super) asking: Vec<Option<String>>,
}

impl Doing {
    /// Waiting while anyone asks: what is typed into the session then
    /// would answer the question. Otherwise its own agent's turn.
    pub(super) fn activity(&self) -> Option<Activity> {
        match self.asking.is_empty() {
            true => self.turn,
            false => Some(Activity::Waiting),
        }
    }

    pub(super) fn hear(&mut self, heard: &Heard) {
        // A subagent that was killed says nothing more: it is known to be
        // gone by its not being among those still running.
        if let Some(background) = heard.background {
            self.asking
                .retain(|who| who.as_ref().is_none_or(|id| background.contains(id)));
        }
        let who = heard.subagent.map(str::to_string);
        match heard.activity {
            None => {}
            Some(Activity::Waiting) => {
                // Claude Code's notification of a prompt doesn't say whose
                // it is, and comes after the request that does.
                let known = match who {
                    None => !self.asking.is_empty(),
                    Some(_) => self.asking.contains(&who),
                };
                if !known {
                    self.asking.push(who);
                }
            }
            Some(turn) => {
                self.asking.retain(|asking| *asking != who);
                if who.is_none() {
                    self.turn = Some(turn);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use Activity::{Idle, Waiting, Working};

    fn hear(doing: &mut Doing, subagent: Option<&str>, activity: Activity) -> Option<Activity> {
        doing.hear(&Heard {
            activity: Some(activity),
            subagent,
            background: None,
        });
        doing.activity()
    }

    #[test]
    fn a_subagent_s_work_is_not_the_worker_s_turn() {
        let mut doing = Doing::default();
        assert_eq!(hear(&mut doing, None, Working), Some(Working));
        assert_eq!(hear(&mut doing, Some("s1"), Working), Some(Working));
        assert_eq!(hear(&mut doing, None, Idle), Some(Idle));
        assert_eq!(hear(&mut doing, Some("s1"), Working), Some(Idle));
    }

    #[test]
    fn a_subagent_s_prompt_waits_until_that_subagent_goes_on() {
        let mut doing = Doing::default();
        hear(&mut doing, None, Working);
        assert_eq!(hear(&mut doing, Some("s1"), Waiting), Some(Waiting));
        // The notification of the same prompt, which doesn't say whose.
        assert_eq!(hear(&mut doing, None, Waiting), Some(Waiting));
        assert_eq!(hear(&mut doing, None, Idle), Some(Waiting));
        assert_eq!(hear(&mut doing, Some("s2"), Working), Some(Waiting));
        assert_eq!(hear(&mut doing, Some("s1"), Working), Some(Idle));
    }

    #[test]
    fn two_prompts_are_both_to_be_answered() {
        let mut doing = Doing::default();
        hear(&mut doing, None, Idle);
        hear(&mut doing, Some("s1"), Waiting);
        hear(&mut doing, Some("s2"), Waiting);
        assert_eq!(hear(&mut doing, Some("s1"), Working), Some(Waiting));
        assert_eq!(hear(&mut doing, Some("s2"), Working), Some(Idle));
    }

    #[test]
    fn a_subagent_killed_at_its_prompt_is_forgotten_at_the_next_stop() {
        let mut doing = Doing::default();
        hear(&mut doing, Some("s1"), Waiting);
        hear(&mut doing, Some("s2"), Waiting);
        doing.hear(&Heard {
            activity: Some(Idle),
            subagent: None,
            background: Some(&["s2".to_string()]),
        });
        assert_eq!(doing.asking, [Some("s2".to_string())]);
        assert_eq!(hear(&mut doing, Some("s2"), Working), Some(Idle));
    }
}

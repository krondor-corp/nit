//! `nit worker …` — the work running on the server. Server commands:
//! each is one procedure. Starting one is `nit spawn`.

pub mod ls;
pub mod rm;
pub mod send;

use nit_api::workers::{Activity, Phase, WorkerInfo, WorkerState};

use crate::cli::op::command_enum;

command_enum! {
    #[derive(clap::Subcommand)]
    pub enum WorkerCommand {
        /// List workers and how each is doing
        #[command(visible_alias = "list")]
        Ls(ls::Ls),
        /// Type a message into a worker's session
        Send(send::Send),
        /// End a worker's session and remove its worktree (the branch is kept)
        Rm(rm::Rm),
    }
}

/// A worker's state in a few words: `starting (worktree)`, `running,
/// waiting on you`, `failed (session)`.
pub(super) fn describe(worker: &WorkerInfo) -> String {
    let phase = match worker.phase {
        Some(Phase::Worktree) => " (worktree)",
        Some(Phase::Session) => " (session)",
        None => "",
    };
    match worker.state {
        WorkerState::Starting => format!("starting{phase}"),
        WorkerState::Failed => format!("failed{phase}"),
        WorkerState::Exited => "exited".to_string(),
        WorkerState::Running => match worker.activity {
            Some(Activity::Working) => "running, working".to_string(),
            Some(Activity::Idle) => "running, idle".to_string(),
            Some(Activity::Waiting) => "running, waiting on you".to_string(),
            None => "running".to_string(),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn worker(state: WorkerState, phase: Option<Phase>, activity: Option<Activity>) -> WorkerInfo {
        WorkerInfo {
            id: String::new(),
            repo: "app".to_string(),
            branch: "a".to_string(),
            base: None,
            parent: None,
            agent: None,
            state,
            phase,
            activity,
            error: None,
            path: None,
            mux: "rex".to_string(),
            session: None,
            created_at: String::new(),
            updated_at: String::new(),
        }
    }

    #[test]
    fn a_worker_s_state_reads_in_a_few_words() {
        let starting = worker(WorkerState::Starting, Some(Phase::Worktree), None);
        assert_eq!(describe(&starting), "starting (worktree)");
        let failed = worker(WorkerState::Failed, Some(Phase::Session), None);
        assert_eq!(describe(&failed), "failed (session)");
        let waiting = worker(WorkerState::Running, None, Some(Activity::Waiting));
        assert_eq!(describe(&waiting), "running, waiting on you");
        let quiet = worker(WorkerState::Running, None, None);
        assert_eq!(describe(&quiet), "running");
    }
}

//! Background jobs: what is queued survives until a worker runs it, and
//! the queue is kept small.

mod common;

use std::time::Duration;

use serde_json::json;
use tokio::time::sleep;

use common::Server;
use nit_server::tasks::PruneJobs;

#[tokio::test]
async fn a_setup_queued_while_no_worker_runs_is_done_when_one_starts() {
    let server = Server::without_tasks().await;
    let path = server.git_repo("app");
    server
        .ok("repo_add", json!({ "name": "app", "path": path }))
        .await;
    let made = server
        .ok("worktree_create", json!({ "repo": "app", "branch": "a" }))
        .await;
    assert_eq!(made["state"], "starting");

    // Nothing is setting it up: it waits, queued.
    sleep(Duration::from_millis(300)).await;
    let waiting = server.ok("worktree_ls", json!({ "repo": "app" })).await;
    assert_eq!(waiting["worktrees"][0]["state"], "starting");

    // A daemon starting takes it up.
    server.start_tasks();
    let done = server.settled("app", "a").await;
    assert_eq!(done["state"], "ready", "{done}");
}

#[tokio::test]
async fn the_prune_takes_finished_jobs_and_keeps_recent_and_failed_ones() {
    let server = Server::new().await;
    let db = &server.state.db;
    for (id, status, finished_ago) in [
        ("old-done", "Done", 3 * 24 * 60 * 60),
        ("new-done", "Done", 60),
        ("old-failed", "Failed", 3 * 24 * 60 * 60),
    ] {
        sqlx::query(
            "INSERT INTO Jobs (job, id, job_type, status, attempts, max_attempts, run_at, done_at) \
             VALUES (x'00', ?, 'test', ?, 1, 1, 0, strftime('%s', 'now') - ?)",
        )
        .bind(id)
        .bind(status)
        .bind(finished_ago)
        .execute(&**db)
        .await
        .unwrap();
    }

    server.state.tasks.push(PruneJobs {}).await.unwrap();
    let left = |db| async move {
        let ids: Vec<(String,)> =
            sqlx::query_as("SELECT id FROM Jobs WHERE job_type = 'test' ORDER BY id")
                .fetch_all(db)
                .await
                .unwrap();
        ids.into_iter().map(|(id,)| id).collect::<Vec<_>>()
    };
    for _ in 0..200 {
        if left(&**db).await == ["new-done", "old-failed"] {
            return;
        }
        sleep(Duration::from_millis(25)).await;
    }
    panic!("left: {:?}", left(&**db).await);
}

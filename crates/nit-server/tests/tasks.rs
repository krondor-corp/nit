//! Background jobs: what is queued survives until a worker runs it, and
//! the queue is kept small.

mod common;

use std::fs;
use std::path::Path;
use std::time::Duration;

use serde_json::json;
use tokio::time::sleep;

use common::Server;
use nit_server::database::Database;
use nit_server::tasks::PruneJobs;

#[tokio::test]
async fn a_setup_queued_while_no_worker_runs_is_done_when_one_starts() {
    let server = Server::without_tasks().await;
    let path = server.git_repo("app");
    server.register("app", &path).await;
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

/// What a worker meets when the database is locked for longer than it
/// waits: taking a job up fails. Until [`unlock`].
async fn lock(db: &Database) {
    sqlx::query(
        "CREATE TRIGGER locked BEFORE UPDATE ON Jobs WHEN NEW.status = 'Queued' \
         BEGIN SELECT RAISE(ABORT, 'database is locked'); END",
    )
    .execute(&**db)
    .await
    .unwrap();
}

async fn unlock(db: &Database) {
    sqlx::query("DROP TRIGGER locked")
        .execute(&**db)
        .await
        .unwrap();
}

async fn count(query: &str, db: &Database) -> i64 {
    sqlx::query_scalar(query).fetch_one(&**db).await.unwrap()
}

#[tokio::test]
async fn a_worker_ended_by_a_locked_database_takes_jobs_again_once_it_is_not() {
    let server = Server::new().await;
    let db = &server.state.db;
    lock(db).await;
    server.state.tasks.push(PruneJobs {}).await.unwrap();
    // Longer than an idle worker waits to look: it has met the lock.
    sleep(Duration::from_millis(1500)).await;
    unlock(db).await;

    for _ in 0..400 {
        let done = "SELECT COUNT(*) FROM Jobs WHERE job_type = 'prune-jobs' AND status = 'Done'";
        if count(done, db).await == 1 {
            let started = "SELECT COUNT(*) FROM Workers WHERE worker_type = 'prune-jobs'";
            assert!(count(started, db).await > 1, "its worker never ended");
            return;
        }
        sleep(Duration::from_millis(25)).await;
    }
    panic!("the job was never run");
}

#[tokio::test]
async fn a_setup_under_way_when_its_worker_ends_is_finished_and_run_once() {
    let server = Server::new().await;
    let db = &server.state.db;
    let path = server.git_repo("app");
    server.register("app", &path).await;
    let file = server.state.paths.config_file();
    let mut config = fs::read_to_string(&file).unwrap();
    config.push_str("\n[repos.app]\non_create = \"echo ran >> setup.log; sleep 3\"\n");
    fs::write(&file, config).unwrap();

    let create = |branch| json!({ "repo": "app", "branch": branch });
    server.ok("worktree_create", create("a")).await;
    let log = Path::new(&path).join(".nit/a/setup.log");
    for _ in 0..200 {
        if log.exists() {
            break;
        }
        sleep(Duration::from_millis(25)).await;
    }
    assert!(log.exists(), "the first setup never started");

    // The worker ends taking up the second, with the first in hand.
    lock(db).await;
    server.ok("worktree_create", create("b")).await;
    sleep(Duration::from_millis(1500)).await;
    unlock(db).await;

    for branch in ["a", "b"] {
        let done = server.settled("app", branch).await;
        assert_eq!(done["state"], "ready", "{done}");
    }
    assert_eq!(fs::read_to_string(&log).unwrap(), "ran\n");
    let started = "SELECT COUNT(*) FROM Workers WHERE worker_type = 'set-up-worktree'";
    assert!(count(started, db).await > 1, "its worker never ended");
}

#[tokio::test]
async fn a_periodic_job_is_queued_once_however_long_its_worker_is_away() {
    let server = Server::without_tasks().await;
    for _ in 0..5 {
        let tasks = &server.state.tasks;
        tasks.push_periodic(PruneJobs {}).await.unwrap();
    }
    let waiting = "SELECT COUNT(*) FROM Jobs WHERE job_type = 'prune-jobs'";
    assert_eq!(count(waiting, &server.state.db).await, 1);
}

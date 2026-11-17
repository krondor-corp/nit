use std::fs;
use std::path::Path;

use tempfile::TempDir;

use super::*;
use crate::git::git;

/// A repository on `main` with one commit, as a developer would have it.
fn repo() -> (TempDir, Repo) {
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    git(root, &["init", "-q", "-b", "main"]).unwrap();
    git(root, &["config", "user.email", "ada@example.com"]).unwrap();
    git(root, &["config", "user.name", "Ada"]).unwrap();
    git(root, &["config", "commit.gpgsign", "false"]).unwrap();
    fs::write(root.join("README.md"), "hello\n").unwrap();
    git(root, &["add", "."]).unwrap();
    git(root, &["commit", "-q", "-m", "init"]).unwrap();
    let repo = Repo::discover(root).unwrap();
    (dir, repo)
}

fn configure(repo: &Repo, toml: &str) {
    fs::write(repo.root().join("nit.toml"), toml).unwrap();
}

fn branch_of(path: &Path) -> String {
    git(path, &["rev-parse", "--abbrev-ref", "HEAD"]).unwrap()
}

#[test]
fn a_new_branch_gets_a_worktree_under_dot_nit() {
    let (_dir, repo) = repo();
    let created = create(&repo, "feat/login", &CreateOptions::default()).unwrap();

    assert_eq!(created.path, repo.worktrees_dir().join("feat/login"));
    assert_eq!(created.source, Source::New("HEAD".into()));
    assert_eq!(branch_of(&created.path), "feat/login");
    assert!(created.path.join("README.md").exists());
}

#[test]
fn the_worktrees_dir_stays_out_of_git_status() {
    let (_dir, repo) = repo();
    create(&repo, "feat", &CreateOptions::default()).unwrap();
    create(&repo, "other", &CreateOptions::default()).unwrap();

    assert_eq!(git(repo.root(), &["status", "--porcelain"]).unwrap(), "");
    // …and the exclude line is written once, not once per worktree.
    let exclude = fs::read_to_string(repo.root().join(".git/info/exclude")).unwrap();
    assert_eq!(exclude.matches("/.nit/").count(), 1);
}

#[test]
fn an_existing_local_branch_is_checked_out_not_forked() {
    let (_dir, repo) = repo();
    git(repo.root(), &["branch", "old-work"]).unwrap();
    let created = create(
        &repo,
        "old-work",
        &CreateOptions {
            base: Some("nonsense".into()),
            ..Default::default()
        },
    )
    .unwrap();
    // The base is ignored: the branch already exists.
    assert_eq!(created.source, Source::Local);
}

#[test]
fn a_branch_on_the_remote_is_tracked() {
    let (_dir, repo) = repo();
    let remote = TempDir::new().unwrap();
    git(remote.path(), &["init", "-q", "--bare", "-b", "main"]).unwrap();
    let url = remote.path().to_string_lossy().to_string();
    git(repo.root(), &["remote", "add", "origin", &url]).unwrap();
    git(repo.root(), &["push", "-q", "origin", "main:theirs"]).unwrap();
    git(repo.root(), &["fetch", "-q", "origin"]).unwrap();

    let created = create(&repo, "theirs", &CreateOptions::default()).unwrap();
    assert_eq!(created.source, Source::Remote("origin/theirs".into()));
    assert_eq!(
        git(&created.path, &["rev-parse", "--abbrev-ref", "@{upstream}"]).unwrap(),
        "origin/theirs"
    );
}

#[test]
fn the_base_comes_from_the_flag_then_the_config() {
    let (_dir, repo) = repo();
    git(repo.root(), &["branch", "release"]).unwrap();
    git(repo.root(), &["branch", "develop"]).unwrap();
    configure(&repo, "[worktree]\nbase = \"develop\"\n");

    let from_config = create(&repo, "a", &CreateOptions::default()).unwrap();
    assert_eq!(from_config.source, Source::New("develop".into()));

    let from_flag = create(
        &repo,
        "b",
        &CreateOptions {
            base: Some("release".into()),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(from_flag.source, Source::New("release".into()));
}

#[test]
fn a_new_branch_does_not_track_its_base() {
    let (_dir, repo) = repo();
    git(repo.root(), &["branch", "develop"]).unwrap();
    let created = create(
        &repo,
        "feat",
        &CreateOptions {
            base: Some("develop".into()),
            ..Default::default()
        },
    )
    .unwrap();
    // Pushing `feat` must not target `develop`.
    assert!(git(&created.path, &["rev-parse", "--abbrev-ref", "@{upstream}"]).is_err());
}

#[test]
fn an_unknown_base_says_so_and_makes_nothing() {
    let (_dir, repo) = repo();
    let err = create(
        &repo,
        "feat",
        &CreateOptions {
            base: Some("origin/nope".into()),
            ..Default::default()
        },
    )
    .unwrap_err();
    assert!(matches!(err, WorktreeError::UnknownBase(b) if b == "origin/nope"));
    assert!(!repo.worktrees_dir().join("feat").exists());
}

#[test]
fn the_same_branch_twice_is_refused() {
    let (_dir, repo) = repo();
    create(&repo, "feat", &CreateOptions::default()).unwrap();
    let err = create(&repo, "feat", &CreateOptions::default()).unwrap_err();
    assert!(matches!(err, WorktreeError::AlreadyExists { .. }));
}

#[test]
fn the_branch_the_main_checkout_is_on_is_refused() {
    let (_dir, repo) = repo();
    let err = create(&repo, "main", &CreateOptions::default()).unwrap_err();
    assert!(matches!(err, WorktreeError::CheckedOutElsewhere { .. }));
}

#[test]
fn a_bad_branch_name_is_refused_before_git_is_asked_to_make_anything() {
    let (_dir, repo) = repo();
    for bad in ["has space", "..", "-flag", "a..b"] {
        let err = create(&repo, bad, &CreateOptions::default()).unwrap_err();
        assert!(matches!(err, WorktreeError::InvalidBranch(_)), "{bad}");
    }
}

#[test]
fn setup_copies_files_then_runs_on_create() {
    let (_dir, repo) = repo();
    fs::write(repo.root().join(".env"), "SECRET=1\n").unwrap();
    configure(
        &repo,
        "[worktree]\ncopy = [\".env\", \"missing.txt\"]\non_create = \"cat .env > seen\"\n",
    );
    let created = create(&repo, "feat", &CreateOptions::default()).unwrap();

    assert_eq!(
        fs::read_to_string(created.path.join(".env")).unwrap(),
        "SECRET=1\n"
    );
    // on_create ran after the copy, in the worktree.
    assert_eq!(
        fs::read_to_string(created.path.join("seen")).unwrap(),
        "SECRET=1\n"
    );
}

#[test]
fn no_setup_skips_the_copy_and_the_hook() {
    let (_dir, repo) = repo();
    fs::write(repo.root().join(".env"), "SECRET=1\n").unwrap();
    configure(
        &repo,
        "[worktree]\ncopy = [\".env\"]\non_create = \"touch ran\"\n",
    );
    let created = create(
        &repo,
        "feat",
        &CreateOptions {
            no_setup: true,
            ..Default::default()
        },
    )
    .unwrap();
    assert!(!created.path.join(".env").exists());
    assert!(!created.path.join("ran").exists());
}

#[test]
fn a_failing_on_create_keeps_the_worktree_and_shows_its_output() {
    let (_dir, repo) = repo();
    configure(&repo, "[worktree]\non_create = \"echo boom; exit 3\"\n");
    let err = create(&repo, "feat", &CreateOptions::default()).unwrap_err();

    let WorktreeError::OnCreate { path, output, .. } = err else {
        panic!("expected OnCreate, got {err:?}");
    };
    assert_eq!(output, "boom");
    assert!(path.exists(), "the worktree is kept to look at");
    // …and it can be cleared the normal way.
    remove(&repo, "feat", true).unwrap();
    assert!(!path.exists());
}

#[test]
fn a_broken_nit_toml_is_an_error_naming_the_file() {
    let (_dir, repo) = repo();
    configure(&repo, "[worktree\n");
    let err = create(&repo, "feat", &CreateOptions::default()).unwrap_err();
    assert!(matches!(err, WorktreeError::Config { path, .. } if path.ends_with("nit.toml")));
}

#[test]
fn list_shows_the_main_checkout_and_marks_nits_own() {
    let (_dir, repo) = repo();
    create(&repo, "feat", &CreateOptions::default()).unwrap();
    let all = list(&repo).unwrap();

    assert_eq!(all.len(), 2);
    assert_eq!(all[0].branch.as_deref(), Some("main"));
    assert!(!all[0].managed);
    assert_eq!(all[1].branch.as_deref(), Some("feat"));
    assert!(all[1].managed);
    assert_eq!(all[1].head.len(), 8);
}

#[test]
fn remove_takes_the_worktree_and_keeps_the_branch() {
    let (_dir, repo) = repo();
    let created = create(&repo, "feat/deep/x", &CreateOptions::default()).unwrap();
    remove(&repo, "feat/deep/x", false).unwrap();

    assert!(!created.path.exists());
    assert!(ref_exists(&repo, "refs/heads/feat/deep/x"));
    // The empty `.nit/feat/deep` it left is gone too.
    assert!(!repo.worktrees_dir().join("feat").exists());
}

#[test]
fn remove_refuses_uncommitted_work_unless_forced() {
    let (_dir, repo) = repo();
    let created = create(&repo, "feat", &CreateOptions::default()).unwrap();
    fs::write(created.path.join("wip.txt"), "unsaved").unwrap();

    assert!(matches!(
        remove(&repo, "feat", false),
        Err(WorktreeError::Git(_))
    ));
    assert!(created.path.exists());
    remove(&repo, "feat", true).unwrap();
    assert!(!created.path.exists());
}

#[test]
fn remove_never_takes_a_checkout_nit_did_not_make() {
    let (_dir, repo) = repo();
    assert!(matches!(
        remove(&repo, "main", true),
        Err(WorktreeError::NotFound(_))
    ));
}

#[test]
fn nit_works_the_same_from_inside_a_worktree() {
    let (_dir, repo) = repo();
    let created = create(&repo, "feat", &CreateOptions::default()).unwrap();
    let from_inside = Repo::discover(&created.path).unwrap();
    assert_eq!(
        from_inside.root().canonicalize().unwrap(),
        repo.root().canonicalize().unwrap()
    );
}

#[test]
fn outside_a_repository_it_says_so() {
    let dir = TempDir::new().unwrap();
    assert!(matches!(
        Repo::discover(dir.path()),
        Err(WorktreeError::NotARepo(_))
    ));
}

#[test]
fn what_setup_leaves_behind_does_not_block_removal_when_it_is_ignored() {
    // The usual case: `.env` and build output are gitignored, so a worktree
    // that was only set up, never worked in, removes without --force.
    let (_dir, repo) = repo();
    fs::write(repo.root().join(".gitignore"), ".env\nnode_modules/\n").unwrap();
    git(repo.root(), &["add", ".gitignore"]).unwrap();
    git(repo.root(), &["commit", "-q", "-m", "ignore"]).unwrap();
    fs::write(repo.root().join(".env"), "SECRET=1\n").unwrap();
    configure(
        &repo,
        "[worktree]\ncopy = [\".env\"]\non_create = \"mkdir node_modules && touch node_modules/x\"\n",
    );
    let created = create(&repo, "feat", &CreateOptions::default()).unwrap();
    assert!(created.path.join("node_modules/x").exists());

    remove(&repo, "feat", false).unwrap();
    assert!(!created.path.exists());
}

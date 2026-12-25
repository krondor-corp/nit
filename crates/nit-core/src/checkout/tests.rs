//! A checkout and its worktrees, against real git in temporary
//! repositories.

use std::fs;
use std::path::{Path, PathBuf};
use std::thread;

use tempfile::TempDir;

use super::*;
use crate::git::{git, git_ok};
use crate::names::{Branch, Origin};

/// A repository on `main` with one commit, as a developer would have it.
fn repo() -> (TempDir, Checkout) {
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    git(root, &["init", "-q", "-b", "main"]).unwrap();
    git(root, &["config", "user.email", "ada@example.com"]).unwrap();
    git(root, &["config", "user.name", "Ada"]).unwrap();
    git(root, &["config", "commit.gpgsign", "false"]).unwrap();
    fs::write(root.join("README.md"), "hello\n").unwrap();
    git(root, &["add", "."]).unwrap();
    git(root, &["commit", "-q", "-m", "init"]).unwrap();
    let repo = Checkout::discover(root).unwrap();
    (dir, repo)
}

/// Options with the repo's setup: what the daemon's config gives it.
fn with(setup: Setup) -> CreateOptions {
    CreateOptions {
        setup,
        ..CreateOptions::default()
    }
}

fn on_create(command: &str) -> Setup {
    Setup {
        on_create: Some(command.into()),
        ..Setup::default()
    }
}

fn branch(name: &str) -> Branch {
    Branch::parse(name).unwrap()
}

fn branch_of(path: &Path) -> String {
    git(path, &["rev-parse", "--abbrev-ref", "HEAD"]).unwrap()
}

#[test]
fn a_new_branch_gets_a_worktree_under_dot_nit() {
    let (_dir, repo) = repo();
    let created = repo
        .add_worktree(&branch("feat/login"), &CreateOptions::default())
        .unwrap();

    assert_eq!(created.path, repo.worktrees_dir().join("feat/login"));
    // No remote to name a default branch: the main checkout's.
    assert_eq!(created.source, Source::New("main".into()));
    assert_eq!(branch_of(&created.path), "feat/login");
    assert!(created.path.join("README.md").exists());
}

#[test]
fn the_base_is_the_one_given_else_the_default_branch() {
    let (_dir, repo) = repo();
    assert_eq!(repo.base(None), "main");
    assert_eq!(repo.base(Some("feat")), "feat");
}

#[test]
fn the_worktrees_dir_stays_out_of_git_status() {
    let (_dir, repo) = repo();
    repo.add_worktree(&branch("feat"), &CreateOptions::default())
        .unwrap();
    repo.add_worktree(&branch("other"), &CreateOptions::default())
        .unwrap();

    assert_eq!(git(repo.root(), &["status", "--porcelain"]).unwrap(), "");
    // …and the exclude line is written once, not once per worktree.
    let exclude = fs::read_to_string(repo.root().join(".git/info/exclude")).unwrap();
    assert_eq!(exclude.matches("/.nit/").count(), 1);
}

#[test]
fn an_existing_local_branch_is_checked_out_not_forked() {
    let (_dir, repo) = repo();
    git(repo.root(), &["branch", "old-work"]).unwrap();
    let created = repo
        .add_worktree(
            &branch("old-work"),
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

    let created = repo
        .add_worktree(&branch("theirs"), &CreateOptions::default())
        .unwrap();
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
    let develop = with(Setup {
        base: Some("develop".into()),
        ..Setup::default()
    });

    let from_config = repo.add_worktree(&branch("a"), &develop).unwrap();
    assert_eq!(from_config.source, Source::New("develop".into()));

    let from_flag = repo
        .add_worktree(
            &branch("b"),
            &CreateOptions {
                base: Some("release".into()),
                ..develop
            },
        )
        .unwrap();
    assert_eq!(from_flag.source, Source::New("release".into()));
}

#[test]
fn a_new_branch_does_not_track_its_base() {
    let (_dir, repo) = repo();
    git(repo.root(), &["branch", "develop"]).unwrap();
    let created = repo
        .add_worktree(
            &branch("feat"),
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
    let err = repo
        .add_worktree(
            &branch("feat"),
            &CreateOptions {
                base: Some("origin/nope".into()),
                ..Default::default()
            },
        )
        .unwrap_err();
    assert!(matches!(err, CheckoutError::UnknownBase(b) if b == "origin/nope"));
    assert!(!repo.worktrees_dir().join("feat").exists());
}

#[test]
fn the_same_branch_twice_is_refused() {
    let (_dir, repo) = repo();
    repo.add_worktree(&branch("feat"), &CreateOptions::default())
        .unwrap();
    let err = repo
        .add_worktree(&branch("feat"), &CreateOptions::default())
        .unwrap_err();
    assert!(matches!(err, CheckoutError::AlreadyExists { .. }));
}

#[test]
fn the_branch_the_main_checkout_is_on_is_refused() {
    let (_dir, repo) = repo();
    let err = repo
        .add_worktree(&branch("main"), &CreateOptions::default())
        .unwrap_err();
    assert!(matches!(err, CheckoutError::CheckedOutElsewhere { .. }));
}

#[test]
fn a_branch_name_git_will_not_take_is_refused_before_anything_is_made() {
    let (_dir, repo) = repo();
    // Names that pass nit's own check and that git still refuses.
    for bad in ["..", "a..b", "x.lock"] {
        let err = repo
            .add_worktree(&branch(bad), &CreateOptions::default())
            .unwrap_err();
        assert!(matches!(err, CheckoutError::InvalidBranch(_)), "{bad}");
    }
    assert!(!repo.worktrees_dir().exists());
}

#[test]
fn setup_copies_files_then_runs_on_create() {
    let (_dir, repo) = repo();
    fs::write(repo.root().join(".env"), "SECRET=1\n").unwrap();
    let options = with(Setup {
        copy: vec![".env".into(), "missing.txt".into()],
        on_create: Some("cat .env > seen".into()),
        ..Setup::default()
    });
    let created = repo.add_worktree(&branch("feat"), &options).unwrap();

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
    let options = CreateOptions {
        no_setup: true,
        ..with(Setup {
            copy: vec![".env".into()],
            on_create: Some("touch ran".into()),
            ..Setup::default()
        })
    };
    let created = repo.add_worktree(&branch("feat"), &options).unwrap();
    assert!(!created.path.join(".env").exists());
    assert!(!created.path.join("ran").exists());
}

#[test]
fn a_setup_cut_short_is_finished_and_with_nothing_made_it_is_made() {
    let (_dir, repo) = repo();
    let options = with(on_create("echo once >> ran"));

    // The checkout was made and the daemon stopped before its setup.
    let skipped = CreateOptions {
        no_setup: true,
        ..options.clone()
    };
    let made = repo.add_worktree(&branch("a"), &skipped).unwrap();
    assert!(!made.path.join("ran").exists());

    let resumed = repo.resume_worktree(&branch("a"), &options).unwrap();
    assert_eq!(resumed.path, made.path);
    assert_eq!(fs::read_to_string(made.path.join("ran")).unwrap(), "once\n");

    // Nothing there yet: it is made, as for a first setup.
    let fresh = repo.resume_worktree(&branch("b"), &options).unwrap();
    assert_eq!(branch_of(&fresh.path), "b");
    assert!(fresh.path.join("ran").exists());
}

#[test]
fn a_failing_on_create_keeps_the_worktree_and_shows_its_output() {
    let (_dir, repo) = repo();
    let options = with(on_create("echo boom; exit 3"));
    let err = repo.add_worktree(&branch("feat"), &options).unwrap_err();

    let CheckoutError::OnCreate { path, output, .. } = err else {
        panic!("expected OnCreate, got {err:?}");
    };
    assert_eq!(output, "boom");
    assert!(path.exists(), "the worktree is kept to look at");
    // …and it can be cleared the normal way.
    repo.remove_worktree(&branch("feat"), true).unwrap();
    assert!(!path.exists());
}

#[test]
fn list_shows_the_main_checkout_and_marks_nits_own() {
    let (_dir, repo) = repo();
    repo.add_worktree(&branch("feat"), &CreateOptions::default())
        .unwrap();
    let all = repo.worktrees().unwrap();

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
    let created = repo
        .add_worktree(&branch("feat/deep/x"), &CreateOptions::default())
        .unwrap();
    repo.remove_worktree(&branch("feat/deep/x"), false).unwrap();

    assert!(!created.path.exists());
    assert!(git_ok(
        repo.root(),
        &["show-ref", "--verify", "--quiet", "refs/heads/feat/deep/x"]
    ));
    // The empty `.nit/feat/deep` it left is gone too.
    assert!(!repo.worktrees_dir().join("feat").exists());
}

#[test]
fn remove_refuses_uncommitted_work_unless_forced() {
    let (_dir, repo) = repo();
    let created = repo
        .add_worktree(&branch("feat"), &CreateOptions::default())
        .unwrap();
    assert!(!repo.has_changes(&branch("feat")).unwrap());
    fs::write(created.path.join("wip.txt"), "unsaved").unwrap();
    assert!(repo.has_changes(&branch("feat")).unwrap());

    assert!(matches!(
        repo.remove_worktree(&branch("feat"), false),
        Err(CheckoutError::Git(_))
    ));
    assert!(created.path.exists());
    repo.remove_worktree(&branch("feat"), true).unwrap();
    assert!(!created.path.exists());
    assert!(!repo.has_changes(&branch("feat")).unwrap(), "it is gone");
}

#[test]
fn remove_never_takes_the_main_checkout() {
    let (_dir, repo) = repo();
    assert!(matches!(
        repo.remove_worktree(&branch("main"), true),
        Err(CheckoutError::NotFound(_))
    ));
    assert!(repo.root().exists());
}

/// A worktree made by hand, outside the repo: `git worktree add`.
fn by_hand(repo: &Checkout, name: &str) -> (TempDir, PathBuf) {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join(name);
    git(
        repo.root(),
        &["worktree", "add", "-q", "-b", name, &path.to_string_lossy()],
    )
    .unwrap();
    (dir, path)
}

#[test]
fn a_worktree_made_by_hand_is_found_from_inside_it_with_its_branch() {
    let (_dir, repo) = repo();
    let (_place, path) = by_hand(&repo, "feat");
    fs::create_dir_all(path.join("src")).unwrap();
    let stray = Checkout::worktree_at(&path.join("src")).unwrap();
    assert_eq!(
        stray.checkout.root().canonicalize().unwrap(),
        repo.root().canonicalize().unwrap()
    );
    assert_eq!(
        stray.path.canonicalize().unwrap(),
        path.canonicalize().unwrap()
    );
    assert_eq!(stray.branch, branch("feat"));
}

#[test]
fn the_main_checkout_and_a_detached_head_are_never_given_to_nit() {
    let (_dir, repo) = repo();
    assert!(matches!(
        Checkout::worktree_at(repo.root()),
        Err(CheckoutError::MainCheckout(_))
    ));
    let place = TempDir::new().unwrap();
    let path = place.path().join("detached");
    git(
        repo.root(),
        &["worktree", "add", "-q", "--detach", &path.to_string_lossy()],
    )
    .unwrap();
    assert!(matches!(
        Checkout::worktree_at(&path),
        Err(CheckoutError::Detached(_))
    ));
}

#[test]
fn a_worktree_given_to_nit_is_removed_as_one_it_made() {
    let (_dir, repo) = repo();
    let (_place, path) = by_hand(&repo, "feat");
    repo.remove_worktree(&branch("feat"), false).unwrap();
    assert!(!path.exists());
    assert!(git_ok(
        repo.root(),
        &["show-ref", "--verify", "--quiet", "refs/heads/feat"]
    ));
}

#[test]
fn nit_works_the_same_from_inside_a_worktree() {
    let (_dir, repo) = repo();
    let created = repo
        .add_worktree(&branch("feat"), &CreateOptions::default())
        .unwrap();
    let from_inside = Checkout::discover(&created.path).unwrap();
    assert_eq!(
        from_inside.root().canonicalize().unwrap(),
        repo.root().canonicalize().unwrap()
    );
}

#[test]
fn outside_a_repository_it_says_so() {
    let dir = TempDir::new().unwrap();
    assert!(matches!(
        Checkout::discover(dir.path()),
        Err(CheckoutError::NotARepo(_))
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
    let options = with(Setup {
        copy: vec![".env".into()],
        on_create: Some("mkdir node_modules && touch node_modules/x".into()),
        ..Setup::default()
    });
    let created = repo.add_worktree(&branch("feat"), &options).unwrap();
    assert!(created.path.join("node_modules/x").exists());

    repo.remove_worktree(&branch("feat"), false).unwrap();
    assert!(!created.path.exists());
}

#[test]
fn a_snapshot_holds_the_worktree_as_it_is_and_changes_nothing_in_it() {
    let (_dir, repo) = repo();
    let made = repo
        .add_worktree(&branch("a"), &CreateOptions::default())
        .unwrap();
    let wt = &made.path;
    fs::write(wt.join("README.md"), "hello\nedited\n").unwrap();
    fs::write(wt.join("new.rs"), "fn new() {}\n").unwrap();
    git(wt, &["add", "README.md"]).unwrap();
    let status = git(wt, &["status", "--porcelain"]).unwrap();
    let head = git(wt, &["rev-parse", "HEAD"]).unwrap();

    let first = Snapshot::take(wt, "w1").unwrap();

    // Nothing anyone else reads has moved.
    assert_eq!(git(wt, &["status", "--porcelain"]).unwrap(), status);
    assert_eq!(git(wt, &["rev-parse", "HEAD"]).unwrap(), head);
    assert_eq!(branch_of(wt), "a");

    // The staged edit and the new, untracked file are both in it.
    let diff = first.diff_from(wt, "main").unwrap();
    assert!(diff.contains("+edited"), "{diff}");
    assert!(diff.contains("+fn new() {}"), "{diff}");

    // Looked at again with nothing changed: the same snapshot.
    assert_eq!(Snapshot::take(wt, "w1").unwrap(), first);

    // A later one shows only what changed since.
    fs::write(wt.join("new.rs"), "fn new() {}\nfn more() {}\n").unwrap();
    let second = Snapshot::take(wt, "w1").unwrap();
    let since = first.diff_to(wt, &second).unwrap();
    assert!(since.contains("+fn more() {}"), "{since}");
    assert!(!since.contains("edited"), "{since}");

    // A line comment quotes the lines as they were in it.
    assert_eq!(
        first.lines(wt, "README.md", 2, 2).unwrap().as_deref(),
        Some("edited")
    );
    assert_eq!(first.lines(wt, "README.md", 2, 9).unwrap(), None);
    assert_eq!(first.lines(wt, "gone.rs", 1, 1).unwrap(), None);

    // Kept from garbage collection until its owner is forgotten.
    let kept = |root: &Path| git(root, &["for-each-ref", "refs/nit/snapshots/w1/"]).unwrap();
    assert_eq!(kept(repo.root()).lines().count(), 2);
    Snapshot::forget(repo.root(), "w1").unwrap();
    assert_eq!(kept(repo.root()), "");
    assert_eq!(Snapshot::of(first.commit().clone()), first);
}

#[test]
fn quoted_lines_are_counted_from_the_file_s_first_line_blank_or_not() {
    let (_dir, repo) = repo();
    let made = repo
        .add_worktree(&branch("a"), &CreateOptions::default())
        .unwrap();
    let wt = &made.path;
    fs::write(wt.join("blank.rs"), "\n\nfn third() {}\nfn fourth() {}\n\n").unwrap();
    let shot = Snapshot::take(wt, "w1").unwrap();
    assert_eq!(
        shot.lines(wt, "blank.rs", 3, 3).unwrap().as_deref(),
        Some("fn third() {}")
    );
    // Its last line, blank, is a line too.
    assert_eq!(
        shot.lines(wt, "blank.rs", 5, 5).unwrap().as_deref(),
        Some("")
    );

    // Two taken at once don't trip over each other's index.
    let (a, b) = thread::scope(|scope| {
        let a = scope.spawn(|| Snapshot::take(wt, "w1"));
        let b = scope.spawn(|| Snapshot::take(wt, "w1"));
        (a.join().unwrap(), b.join().unwrap())
    });
    assert_eq!(a.unwrap(), b.unwrap());
}

/// `repo()` as a remote: what a declared repo's origin is cloned from.
fn remote() -> (TempDir, Origin) {
    let (dir, _) = repo();
    let origin = Origin::parse(&format!("file://{}", dir.path().display())).unwrap();
    (dir, origin)
}

#[test]
fn a_declared_repo_with_nothing_at_its_path_is_cloned_there() {
    let (_remote, origin) = remote();
    let home = TempDir::new().unwrap();
    let path = home.path().join("code").join("app");
    assert!(matches!(Checkout::look(&origin, &path), Found::Nothing));

    let checkout = Checkout::clone(&origin, &path).unwrap();
    assert_eq!(
        fs::canonicalize(checkout.root()).unwrap(),
        fs::canonicalize(&path).unwrap()
    );
    assert!(path.join("README.md").exists());
    assert!(matches!(Checkout::look(&origin, &path), Found::Repo(_)));
    // Nothing of the clone is left beside it.
    let beside: Vec<_> = fs::read_dir(home.path().join("code")).unwrap().collect();
    assert_eq!(beside.len(), 1);
}

#[test]
fn a_path_holding_anything_but_the_repo_is_said_to_be_something_else() {
    let (_remote, origin) = remote();
    let (_other_remote, other) = remote();
    let home = TempDir::new().unwrap();
    let elsewhere = home.path().join("other");
    Checkout::clone(&other, &elsewhere).unwrap();
    let plain = home.path().join("plain");
    fs::create_dir(&plain).unwrap();
    let file = home.path().join("file");
    fs::write(&file, "").unwrap();
    let (_local, no_remote) = repo();

    for (path, said) in [
        (elsewhere.clone(), "is a checkout of"),
        (plain, "not a git checkout"),
        (file, "is a file"),
        (no_remote.root().to_path_buf(), "no `origin` remote"),
    ] {
        match Checkout::look(&origin, &path) {
            Found::Else(why) => assert!(why.contains(said), "{}: {why}", path.display()),
            other => panic!("{}: {other:?}", path.display()),
        }
    }
    let inside = elsewhere.join("docs");
    fs::create_dir(&inside).unwrap();
    match Checkout::look(&other, &inside) {
        Found::Else(why) => assert!(why.contains("inside the checkout"), "{why}"),
        found => panic!("{found:?}"),
    }
}

#[test]
fn a_clone_that_fails_leaves_nothing_at_the_path() {
    let home = TempDir::new().unwrap();
    let missing = Origin::parse(&format!("file://{}/nope", home.path().display())).unwrap();
    let path = home.path().join("app");
    let error = Checkout::clone(&missing, &path).unwrap_err().to_string();
    assert!(error.contains("could not clone"), "{error}");
    assert_eq!(fs::read_dir(home.path()).unwrap().count(), 0);
}

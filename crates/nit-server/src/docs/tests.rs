use super::*;
use crate::auth::{ProviderKind, User};
use crate::workspaces::Workspace;

/// A database with Ada, her workspace, and Grace's beside it.
struct World {
    db: Database,
    ada: Uuid,
    workspace: Uuid,
    other_workspace: Uuid,
}

async fn world() -> World {
    let db = Database::in_memory().await.unwrap();
    let ada = User::create(
        "ada@example.com",
        "Ada",
        false,
        ProviderKind::Google,
        None,
        &db,
    )
    .await
    .unwrap();
    let grace = User::create(
        "grace@example.com",
        "Grace",
        false,
        ProviderKind::Google,
        None,
        &db,
    )
    .await
    .unwrap();
    let workspace = Workspace::create_personal(&ada, &db).await.unwrap().id();
    let other_workspace = Workspace::create_personal(&grace, &db).await.unwrap().id();
    World {
        db,
        ada: ada.id(),
        workspace,
        other_workspace,
    }
}

impl World {
    fn author(&self) -> Author<'static> {
        Author {
            user_id: self.ada,
            via: "nit cli on laptop",
        }
    }

    async fn put(&self, path: &str, content: &str) -> Written {
        write(
            &self.db,
            self.workspace,
            &path_of(path),
            content,
            None,
            None,
            self.author(),
        )
        .await
        .unwrap()
    }

    async fn get(&self, path: &str) -> Result<Document, DocError> {
        read(&self.db, self.workspace, &path_of(path), None).await
    }

    async fn paths(&self, prefix: Option<&str>, tags: &[&str]) -> Vec<String> {
        let tags: Vec<String> = tags.iter().map(|t| t.to_string()).collect();
        list(&self.db, self.workspace, prefix, &Tag::set(&tags).unwrap())
            .await
            .unwrap()
            .into_iter()
            .map(|d| d.path)
            .collect()
    }
}

fn path_of(raw: &str) -> DocPath {
    DocPath::new(raw).unwrap()
}

fn tags_of(raw: &[&str]) -> Vec<Tag> {
    Tag::set(&raw.iter().map(|t| t.to_string()).collect::<Vec<_>>()).unwrap()
}

#[tokio::test]
async fn a_written_document_reads_back_at_version_one() {
    let w = world().await;
    let written = w.put("skills/errors.md", "Use thiserror.").await;
    assert_eq!(
        written,
        Written {
            version: 1,
            changed: true,
            created: true
        }
    );
    let doc = w.get("skills/errors.md").await.unwrap();
    assert_eq!(doc.content, "Use thiserror.");
    assert_eq!(doc.version, 1);
    assert!(doc.tags.is_empty());
}

#[tokio::test]
async fn every_change_is_a_new_version_and_the_old_ones_stay_readable() {
    let w = world().await;
    w.put("skills/errors.md", "one").await;
    let second = w.put("skills/errors.md", "two").await;
    assert_eq!(second.version, 2);
    assert!(!second.created);

    assert_eq!(w.get("skills/errors.md").await.unwrap().content, "two");
    let first = read(&w.db, w.workspace, &path_of("skills/errors.md"), Some(1))
        .await
        .unwrap();
    assert_eq!((first.content.as_str(), first.version), ("one", 1));

    let missing = read(&w.db, w.workspace, &path_of("skills/errors.md"), Some(9)).await;
    assert!(matches!(
        missing,
        Err(DocError::NoSuchVersion { version: 9, .. })
    ));
}

#[tokio::test]
async fn writing_the_same_thing_again_makes_no_version() {
    let w = world().await;
    w.put("a.md", "same").await;
    let again = w.put("a.md", "same").await;
    assert_eq!(
        again,
        Written {
            version: 1,
            changed: false,
            created: false
        }
    );
    assert_eq!(
        history(&w.db, w.workspace, &path_of("a.md"))
            .await
            .unwrap()
            .len(),
        1
    );
}

#[tokio::test]
async fn tags_are_kept_unless_the_write_gives_new_ones() {
    let w = world().await;
    let path = path_of("skills/errors.md");
    write(
        &w.db,
        w.workspace,
        &path,
        "one",
        Some(&tags_of(&["skill", "lang/rust"])),
        None,
        w.author(),
    )
    .await
    .unwrap();
    // No tags given: the content changes, the tags don't.
    w.put("skills/errors.md", "two").await;
    assert_eq!(
        w.get("skills/errors.md").await.unwrap().tags,
        ["lang/rust", "skill"]
    );

    // Retagging alone is a change, and a version.
    let retagged = write(
        &w.db,
        w.workspace,
        &path,
        "two",
        Some(&tags_of(&["skill"])),
        None,
        w.author(),
    )
    .await
    .unwrap();
    assert_eq!((retagged.version, retagged.changed), (3, true));
    assert_eq!(w.get("skills/errors.md").await.unwrap().tags, ["skill"]);
}

#[tokio::test]
async fn a_writer_who_names_a_stale_version_is_told_not_overwritten() {
    let w = world().await;
    let path = path_of("a.md");
    w.put("a.md", "one").await;
    w.put("a.md", "two, by someone else").await;

    // Ada's editor still thinks it is at version 1.
    let stale = write(&w.db, w.workspace, &path, "mine", None, Some(1), w.author()).await;
    assert!(matches!(
        stale,
        Err(DocError::Conflict {
            expected: 1,
            actual: 2,
            ..
        })
    ));
    assert_eq!(w.get("a.md").await.unwrap().content, "two, by someone else");

    // With the right version it goes through.
    let fresh = write(&w.db, w.workspace, &path, "mine", None, Some(2), w.author())
        .await
        .unwrap();
    assert_eq!(fresh.version, 3);
}

#[tokio::test]
async fn expecting_version_zero_means_create_only() {
    let w = world().await;
    let path = path_of("a.md");
    write(
        &w.db,
        w.workspace,
        &path,
        "first",
        None,
        Some(0),
        w.author(),
    )
    .await
    .unwrap();
    let again = write(
        &w.db,
        w.workspace,
        &path,
        "second",
        None,
        Some(0),
        w.author(),
    )
    .await;
    assert!(matches!(again, Err(DocError::Conflict { actual: 1, .. })));
}

#[tokio::test]
async fn an_edit_replaces_the_one_place_it_names() {
    let w = world().await;
    let path = path_of("a.md");
    w.put("a.md", "Use anyhow in libraries.\nUse clap for flags.")
        .await;

    let edited = edit(
        &w.db,
        w.workspace,
        &path,
        "anyhow",
        "thiserror",
        None,
        w.author(),
    )
    .await
    .unwrap();
    assert_eq!(edited.version, 2);
    assert_eq!(
        w.get("a.md").await.unwrap().content,
        "Use thiserror in libraries.\nUse clap for flags."
    );
}

#[tokio::test]
async fn an_edit_that_could_land_in_two_places_or_none_is_refused() {
    let w = world().await;
    let path = path_of("a.md");
    w.put("a.md", "Use anyhow. Really, Use anyhow.").await;

    let twice = edit(
        &w.db,
        w.workspace,
        &path,
        "Use anyhow",
        "x",
        None,
        w.author(),
    )
    .await;
    assert!(matches!(
        twice,
        Err(DocError::EditAmbiguous { count: 2, .. })
    ));
    let nowhere = edit(&w.db, w.workspace, &path, "missing", "x", None, w.author()).await;
    assert!(matches!(nowhere, Err(DocError::EditNotFound(_))));
    let empty = edit(&w.db, w.workspace, &path, "", "x", None, w.author()).await;
    assert!(matches!(empty, Err(DocError::EditEmpty)));
    // Nothing changed.
    assert_eq!(w.get("a.md").await.unwrap().version, 1);
}

#[tokio::test]
async fn an_edit_against_a_stale_version_is_a_conflict() {
    let w = world().await;
    let path = path_of("a.md");
    w.put("a.md", "one").await;
    w.put("a.md", "one two").await;
    let stale = edit(&w.db, w.workspace, &path, "one", "1", Some(1), w.author()).await;
    assert!(matches!(stale, Err(DocError::Conflict { .. })));
}

#[tokio::test]
async fn a_deleted_document_is_gone_but_its_history_is_not() {
    let w = world().await;
    let path = path_of("a.md");
    w.put("a.md", "one").await;
    let version = remove(&w.db, w.workspace, &path, None, w.author())
        .await
        .unwrap();
    assert_eq!(version, 2);

    assert!(matches!(w.get("a.md").await, Err(DocError::NotFound(_))));
    assert!(w.paths(None, &[]).await.is_empty());
    assert!(matches!(
        remove(&w.db, w.workspace, &path, None, w.author()).await,
        Err(DocError::NotFound(_))
    ));

    let changes = history(&w.db, w.workspace, &path).await.unwrap();
    assert_eq!(changes.len(), 2);
    assert!(changes[0].deleted);
    assert_eq!(changes[0].author.as_deref(), Some("ada@example.com"));
    assert_eq!(changes[0].via, "nit cli on laptop");
    assert!(!changes[1].deleted);
}

#[tokio::test]
async fn writing_to_a_deleted_path_brings_it_back_as_the_next_version() {
    let w = world().await;
    let path = path_of("a.md");
    write(
        &w.db,
        w.workspace,
        &path,
        "one",
        Some(&tags_of(&["skill"])),
        None,
        w.author(),
    )
    .await
    .unwrap();
    remove(&w.db, w.workspace, &path, None, w.author())
        .await
        .unwrap();

    let back = w.put("a.md", "reborn").await;
    assert_eq!(
        back,
        Written {
            version: 3,
            changed: true,
            created: true
        }
    );
    let doc = w.get("a.md").await.unwrap();
    assert_eq!(doc.content, "reborn");
    // It does not inherit the tags of what was deleted.
    assert!(doc.tags.is_empty());
    // The deleted version in between can't be read as a document.
    let tombstone = read(&w.db, w.workspace, &path, Some(2)).await;
    assert!(matches!(tombstone, Err(DocError::NoSuchVersion { .. })));
}

#[tokio::test]
async fn listing_filters_by_folder_and_by_every_tag_given() {
    let w = world().await;
    for (path, tags) in [
        ("skills/rust/errors.md", vec!["skill", "lang/rust"]),
        ("skills/review.md", vec!["skill"]),
        ("skills-old/x.md", vec!["skill"]),
        ("roadmap.md", vec![]),
    ] {
        write(
            &w.db,
            w.workspace,
            &path_of(path),
            "x",
            Some(&tags_of(&tags)),
            None,
            w.author(),
        )
        .await
        .unwrap();
    }

    assert_eq!(w.paths(None, &[]).await.len(), 4);
    // A folder prefix is not a string prefix: `skills-old` is not in `skills`.
    assert_eq!(
        w.paths(Some("skills"), &[]).await,
        ["skills/review.md", "skills/rust/errors.md"]
    );
    assert_eq!(w.paths(Some("skills/"), &[]).await.len(), 2);
    assert_eq!(w.paths(Some("roadmap.md"), &[]).await, ["roadmap.md"]);
    assert_eq!(
        w.paths(None, &["skill", "lang/rust"]).await,
        ["skills/rust/errors.md"]
    );
}

#[tokio::test]
async fn a_listing_reports_size_in_bytes() {
    let w = world().await;
    w.put("a.md", "héllo").await;
    let docs = list(&w.db, w.workspace, None, &[]).await.unwrap();
    assert_eq!(docs[0].size, 6);
}

#[tokio::test]
async fn one_workspace_cannot_see_or_touch_another_s_documents() {
    let w = world().await;
    let path = path_of("secret.md");
    w.put("secret.md", "ada's").await;

    let theirs = read(&w.db, w.other_workspace, &path, None).await;
    assert!(matches!(theirs, Err(DocError::NotFound(_))));
    assert!(list(&w.db, w.other_workspace, None, &[])
        .await
        .unwrap()
        .is_empty());
    assert!(matches!(
        remove(&w.db, w.other_workspace, &path, None, w.author()).await,
        Err(DocError::NotFound(_))
    ));

    // The same path in the other workspace is a different document.
    write(
        &w.db,
        w.other_workspace,
        &path,
        "grace's",
        None,
        None,
        w.author(),
    )
    .await
    .unwrap();
    assert_eq!(w.get("secret.md").await.unwrap().content, "ada's");
}

#[tokio::test]
async fn a_document_over_the_size_limit_is_refused() {
    let w = world().await;
    let huge = "x".repeat(CONTENT_MAX + 1);
    let result = write(
        &w.db,
        w.workspace,
        &path_of("big.md"),
        &huge,
        None,
        None,
        w.author(),
    )
    .await;
    assert!(matches!(result, Err(DocError::TooLarge(_))));
}

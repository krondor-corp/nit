//! Repos the config declares (`origin` and `path` under `[repos.<name>]`),
//! reconciled with what nit has registered and what is on disk.
//!
//! [`Declarations`] holds how each one stands; [`Reconciler`] reconciles
//! them when the daemon starts and whenever the config changes. For each
//! declared repo:
//!
//! * its path is a checkout of its origin: it is registered;
//! * nothing is at its path: it is cloned there, then registered;
//! * something else is there: it is refused, and nothing there changes.
//!
//! A registered repo the config does not declare is forgotten (nothing on
//! disk is deleted), unless nit still tracks worktrees in it.
//!
//! A profile's `home` is declared the same way, and known beside the
//! repos by the profile's name: its directory is made if nothing is
//! there, and its standing worker recorded, ready to be said something.
//! Nothing else is ever written there. A home out of the config is kept
//! while any worker in it is: remove its standing worker (`nit wt rm
//! <profile> home`) and the others, and it is forgotten.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::{Arc, PoisonError, RwLock, RwLockReadGuard, RwLockWriteGuard};
use std::time::Duration;

use tokio::sync::{watch, Mutex, Notify};
use tokio::task::spawn_blocking;
use tokio::time::{interval, MissedTickBehavior};

use nit_core::checkout::{Checkout, Found};
use nit_core::config::{Config, Home};
use nit_core::names::{Origin, ProfileName, RepoName};

use super::{Repo, RepoError};
use crate::database::Database;
use crate::runtime::Service;
use crate::state::AppState;
use crate::worktrees::Worktree;

/// How often the config file is looked at for a change made by hand.
const LOOK_EVERY: Duration = Duration::from_secs(10);

/// How a repo the config declares, or did, stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Standing {
    /// Registered, at the path the config says.
    Here,
    /// Being cloned to its path.
    Cloning,
    /// Not registered, and nothing done: why.
    Refused(String),
    /// Registered, but not as the config says: why. Declared at another
    /// path than nit has it, or out of the config but kept while nit
    /// tracks worktrees in it.
    Troubled(String),
}

/// How each declared repo stands, as the last reconcile left it. Shared
/// by the daemon's state; a clone is the same one.
#[derive(Debug, Clone, Default)]
pub struct Declarations {
    standings: Arc<RwLock<BTreeMap<RepoName, Standing>>>,
    /// Told when the config has been changed through nit.
    changed: Arc<Notify>,
    /// One reconcile at a time: two would clone one repo twice.
    running: Arc<Mutex<()>>,
}

impl Declarations {
    /// How `name` stands, if it is or was declared.
    pub fn standing(&self, name: &RepoName) -> Option<Standing> {
        self.read().get(name).cloned()
    }

    /// Say that the config has changed, so it is reconciled now.
    pub fn changed(&self) {
        self.changed.notify_one();
    }

    /// Bring what nit has registered into line with what `config`
    /// declares, cloning what is missing. Returns once every clone has
    /// finished.
    pub async fn reconcile(&self, config: &Config, db: &Database) {
        let _one = self.running.lock().await;
        let mut next = BTreeMap::new();
        let mut to_clone: Vec<(RepoName, Origin, PathBuf)> = Vec::new();
        for (name, origin, path) in config.declared() {
            let standing = match Self::settle(name, origin, path, db).await {
                Ok(Some(standing)) => standing,
                Ok(None) => {
                    to_clone.push((name.clone(), origin.clone(), path.to_path_buf()));
                    Standing::Cloning
                }
                Err(e) => Standing::Refused(e),
            };
            next.insert(name.clone(), standing);
        }
        for (profile, home) in config.homes() {
            let standing = match Self::house(profile.name(), home, db).await {
                Ok(_) => Standing::Here,
                Err(why) => {
                    tracing::warn!("repos: the profile `{}`'s home: {why}", profile.name());
                    Standing::Refused(why)
                }
            };
            next.insert(home.place().clone(), standing);
        }
        let declared: BTreeSet<&RepoName> = next.keys().collect();
        let gone = match Repo::ls(db).await {
            Ok(repos) => repos
                .into_iter()
                .filter(|repo| !declared.contains(repo.name()))
                .collect(),
            Err(e) => {
                tracing::warn!("repos: could not list the registered repos: {e}");
                Vec::new()
            }
        };
        for repo in gone {
            let name = repo.name().clone();
            match repo.delete(db).await {
                Ok(()) => tracing::info!("repos: forgot `{name}`, which is out of the config"),
                Err(e) => {
                    tracing::warn!("repos: `{name}` is out of the config, but kept: {e}");
                    next.insert(
                        name,
                        Standing::Troubled(format!("out of the config, but kept: {e}")),
                    );
                }
            }
        }
        *self.write() = next;

        for (name, origin, path) in to_clone {
            tracing::info!("repos: cloning {origin} to {} as `{name}`", path.display());
            let standing = match Self::clone(&name, origin, path, db).await {
                Ok(()) => Standing::Here,
                Err(why) => {
                    tracing::warn!("repos: `{name}`: {why}");
                    Standing::Refused(why)
                }
            };
            self.write().insert(name, standing);
        }
    }

    /// How a declared repo stands once registered if it can be without
    /// a clone; `None` if it is to be cloned. A refusal says why.
    async fn settle(
        name: &RepoName,
        origin: &Origin,
        path: &Path,
        db: &Database,
    ) -> Result<Option<Standing>, String> {
        let registered = Repo::find_by_name(name, db)
            .await
            .map_err(|e| e.to_string())?;
        if registered.is_some() {
            return Ok(Some(match Repo::declare(name, path, db).await {
                Ok(_) => Standing::Here,
                Err(e @ RepoError::Elsewhere { .. }) => Standing::Troubled(e.to_string()),
                Err(e) => return Err(e.to_string()),
            }));
        }
        let (origin, path) = (origin.clone(), path.to_path_buf());
        let found = spawn_blocking(move || Checkout::look(&origin, &path))
            .await
            .map_err(|e| e.to_string())?;
        match found {
            Found::Repo(checkout) => {
                Repo::declare(name, checkout.root(), db)
                    .await
                    .map_err(|e| e.to_string())?;
                Ok(Some(Standing::Here))
            }
            Found::Nothing => Ok(None),
            Found::Else(why) => Err(why),
        }
    }

    /// Know `profile`'s `home`, and record its standing worker there:
    /// the worker. Its directory is made if nothing is at its path; a
    /// refusal says why.
    ///
    /// NOTE(canonical): whoever is about to say something to a profile's
    /// standing worker gets it through here, so its directory is there
    /// before a session is started in it, whoever asks first.
    pub async fn house(
        profile: &ProfileName,
        home: &Home,
        db: &Database,
    ) -> Result<Worktree, String> {
        let place = Self::open(profile, home, db).await?;
        Worktree::stand(&place, db).await.map_err(|e| e.to_string())
    }

    /// Know `profile`'s `home`, its directory made if nothing is at its
    /// path: what a worker beside the standing one is started in. A
    /// refusal says why.
    pub async fn open(profile: &ProfileName, home: &Home, db: &Database) -> Result<Repo, String> {
        let path = home.path().to_path_buf();
        let made = spawn_blocking(move || match path.is_dir() {
            true => Ok(()),
            false => fs::create_dir_all(&path).map_err(|e| format!("{}: {e}", path.display())),
        });
        made.await.map_err(|e| e.to_string())??;
        Repo::house(home.place(), profile, home.path(), db)
            .await
            .map_err(|e| e.to_string())
    }

    async fn clone(
        name: &RepoName,
        origin: Origin,
        path: PathBuf,
        db: &Database,
    ) -> Result<(), String> {
        let checkout = spawn_blocking(move || Checkout::clone(&origin, &path))
            .await
            .map_err(|e| e.to_string())?
            .map_err(|e| e.to_string())?;
        Repo::declare(name, checkout.root(), db)
            .await
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    fn read(&self) -> RwLockReadGuard<'_, BTreeMap<RepoName, Standing>> {
        self.standings
            .read()
            .unwrap_or_else(PoisonError::into_inner)
    }

    fn write(&self) -> RwLockWriteGuard<'_, BTreeMap<RepoName, Standing>> {
        self.standings
            .write()
            .unwrap_or_else(PoisonError::into_inner)
    }
}

/// Reconciles the declared repos when the daemon starts, and again
/// whenever the config file changes: through nit at once, by hand
/// within [`LOOK_EVERY`]. A config that does not read is left until it
/// does: nothing is forgotten for a typo.
pub struct Reconciler;

#[async_trait::async_trait]
impl Service for Reconciler {
    type State = AppState;

    const NAME: &'static str = "repos";

    async fn run(state: AppState, mut shutdown_rx: watch::Receiver<()>) {
        let declarations = state.declared.clone();
        let file = state.paths.config_file();
        let mut look = interval(LOOK_EVERY);
        look.set_missed_tick_behavior(MissedTickBehavior::Delay);
        // The text last reconciled.
        let mut seen: Option<String> = None;
        loop {
            tokio::select! {
                _ = look.tick() => {}
                _ = declarations.changed.notified() => {}
                _ = shutdown_rx.changed() => return,
            }
            let text = match tokio::fs::read_to_string(&file).await {
                Ok(text) => text,
                Err(e) if e.kind() == ErrorKind::NotFound => String::new(),
                Err(e) => {
                    tracing::warn!("repos: {}: {e}", file.display());
                    continue;
                }
            };
            if seen.as_ref() == Some(&text) {
                continue;
            }
            let config = match Config::parse(&file, &text) {
                Ok(config) => config,
                Err(e) => {
                    tracing::warn!("repos: not reconciled until the config reads: {e}");
                    seen = Some(text);
                    continue;
                }
            };
            tokio::select! {
                _ = declarations.reconcile(&config, &state.db) => {}
                _ = shutdown_rx.changed() => return,
            }
            seen = Some(text);
        }
    }
}

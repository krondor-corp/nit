//! Documents: the workspace's shared context. A list on the left; on the
//! right, the selected document's editor, with a preview and its history.
//!
//! Saving names the version that was loaded, so a change someone else (or
//! an agent) made in the meantime is reported, not overwritten.

use nit_api::docs::{
    DocCat, DocCatOutput, DocHistory, DocLs, DocRm, DocSummary, DocVersion, DocWrite,
};
use wasm_bindgen_futures::spawn_local;
use web_sys::{HtmlInputElement, HtmlTextAreaElement};
use yew::prelude::*;
use yew_router::prelude::*;

use crate::api::{self, ApiError};
use crate::components::{self, Notice};
use crate::routes::{open_doc, DocLink, Route};
use crate::session::use_session;
use crate::util::{self, markdown};

#[derive(Properties, PartialEq)]
pub struct DocsProps {
    /// The document open in the editor, if any.
    #[prop_or_default]
    pub path: Option<String>,
}

#[function_component(Docs)]
pub fn docs(props: &DocsProps) -> Html {
    let session = use_session();
    // `None` while loading.
    let list = use_state(|| None::<Result<Vec<DocSummary>, String>>);
    // Bumped to read the list again after a change.
    let refresh = use_state(|| 0u32);

    {
        let list = list.clone();
        let workspace = session.workspace.clone();
        use_effect_with((workspace, *refresh), move |(workspace, _)| {
            let workspace = workspace.clone();
            spawn_local(async move {
                match api::call(Some(&workspace), &DocLs::default()).await {
                    Ok(out) => list.set(Some(Ok(out.documents))),
                    Err(ApiError::Unauthorized) => util::go_sign_in(),
                    Err(e) => list.set(Some(Err(e.to_string()))),
                }
            });
            || ()
        });
    }

    let on_changed = {
        let refresh = refresh.clone();
        Callback::from(move |_: ()| refresh.set(*refresh + 1))
    };

    html! {
        <div class="docs">
            <Sidebar list={(*list).clone()} current={props.path.clone()} />
            <section class="docs__editor">
                {
                    match &props.path {
                        // Keyed, so opening another document (or switching
                        // workspace) starts the editor afresh.
                        Some(path) => html! {
                            <Editor
                                key={format!("{}/{path}", session.workspace)}
                                path={path.clone()}
                                {on_changed}
                            />
                        },
                        None => html! {
                            <div class="empty">
                                <p>{ "Pick a document, or start a new one." }</p>
                                <p class="muted">
                                    { "Documents are this workspace's shared context: the skills, \
                                       docs and roadmaps its agents are given. Every change is kept \
                                       as a version." }
                                </p>
                            </div>
                        },
                    }
                }
            </section>
        </div>
    }
}

// ── The list ────────────────────────────────────────────────────────

#[derive(Properties, PartialEq)]
struct SidebarProps {
    list: Option<Result<Vec<DocSummary>, String>>,
    current: Option<String>,
}

#[function_component(Sidebar)]
fn sidebar(props: &SidebarProps) -> Html {
    let filter = use_state(String::new);
    let new_path = use_state(String::new);

    let on_filter = {
        let filter = filter.clone();
        Callback::from(move |e: InputEvent| {
            filter.set(e.target_unchecked_into::<HtmlInputElement>().value());
        })
    };
    let on_new_path = {
        let new_path = new_path.clone();
        Callback::from(move |e: InputEvent| {
            new_path.set(e.target_unchecked_into::<HtmlInputElement>().value());
        })
    };
    // Open the editor on the typed path. Nothing is created until it is
    // saved; a path the server won't take is refused there.
    let on_new = {
        let new_path = new_path.clone();
        Callback::from(move |e: SubmitEvent| {
            e.prevent_default();
            let path = new_path.trim().trim_matches('/').to_string();
            if path.is_empty() {
                return;
            }
            open_doc(&path);
            new_path.set(String::new());
        })
    };

    let body = match &props.list {
        None => html! { <p class="muted pad">{ "Loading\u{2026}" }</p> },
        Some(Err(why)) => html! { <p class="error pad">{ why.clone() }</p> },
        Some(Ok(documents)) if documents.is_empty() => html! {
            <p class="muted pad">{ "No documents yet." }</p>
        },
        Some(Ok(documents)) => {
            let needle = filter.to_lowercase();
            let shown: Vec<&DocSummary> = documents
                .iter()
                .filter(|doc| {
                    needle.is_empty()
                        || doc.path.to_lowercase().contains(&needle)
                        || doc.tags.iter().any(|tag| tag.contains(&needle))
                })
                .collect();
            if shown.is_empty() {
                html! { <p class="muted pad">{ "Nothing matches." }</p> }
            } else {
                html! {
                    <ul class="doclist">
                        { for shown.into_iter().map(|doc| {
                            let active = props.current.as_deref() == Some(doc.path.as_str());
                            html! {
                                <li key={doc.path.clone()}>
                                    <DocLink
                                        path={doc.path.clone()}
                                        classes={classes!("doclist__item", active.then_some("doclist__item--active"))}
                                    >
                                        <span class="doclist__path">{ doc.path.clone() }</span>
                                        <span class="doclist__meta">
                                            if !doc.tags.is_empty() {
                                                { components::tags(&doc.tags) }
                                            }
                                            <span class="muted">{ format!("v{} \u{b7} {}", doc.version, util::size(doc.size)) }</span>
                                        </span>
                                    </DocLink>
                                </li>
                            }
                        }) }
                    </ul>
                }
            }
        }
    };

    html! {
        <aside class="docs__sidebar">
            <form class="docs__new" onsubmit={on_new}>
                <input
                    type="text"
                    placeholder="new: skills/review.md"
                    value={(*new_path).clone()}
                    oninput={on_new_path}
                />
                <button type="submit" class="btn">{ "New" }</button>
            </form>
            <input
                class="docs__filter"
                type="search"
                placeholder="Filter by path or tag"
                value={(*filter).clone()}
                oninput={on_filter}
            />
            { body }
        </aside>
    }
}

// ── The editor ──────────────────────────────────────────────────────

#[derive(Clone, PartialEq)]
enum Load {
    Loading,
    Ready,
    Failed(String),
}

#[derive(Clone, Copy, PartialEq)]
enum Tab {
    Edit,
    Preview,
    History,
}

#[derive(Properties, PartialEq)]
struct EditorProps {
    path: String,
    /// The list is out of date: something was saved or deleted.
    on_changed: Callback<()>,
}

#[function_component(Editor)]
fn editor(props: &EditorProps) -> Html {
    let session = use_session();
    let navigator = use_navigator();
    let workspace = session.workspace.clone();
    let path = props.path.clone();

    let load = use_state(|| Load::Loading);
    let content = use_state(String::new);
    // Tags as typed, separated by spaces.
    let tags = use_state(String::new);
    // The version the editor's text is based on. 0: not created yet.
    let version = use_state(|| 0i64);
    // The content and tags as last loaded or saved, to tell what's unsaved.
    let saved = use_state(|| (String::new(), String::new()));
    let busy = use_state(|| false);
    let notice = use_state(|| None::<Notice>);
    // A save was refused because the document moved on.
    let conflict = use_state(|| false);
    let tab = use_state(|| Tab::Edit);
    let history = use_state(|| None::<Result<Vec<DocVersion>, String>>);
    // An earlier version being looked at, in the History tab.
    let viewing = use_state(|| None::<DocCatOutput>);

    // Read the document from the server, replacing what's in the editor.
    let reload = {
        let (load, content, tags, version, saved, notice, conflict, history, viewing) = (
            load.clone(),
            content.clone(),
            tags.clone(),
            version.clone(),
            saved.clone(),
            notice.clone(),
            conflict.clone(),
            history.clone(),
            viewing.clone(),
        );
        let (workspace, path) = (workspace.clone(), path.clone());
        Callback::from(move |_: ()| {
            let (load, content, tags, version, saved, notice, conflict, history, viewing) = (
                load.clone(),
                content.clone(),
                tags.clone(),
                version.clone(),
                saved.clone(),
                notice.clone(),
                conflict.clone(),
                history.clone(),
                viewing.clone(),
            );
            let (workspace, path) = (workspace.clone(), path.clone());
            spawn_local(async move {
                let input = DocCat {
                    path,
                    version: None,
                };
                conflict.set(false);
                history.set(None);
                viewing.set(None);
                match api::call(Some(&workspace), &input).await {
                    Ok(doc) => {
                        let typed = doc.tags.join(" ");
                        saved.set((doc.content.clone(), typed.clone()));
                        content.set(doc.content);
                        tags.set(typed);
                        version.set(doc.version);
                        notice.set(None);
                        load.set(Load::Ready);
                    }
                    // Nothing at this path: a new document, until saved.
                    Err(e) if e.is_failed() => {
                        saved.set((String::new(), String::new()));
                        content.set(String::new());
                        tags.set(String::new());
                        version.set(0);
                        notice.set(Some(Notice::info(
                            "New document. It is created when you save.",
                        )));
                        load.set(Load::Ready);
                    }
                    Err(ApiError::Unauthorized) => util::go_sign_in(),
                    Err(e) => load.set(Load::Failed(e.to_string())),
                }
            });
        })
    };

    {
        let reload = reload.clone();
        use_effect_with((), move |_| {
            reload.emit(());
            || ()
        });
    }

    let dirty = (*content != saved.0) || (*tags != saved.1);
    let is_new = *version == 0;

    let save = {
        let (content, tags, version, saved, busy, notice, conflict, history) = (
            content.clone(),
            tags.clone(),
            version.clone(),
            saved.clone(),
            busy.clone(),
            notice.clone(),
            conflict.clone(),
            history.clone(),
        );
        let (workspace, path) = (workspace.clone(), path.clone());
        let on_changed = props.on_changed.clone();
        Callback::from(move |_: ()| {
            if *busy {
                return;
            }
            busy.set(true);
            let input = DocWrite {
                path: path.clone(),
                content: (*content).clone(),
                tags: Some(util::parse_tags(&tags)),
                // Only if it is still the version this text started from.
                expect_version: Some(*version),
            };
            let (tags, version, saved, busy, notice, conflict, history) = (
                tags.clone(),
                version.clone(),
                saved.clone(),
                busy.clone(),
                notice.clone(),
                conflict.clone(),
                history.clone(),
            );
            let workspace = workspace.clone();
            let on_changed = on_changed.clone();
            spawn_local(async move {
                match api::call(Some(&workspace), &input).await {
                    Ok(written) => {
                        let typed = input.tags.clone().unwrap_or_default().join(" ");
                        saved.set((input.content.clone(), typed.clone()));
                        tags.set(typed);
                        version.set(written.version);
                        conflict.set(false);
                        history.set(None);
                        notice.set(Some(Notice::good(if written.created {
                            format!("Created (v{}).", written.version)
                        } else if written.changed {
                            format!("Saved (v{}).", written.version)
                        } else {
                            "Nothing to save.".to_string()
                        })));
                        on_changed.emit(());
                    }
                    Err(ApiError::Unauthorized) => util::go_sign_in(),
                    Err(e) => {
                        // The document moved on while this was being edited.
                        conflict.set(e.is_failed() && e.to_string().contains("is at version"));
                        notice.set(Some(Notice::bad(e.to_string())));
                    }
                }
                busy.set(false);
            });
        })
    };

    let delete = {
        let (busy, notice) = (busy.clone(), notice.clone());
        let (workspace, path) = (workspace.clone(), path.clone());
        let on_changed = props.on_changed.clone();
        Callback::from(move |_: MouseEvent| {
            if *busy || !util::confirm(&format!("Delete {path}? Its history is kept.")) {
                return;
            }
            busy.set(true);
            let (busy, notice) = (busy.clone(), notice.clone());
            let (workspace, path) = (workspace.clone(), path.clone());
            let on_changed = on_changed.clone();
            let navigator = navigator.clone();
            spawn_local(async move {
                let input = DocRm {
                    path,
                    expect_version: None,
                };
                match api::call(Some(&workspace), &input).await {
                    Ok(_) => {
                        on_changed.emit(());
                        if let Some(navigator) = navigator {
                            navigator.push(&Route::Docs);
                        }
                    }
                    Err(ApiError::Unauthorized) => util::go_sign_in(),
                    Err(e) => {
                        notice.set(Some(Notice::bad(e.to_string())));
                        busy.set(false);
                    }
                }
            });
        })
    };

    let on_content = {
        let content = content.clone();
        Callback::from(move |e: InputEvent| {
            content.set(e.target_unchecked_into::<HtmlTextAreaElement>().value());
        })
    };
    let on_tags = {
        let tags = tags.clone();
        Callback::from(move |e: InputEvent| {
            tags.set(e.target_unchecked_into::<HtmlInputElement>().value());
        })
    };
    // Ctrl-S / Cmd-S saves.
    let on_keydown = {
        let save = save.clone();
        Callback::from(move |e: KeyboardEvent| {
            if (e.ctrl_key() || e.meta_key()) && e.key().eq_ignore_ascii_case("s") {
                e.prevent_default();
                save.emit(());
            }
        })
    };
    let on_save_click = {
        let save = save.clone();
        Callback::from(move |_: MouseEvent| save.emit(()))
    };
    let on_reload_click = {
        let reload = reload.clone();
        Callback::from(move |_: MouseEvent| reload.emit(()))
    };

    // Opening the History tab reads the history, once per version.
    let show = |target: Tab| {
        let (tab, history, viewing) = (tab.clone(), history.clone(), viewing.clone());
        let (workspace, path) = (workspace.clone(), path.clone());
        Callback::from(move |_: MouseEvent| {
            tab.set(target);
            if target != Tab::History || history.is_some() {
                return;
            }
            viewing.set(None);
            let history = history.clone();
            let (workspace, path) = (workspace.clone(), path.clone());
            spawn_local(async move {
                match api::call(Some(&workspace), &DocHistory { path }).await {
                    Ok(out) => history.set(Some(Ok(out.versions))),
                    Err(ApiError::Unauthorized) => util::go_sign_in(),
                    Err(e) => history.set(Some(Err(e.to_string()))),
                }
            });
        })
    };
    let tab_button = |target: Tab, label: &str| {
        html! {
            <button
                type="button"
                class={classes!("tab", (*tab == target).then_some("tab--active"))}
                onclick={show(target)}
            >
                { label.to_string() }
            </button>
        }
    };

    // Look at an earlier version.
    let view = |number: i64| {
        let (viewing, notice) = (viewing.clone(), notice.clone());
        let (workspace, path) = (workspace.clone(), path.clone());
        Callback::from(move |_: MouseEvent| {
            let (viewing, notice) = (viewing.clone(), notice.clone());
            let (workspace, path) = (workspace.clone(), path.clone());
            spawn_local(async move {
                let input = DocCat {
                    path,
                    version: Some(number),
                };
                match api::call(Some(&workspace), &input).await {
                    Ok(doc) => viewing.set(Some(doc)),
                    Err(ApiError::Unauthorized) => util::go_sign_in(),
                    Err(e) => notice.set(Some(Notice::bad(e.to_string()))),
                }
            });
        })
    };
    // Put the version being looked at into the editor, unsaved.
    let restore = {
        let (content, tags, tab, viewing, notice) = (
            content.clone(),
            tags.clone(),
            tab.clone(),
            viewing.clone(),
            notice.clone(),
        );
        Callback::from(move |_: MouseEvent| {
            let Some(old) = (*viewing).clone() else {
                return;
            };
            content.set(old.content);
            tags.set(old.tags.join(" "));
            tab.set(Tab::Edit);
            viewing.set(None);
            notice.set(Some(Notice::info(format!(
                "Version {} is in the editor. Save to make it the latest.",
                old.version
            ))));
        })
    };

    match &*load {
        Load::Loading => return html! { <p class="muted pad">{ "Loading\u{2026}" }</p> },
        Load::Failed(why) => {
            return html! {
                <div class="pad">
                    <p class="error">{ why.clone() }</p>
                    <button type="button" class="btn" onclick={on_reload_click}>{ "Try again" }</button>
                </div>
            };
        }
        Load::Ready => {}
    }

    let body = match *tab {
        Tab::Edit => html! {
            <textarea
                class="editor__text"
                spellcheck="false"
                placeholder="Markdown\u{2026}"
                value={(*content).clone()}
                oninput={on_content}
                onkeydown={on_keydown}
            />
        },
        Tab::Preview => html! {
            <div class="editor__preview prose">
                { Html::from_html_unchecked(markdown::render(&content).into()) }
            </div>
        },
        Tab::History => html! {
            <div class="editor__history">
                {
                    match &*history {
                        None => html! { <p class="muted pad">{ "Loading\u{2026}" }</p> },
                        Some(Err(why)) => html! { <p class="error pad">{ why.clone() }</p> },
                        Some(Ok(versions)) if versions.is_empty() => html! {
                            <p class="muted pad">{ "No history yet: this document hasn't been saved." }</p>
                        },
                        Some(Ok(versions)) => html! {
                            <ul class="history">
                                { for versions.iter().map(|v| {
                                    let looking = viewing.as_ref().is_some_and(|old| old.version == v.version);
                                    html! {
                                        <li key={v.version} class={classes!("history__row", looking.then_some("history__row--active"))}>
                                            <span class="history__version">{ format!("v{}", v.version) }</span>
                                            <span>{ util::short_time(&v.created_at) }</span>
                                            <span class="muted">
                                                { format!(
                                                    "{} via {}",
                                                    v.author.as_deref().unwrap_or("a removed account"),
                                                    v.via
                                                ) }
                                            </span>
                                            if v.deleted {
                                                <span class="tag">{ "deleted" }</span>
                                            } else {
                                                <span class="muted">{ util::size(v.size) }</span>
                                                <button type="button" class="btn btn--quiet" onclick={view(v.version)}>
                                                    { "View" }
                                                </button>
                                            }
                                        </li>
                                    }
                                }) }
                            </ul>
                        },
                    }
                }
                if let Some(old) = &*viewing {
                    <div class="history__view">
                        <div class="history__viewbar">
                            <strong>{ format!("Version {}", old.version) }</strong>
                            { components::tags(&old.tags) }
                            <span class="header__spacer"></span>
                            <button type="button" class="btn" onclick={restore}>
                                { "Restore into the editor" }
                            </button>
                        </div>
                        <pre class="history__content">{ old.content.clone() }</pre>
                    </div>
                }
            </div>
        },
    };

    html! {
        <div class="editor">
            <div class="editor__bar">
                <span class="editor__path">{ path.clone() }</span>
                <span class="tag">{ if is_new { "new".to_string() } else { format!("v{}", *version) } }</span>
                if dirty {
                    <span class="editor__dirty">{ "unsaved" }</span>
                }
                <span class="header__spacer"></span>
                { tab_button(Tab::Edit, "Edit") }
                { tab_button(Tab::Preview, "Preview") }
                { tab_button(Tab::History, "History") }
                if !is_new {
                    <button type="button" class="btn btn--quiet btn--danger" onclick={delete} disabled={*busy}>
                        { "Delete" }
                    </button>
                }
                <button
                    type="button"
                    class="btn btn--primary"
                    onclick={on_save_click}
                    disabled={*busy || !(dirty || is_new)}
                    title="Ctrl-S"
                >
                    { if *busy { "Saving\u{2026}" } else { "Save" } }
                </button>
            </div>
            if let Some(n) = &*notice {
                <div class="editor__notice">
                    { components::notice(n) }
                    if *conflict {
                        <button type="button" class="btn" onclick={on_reload_click}>
                            { "Load the latest (discard my changes)" }
                        </button>
                    }
                </div>
            }
            <div class="editor__tags">
                <label for="tags">{ "Tags" }</label>
                <input
                    id="tags"
                    type="text"
                    placeholder="skill lang/rust"
                    value={(*tags).clone()}
                    oninput={on_tags}
                />
            </div>
            { body }
        </div>
    }
}

//! Settings: who you are, your workspaces, and how to connect the CLI and
//! an agent to this server.

use yew::prelude::*;

use crate::components::field;
use crate::session::use_session;
use crate::util;

#[function_component(Settings)]
pub fn settings() -> Html {
    let session = use_session();
    let me = &session.me;
    let origin = util::origin();

    html! {
        <>
            <h1>{ "Settings" }</h1>

            <section class="card">
                <h2>{ "Account" }</h2>
                { field("Email", &me.email) }
                { field("Name", &me.name) }
                if me.is_admin {
                    <p class="muted">{ "You administer this server." }</p>
                }
            </section>

            <section class="card">
                <h2>{ "Workspaces" }</h2>
                <p class="muted">
                    { "A workspace owns its documents. The one in use is chosen in the header." }
                </p>
                <ul class="plain">
                    { for me.workspaces.iter().map(|w| html! {
                        <li>
                            <strong>{ w.name.clone() }</strong>
                            { format!(" ({}), {}", w.slug, w.role) }
                            if w.slug == session.workspace {
                                <span class="tag">{ "in use" }</span>
                            }
                        </li>
                    }) }
                </ul>
            </section>

            <section class="card">
                <h2>{ "Connect the command line" }</h2>
                <p class="muted">{ "A browser approves the machine; it gets its own key." }</p>
                <pre>{ format!("nit login --server {origin}\nnit docs ls") }</pre>
            </section>

            <section class="card">
                <h2>{ "Connect an agent" }</h2>
                <p class="muted">
                    { "After `nit login`, this prints the entry for an agent's MCP config \
                       (it contains that machine's key). The agent can then read and edit \
                       this workspace's documents." }
                </p>
                <pre>{ "nit mcp config" }</pre>
                { field("MCP endpoint", &format!("{origin}/mcp")) }
            </section>
        </>
    }
}

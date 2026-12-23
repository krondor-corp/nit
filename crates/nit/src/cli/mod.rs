//! The `nit` command line.
//!
//! Every subcommand is a struct implementing [`op::Op`]; what each runs
//! against is in [`crate::context`]. Results go to stdout (as JSON under
//! `--json`); progress and errors go to stderr.

#[macro_use]
pub mod op;

pub mod client;
pub mod commands;
pub mod editor;
pub mod ui;

use clap::Parser;
use nit_core::VERSION;

#[derive(Parser, Debug)]
#[command(
    name = "nit",
    version = VERSION,
    about = "Worktrees and the agents working in them",
    disable_help_subcommand = true,
    after_help = "With no command, in a terminal, nit opens its terminal UI.\nUse `nit <command> --help` for more about a command."
)]
pub struct Cli {
    /// Print results as JSON
    #[arg(long, global = true)]
    pub json: bool,

    /// Plain output: no color or symbols (for scripts)
    #[arg(long, global = true)]
    pub plain: bool,

    #[command(subcommand)]
    pub command: Option<Command>,
}

// What each command is for is the doc comment on its own struct.
crate::command_enum! {
    (Tui, commands::Tui),
    (Web, commands::Web),
    #[command(visible_alias = "wt")]
    (Worktree, commands::Worktree),
    (Spawn, commands::Spawn),
    #[command(visible_alias = "workers")]
    (Worker, commands::Worker),
    (Issue, commands::Issue),
    (Repo, commands::Repo),
    (Schedule, commands::Schedule),
    (Config, commands::Config),
    (Daemon, commands::Daemon),
    (Serve, commands::Serve),
    (Info, commands::Info),
    (Mcp, commands::Mcp),
    #[command(hide = true)]
    (Hook, commands::Hook),
    (Version, commands::Version),
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use clap::CommandFactory;
    use nit_server::server::procedures;
    use nit_server::state::MCP_CATALOGUE;

    use super::*;
    use crate::cli::op::{LogSink, Op};

    fn sink(args: &[&str]) -> LogSink {
        Cli::parse_from(args)
            .command
            .expect("a subcommand")
            .log_sink()
    }

    /// Walk `root` along `path`, matching canonical subcommand names.
    fn find_subcommand<'a>(root: &'a clap::Command, path: &[&str]) -> Option<&'a clap::Command> {
        let mut current = root;
        for &part in path {
            current = current
                .get_subcommands()
                .find(|sub| sub.get_name() == part)?;
        }
        Some(current)
    }

    /// Walk `root` along words from a `` `nit …` `` reference, accepting
    /// canonical names and aliases, and return whether the subcommand
    /// path is valid.
    fn cli_reference_exists(root: &clap::Command, words: &[&str]) -> bool {
        let mut current = root;
        for &word in words {
            if word.starts_with('-') || word.starts_with('<') || word.starts_with('[') {
                break;
            }
            // Stop once we reach a leaf command (remaining words are positional args).
            if !current.has_subcommands() {
                return true;
            }
            match current.get_subcommands().find(|sub| {
                sub.get_name() == word || sub.get_all_aliases().any(|alias| alias == word)
            }) {
                Some(next) => current = next,
                None => return false,
            }
        }
        true
    }

    /// Every backticked `` `nit …` `` command inside `text`, as its words after `nit`.
    fn nit_references(text: &str) -> Vec<Vec<&str>> {
        let mut found = Vec::new();
        let mut rest = text;
        while let Some(open) = rest.find('`') {
            rest = &rest[open + 1..];
            let Some(close) = rest.find('`') else {
                break;
            };
            let span = &rest[..close];
            rest = &rest[close + 1..];
            let words: Vec<&str> = span.split_whitespace().collect();
            if words.first() == Some(&"nit") && words.len() > 1 {
                found.push(words[1..].to_vec());
            }
        }
        found
    }

    /// Collect every help string on `cmd` and its descendants.
    fn collect_help_texts(cmd: &clap::Command, prefix: &str, out: &mut Vec<(String, String)>) {
        let here = if prefix.is_empty() {
            cmd.get_name().to_string()
        } else {
            format!("{prefix} {}", cmd.get_name())
        };
        for text in [
            cmd.get_about(),
            cmd.get_long_about(),
            cmd.get_before_help(),
            cmd.get_after_help(),
        ]
        .into_iter()
        .flatten()
        {
            out.push((here.clone(), text.to_string()));
        }
        for arg in cmd.get_arguments() {
            for text in [arg.get_help(), arg.get_long_help()].into_iter().flatten() {
                out.push((format!("{here} ({})", arg.get_id()), text.to_string()));
            }
        }
        for sub in cmd.get_subcommands() {
            collect_help_texts(sub, &here, out);
        }
    }

    #[test]
    fn only_the_daemon_itself_logs_as_one() {
        assert_eq!(sink(&["nit", "serve"]), LogSink::Daemon);
        assert_eq!(sink(&["nit", "serve", "--detached"]), LogSink::Daemon);
    }

    #[test]
    fn everything_else_logs_to_stderr() {
        for args in [
            &["nit", "daemon", "status"][..],
            &["nit", "daemon", "start"],
            &["nit", "wt", "ls"],
            &["nit", "config", "prompt", "show"],
            &["nit", "hook", "idle"],
            &["nit", "version"],
        ] {
            assert_eq!(sink(args), LogSink::Stderr, "{args:?}");
        }
    }

    #[test]
    fn issue_show_is_renamed_to_issue_get_not_aliased() {
        assert!(Cli::try_parse_from(["nit", "issue", "show"]).is_err());
        assert!(Cli::try_parse_from(["nit", "issue", "get"]).is_ok());
        assert!(Cli::try_parse_from(["nit", "issue", "get", "KRO-12"]).is_ok());
        assert!(Cli::try_parse_from(["nit", "repo", "issues"]).is_ok());
        assert!(Cli::try_parse_from(["nit", "repo", "issues", "app"]).is_ok());
    }

    #[test]
    fn every_mcp_tool_maps_to_a_cli_command_of_the_same_noun_and_verb() {
        // MCP tools that deliberately live elsewhere in the CLI.
        const RELOCATED: &[(&str, &[&str])] = &[
            // Everything configured lives under `nit config`.
            ("agent_ls", &["config", "agent", "ls"]),
            // Top-level `nit info`.
            ("server_info", &["info"]),
        ];
        // MCP tools whose subject has no CLI command group (handled in TUI/web/MCP).
        const MCP_ONLY: &[(&str, &str)] = &[
            ("thread_ls", "thread"),
            ("thread_get", "thread"),
            ("thread_say", "thread"),
            ("thread_close", "thread"),
        ];

        let root = Cli::command();
        let catalogue: HashSet<&str> = MCP_CATALOGUE.iter().copied().collect();

        for &(tool, _) in RELOCATED {
            assert!(
                catalogue.contains(tool),
                "stale RELOCATED exception `{tool}` is not in MCP_CATALOGUE"
            );
        }
        for &(tool, noun) in MCP_ONLY {
            assert!(
                catalogue.contains(tool),
                "stale MCP_ONLY exception `{tool}` is not in MCP_CATALOGUE"
            );
            assert!(
                find_subcommand(&root, &[noun]).is_none(),
                "CLI now has `nit {noun}`: remove `{tool}` from MCP_ONLY and match names"
            );
        }

        for &tool in MCP_CATALOGUE {
            if let Some(&(_, path)) = RELOCATED.iter().find(|&&(name, _)| name == tool) {
                assert!(
                    find_subcommand(&root, path).is_some(),
                    "MCP tool `{tool}` expected CLI command `nit {}`",
                    path.join(" ")
                );
                continue;
            }
            if MCP_ONLY.iter().any(|&(name, _)| name == tool) {
                continue;
            }
            let parts: Vec<&str> = tool.split('_').collect();
            assert_eq!(
                parts.len(),
                2,
                "MCP tool `{tool}` must be `<noun>_<verb>` matching `nit <noun> <verb>`"
            );
            assert!(
                find_subcommand(&root, &parts).is_some(),
                "MCP tool `{tool}` has no matching CLI command `nit {} {}`",
                parts[0],
                parts[1]
            );
        }
    }

    #[test]
    fn no_cli_help_text_names_a_command_that_does_not_exist() {
        let root = Cli::command();
        let mut texts = Vec::new();
        collect_help_texts(&root, "", &mut texts);

        for (where_from, text) in texts {
            for words in nit_references(&text) {
                assert!(
                    cli_reference_exists(&root, &words),
                    "CLI help for `{where_from}` names `nit {}`, which does not exist",
                    words.join(" ")
                );
            }
        }
    }

    #[test]
    fn no_mcp_tool_description_names_a_missing_tool_or_cli_command() {
        let root = Cli::command();
        let registry = procedures::registry();
        let all_procedures: HashSet<String> = registry
            .list()
            .into_iter()
            .filter_map(|p| p["name"].as_str().map(String::from))
            .collect();
        let catalogue: HashSet<&str> = MCP_CATALOGUE.iter().copied().collect();

        for procedure in registry.list() {
            let name = procedure["name"].as_str().unwrap_or_default();
            if !catalogue.contains(name) {
                continue;
            }
            let mut texts = Vec::new();
            if let Some(desc) = procedure["description"].as_str() {
                texts.push(("description".to_string(), desc.to_string()));
            }
            if let Some(props) = procedure["inputSchema"]["properties"].as_object() {
                for (field, schema) in props {
                    if let Some(desc) = schema["description"].as_str() {
                        texts.push((format!("input.{field}"), desc.to_string()));
                    }
                }
            }
            for (where_from, text) in texts {
                for words in nit_references(&text) {
                    assert!(
                        cli_reference_exists(&root, &words),
                        "MCP tool `{name}` ({where_from}) names `nit {}`, which does not exist",
                        words.join(" ")
                    );
                }
                for token in text.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_')) {
                    if all_procedures.contains(token) {
                        assert!(
                            catalogue.contains(token),
                            "MCP tool `{name}` ({where_from}) names `{token}`, which is not an MCP tool"
                        );
                    }
                }
            }
        }
    }
}

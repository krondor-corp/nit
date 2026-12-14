//! Settings the config once had, refused by name: each with what
//! replaces it, written out from what the file says, so the message is
//! enough to fix the file.
//!
//! * `linear_key_file` at the top: a profile's `key_file`.
//! * `profile`, `team`, `project` and `pickup` under `[repos.<name>]`: a
//!   project's, under `[projects.<name>]`; a rule written in place in
//!   that `pickup` is one under `[rules.<name>]`, listed by its name.

use toml::{Table, Value};

/// What a repo's section once said about Linear.
const IN_LINEAR: [&str; 4] = ["profile", "team", "project", "pickup"];

/// Why `file` is in a shape the config no longer has, and how to write
/// it now; `None` if it isn't.
pub(super) fn refused(file: &Table) -> Option<String> {
    let mut said = Vec::new();
    if let Some(key_file) = file.get("linear_key_file") {
        said.push(format!(
            "`linear_key_file` is no longer read: a Linear key is a profile's. Write it as\n\n\
             \x20 [profiles.linear]            # any name\n\
             \x20 key_file = {key_file}\n\
             \x20 team = \"ENG\"                 # the team its projects are in, unless they say\n\n\
             and take `linear_key_file` out. The daemon's LINEAR_API_KEY is not read either."
        ));
    }
    let repos = file.get("repos").and_then(Value::as_table);
    for (name, section) in repos.into_iter().flatten() {
        let Some(section) = section.as_table() else {
            continue;
        };
        if let Some(why) = in_linear(name, section) {
            said.push(why);
        }
    }
    (!said.is_empty()).then(|| said.join("\n\n"))
}

/// Why the repo `name`'s `section` is refused, if it says where its
/// issues are in Linear.
fn in_linear(name: &str, section: &Table) -> Option<String> {
    let old: Vec<&str> = IN_LINEAR
        .into_iter()
        .filter(|key| section.contains_key(*key))
        .collect();
    if old.is_empty() {
        return None;
    }
    let listed = old
        .iter()
        .map(|key| format!("`{key}`"))
        .collect::<Vec<_>>()
        .join(", ");
    let mut project = format!("  [projects.{name}]\n  repo = \"{name}\"\n");
    for (key, as_key) in [
        ("profile", "profile"),
        ("team", "team"),
        ("project", "linear_project"),
    ] {
        if let Some(value) = section.get(key) {
            project.push_str(&format!("  {as_key} = {value}\n"));
        }
    }
    let mut rules = String::new();
    if let Some(pickup) = section.get("pickup").and_then(Value::as_array) {
        let mut names = Vec::new();
        for (at, entry) in pickup.iter().enumerate() {
            match entry {
                Value::Table(rule) => {
                    let rule_name = format!("{name}-{}", at + 1);
                    rules.push_str(&format!("  [rules.{rule_name}]\n"));
                    for (key, value) in rule {
                        rules.push_str(&format!("  {key} = {value}\n"));
                    }
                    rules.push('\n');
                    names.push(Value::String(rule_name));
                }
                other => names.push(other.clone()),
            }
        }
        project.push_str(&format!("  pickup = {}\n", Value::Array(names)));
    }
    let mut why = format!(
        "repos.{name}: {listed} no longer go in a repo's section: where its issues are in \
         Linear is a project's. Take them out of [repos.{name}] and write\n\n{project}"
    );
    if !rules.is_empty() {
        why.push_str(&format!(
            "\nwith each rule written in place in its `pickup` defined once, by name (`--rule` \
             takes that name, not a number):\n\n{rules}"
        ));
        why.truncate(why.trim_end().len());
    }
    if !section.contains_key("project") {
        why.push_str(
            "\n\n(`linear_project` names a project in Linear; left out, the project is the \
             team's every issue.)",
        );
    }
    Some(why)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn said(text: &str) -> Option<String> {
        refused(&text.parse::<Table>().unwrap())
    }

    #[test]
    fn a_config_in_the_new_shape_is_not_refused() {
        assert_eq!(said(""), None);
        assert_eq!(
            said("[repos.app]\nbase = \"origin/main\"\n[projects.app]\nteam = \"KRO\"\n"),
            None
        );
    }

    #[test]
    fn a_top_level_key_file_is_refused_with_the_profile_that_replaces_it() {
        let why = said("linear_key_file = \"~/.config/nit/linear-key\"\n").unwrap();
        assert!(why.contains("`linear_key_file` is no longer read"), "{why}");
        assert!(why.contains("[profiles.linear]"), "{why}");
        assert!(
            why.contains("key_file = \"~/.config/nit/linear-key\""),
            "{why}"
        );
        assert!(why.contains("LINEAR_API_KEY"), "{why}");
    }

    #[test]
    fn a_repo_s_linear_settings_are_refused_with_the_project_that_replaces_them() {
        let why = said(
            "[rules.bot]\nagent = \"claude\"\n\
             [repos.app]\nbase = \"origin/main\"\nteam = \"KRO\"\nproject = \"App\"\n\
             pickup = [\"bot\", { agent = \"opus\", labels = [\"hard\"] }]\n",
        )
        .unwrap();
        assert!(
            why.starts_with("repos.app: `team`, `project`, `pickup` no longer go"),
            "{why}"
        );
        assert!(
            why.contains(
                "  [projects.app]\n  repo = \"app\"\n  team = \"KRO\"\n  \
                 linear_project = \"App\"\n  pickup = [\"bot\", \"app-2\"]\n"
            ),
            "{why}"
        );
        assert!(
            why.contains("  [rules.app-2]\n  agent = \"opus\"\n  labels = [\"hard\"]"),
            "{why}"
        );
        assert!(why.contains("not a number"), "{why}");
    }

    #[test]
    fn every_old_setting_in_a_file_is_named_at_once() {
        let why = said(
            "linear_key_file = \"/k\"\n\
             [repos.app]\nteam = \"KRO\"\n[repos.api]\nprofile = \"work\"\n",
        )
        .unwrap();
        assert!(why.contains("linear_key_file"), "{why}");
        assert!(why.contains("repos.app: `team`"), "{why}");
        assert!(why.contains("repos.api: `profile`"), "{why}");
        assert!(why.contains("the team's every issue"), "{why}");
    }
}

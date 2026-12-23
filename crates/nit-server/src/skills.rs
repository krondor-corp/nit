//! [`Skill`] — a guide, in the Agent Skills format (agentskills.io),
//! that teaches an agent one kind of work with nit.
//!
//! nit's own live in the repo's root `skills/<name>/SKILL.md` (where
//! `npx skills add` looks) and are compiled into the binary. Delivery
//! hands them out as MCP prompts, which a harness shows as slash
//! commands: an agent connected to nit has them with nothing installed.

use std::sync::LazyLock;

/// The longest a skill's name may be, as the format has it.
const MAX_NAME_CHARS: usize = 64;

/// The longest a skill's description may be, as the format has it.
const MAX_DESCRIPTION_CHARS: usize = 1024;

/// Every skill's file, by folder name. Add a skill by adding its folder
/// under the repo's `skills/` and a line here.
const FILES: &[(&str, &str)] = &[("nit", include_str!("../../../skills/nit/SKILL.md"))];

static BUILTIN: LazyLock<Vec<Skill>> = LazyLock::new(|| {
    FILES
        .iter()
        .map(|(folder, raw)| {
            // A test parses every one, so a bad one fails CI, not boot.
            Skill::parse(raw).unwrap_or_else(|e| panic!("skill {folder}: {e}"))
        })
        .collect()
});

/// What a file lacks to be a skill.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SkillError {
    #[error("no frontmatter: it starts with `---`, and a line `---` ends it")]
    MissingFrontmatter,
    #[error("no name")]
    MissingName,
    #[error(
        "its name is not lowercase letters, digits and single hyphens, at most \
         {MAX_NAME_CHARS} characters"
    )]
    InvalidName,
    #[error("no description")]
    MissingDescription,
    #[error("its description is over {MAX_DESCRIPTION_CHARS} characters")]
    DescriptionTooLong,
}

/// One valid skill.
#[derive(Debug, Clone)]
pub struct Skill {
    name: String,
    description: String,
    /// The whole file, frontmatter included: what an agent installs as
    /// the skill's `SKILL.md`.
    markdown: String,
    /// Where the instructions start in `markdown`, after the
    /// frontmatter.
    body_start: usize,
}

impl Skill {
    /// Read a skill's file, holding it to what the format requires:
    /// frontmatter with a kebab-case `name` and a `description`, each on
    /// one line.
    pub fn parse(raw: &str) -> Result<Self, SkillError> {
        let rest = raw
            .strip_prefix("---\n")
            .ok_or(SkillError::MissingFrontmatter)?;
        let end = rest.find("\n---\n").ok_or(SkillError::MissingFrontmatter)?;
        let field = |key: &str| {
            rest[..end]
                .lines()
                .find_map(|line| line.strip_prefix(key)?.strip_prefix(':'))
                .map(|value| value.trim().trim_matches('"').to_string())
                .filter(|value| !value.is_empty())
        };
        let name = field("name").ok_or(SkillError::MissingName)?;
        let kebab = name.split('-').all(|part| {
            !part.is_empty() && part.chars().all(|c| matches!(c, 'a'..='z' | '0'..='9'))
        });
        if !kebab || name.len() > MAX_NAME_CHARS {
            return Err(SkillError::InvalidName);
        }
        let description = field("description").ok_or(SkillError::MissingDescription)?;
        if description.chars().count() > MAX_DESCRIPTION_CHARS {
            return Err(SkillError::DescriptionTooLong);
        }
        Ok(Self {
            name,
            description,
            markdown: raw.to_string(),
            body_start: "---\n".len() + end + "\n---\n".len(),
        })
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn description(&self) -> &str {
        &self.description
    }

    /// The whole `SKILL.md`, byte for byte.
    pub fn markdown(&self) -> &str {
        &self.markdown
    }

    /// The instructions alone, without the frontmatter.
    pub fn body(&self) -> &str {
        self.markdown[self.body_start..].trim()
    }

    /// nit's own skills, compiled in.
    pub fn builtin() -> &'static [Skill] {
        &BUILTIN
    }

    /// One of them, by name.
    pub fn named(name: &str) -> Option<&'static Skill> {
        Self::builtin().iter().find(|skill| skill.name == name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::server::procedures;

    #[test]
    fn every_skill_nit_ships_is_one_and_is_named_for_its_folder() {
        for (folder, raw) in FILES {
            let skill = Skill::parse(raw).unwrap_or_else(|e| panic!("skill {folder}: {e}"));
            assert_eq!(skill.name(), *folder);
            assert!(!skill.body().is_empty(), "{folder}");
            assert!(!skill.body().starts_with("---"), "{folder}");
        }
    }

    #[test]
    fn no_skill_names_a_tool_nit_does_not_have() {
        let known = procedures::registry().names();
        for skill in Skill::builtin() {
            let mut rest = skill.body();
            while let Some(open) = rest.find('`') {
                rest = &rest[open + 1..];
                let Some(close) = rest.find('`') else { break };
                let word = &rest[..close];
                rest = &rest[close + 1..];
                // What reads as a tool: `noun_verb`.
                let tool =
                    word.contains('_') && word.chars().all(|c| c.is_ascii_lowercase() || c == '_');
                assert!(
                    !tool || known.contains(&word),
                    "the skill `{}` names `{word}`, which is no tool of nit's",
                    skill.name()
                );
            }
        }
    }

    #[test]
    fn a_file_that_is_no_skill_is_refused_saying_what_it_lacks() {
        let lacks = |raw: &str| Skill::parse(raw).unwrap_err();
        assert_eq!(lacks("# Just a note\n"), SkillError::MissingFrontmatter);
        assert_eq!(
            lacks("---\ndescription: x\n---\nbody\n"),
            SkillError::MissingName
        );
        assert_eq!(
            lacks("---\nname: Not Kebab\ndescription: x\n---\nbody\n"),
            SkillError::InvalidName
        );
        assert_eq!(
            lacks("---\nname: fine\n---\nbody\n"),
            SkillError::MissingDescription
        );
    }
}

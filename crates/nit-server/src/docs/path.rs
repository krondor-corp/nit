//! A document's path, and a tag: both checked once, at the edge.

use std::fmt;

/// The longest a path may be.
const PATH_MAX: usize = 255;
/// The longest a tag may be.
const TAG_MAX: usize = 64;

/// A document's path in its workspace: relative, `/`-separated segments
/// of letters, digits, `.`, `_` and `-`. `skills/rust/errors.md`.
///
/// Holding one is proof it is well formed: no `..`, no empty segment, no
/// leading or trailing slash.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct DocPath(String);

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PathError {
    #[error("a path can't be empty")]
    Empty,
    #[error("a path can be at most {PATH_MAX} characters")]
    TooLong,
    #[error("a path is relative: it can't start or end with `/`, or have an empty segment")]
    EmptySegment,
    #[error("`{0}` is not a path segment")]
    DotSegment(String),
    #[error(
        "`{0}` can't be in a path: use letters, digits, `.`, `_`, `-`, and `/` between segments"
    )]
    BadCharacter(char),
}

impl DocPath {
    pub fn new(raw: &str) -> Result<Self, PathError> {
        if raw.is_empty() {
            return Err(PathError::Empty);
        }
        if raw.len() > PATH_MAX {
            return Err(PathError::TooLong);
        }
        for segment in raw.split('/') {
            if segment.is_empty() {
                return Err(PathError::EmptySegment);
            }
            if segment == "." || segment == ".." {
                return Err(PathError::DotSegment(segment.to_string()));
            }
            if let Some(bad) = segment
                .chars()
                .find(|c| !(c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-')))
            {
                return Err(PathError::BadCharacter(bad));
            }
        }
        Ok(Self(raw.to_string()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for DocPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// A tag: lowercase letters, digits, `-`, `_`, and `/` or `:` to
/// namespace (`skill`, `lang/rust`, `repo:nit`).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Tag(String);

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum TagError {
    #[error("a tag can't be empty")]
    Empty,
    #[error("a tag can be at most {TAG_MAX} characters")]
    TooLong,
    #[error("`{0}` can't be in a tag: use lowercase letters, digits, `-`, `_`, `/`, `:`")]
    BadCharacter(char),
}

impl Tag {
    pub fn new(raw: &str) -> Result<Self, TagError> {
        if raw.is_empty() {
            return Err(TagError::Empty);
        }
        if raw.len() > TAG_MAX {
            return Err(TagError::TooLong);
        }
        if let Some(bad) = raw.chars().find(|c| {
            !(c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '-' | '_' | '/' | ':'))
        }) {
            return Err(TagError::BadCharacter(bad));
        }
        Ok(Self(raw.to_string()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// A set of tags from raw names: each checked, then sorted and
    /// deduplicated.
    pub fn set(raw: &[String]) -> Result<Vec<Tag>, TagError> {
        let mut tags = raw
            .iter()
            .map(|r| Tag::new(r))
            .collect::<Result<Vec<_>, _>>()?;
        tags.sort();
        tags.dedup();
        Ok(tags)
    }
}

impl fmt::Display for Tag {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ordinary_paths_are_fine() {
        for ok in ["README.md", "skills/rust/errors.md", "a-b_c.d/e", "roadmap"] {
            assert_eq!(DocPath::new(ok).unwrap().as_str(), ok);
        }
    }

    #[test]
    fn a_path_cannot_climb_out_or_be_absolute() {
        assert_eq!(
            DocPath::new("../etc/passwd"),
            Err(PathError::DotSegment("..".into()))
        );
        assert_eq!(
            DocPath::new("a/./b"),
            Err(PathError::DotSegment(".".into()))
        );
        assert_eq!(DocPath::new("/abs"), Err(PathError::EmptySegment));
        assert_eq!(DocPath::new("trailing/"), Err(PathError::EmptySegment));
        assert_eq!(DocPath::new("a//b"), Err(PathError::EmptySegment));
        assert_eq!(DocPath::new(""), Err(PathError::Empty));
    }

    #[test]
    fn a_path_has_no_surprising_characters() {
        assert_eq!(DocPath::new("has space"), Err(PathError::BadCharacter(' ')));
        assert_eq!(DocPath::new("a\\b"), Err(PathError::BadCharacter('\\')));
        assert_eq!(DocPath::new("a\nb"), Err(PathError::BadCharacter('\n')));
        assert_eq!(DocPath::new(&"x".repeat(256)), Err(PathError::TooLong));
    }

    #[test]
    fn tags_are_lowercase_and_can_be_namespaced() {
        for ok in ["skill", "lang/rust", "repo:nit", "v2_draft"] {
            assert!(Tag::new(ok).is_ok(), "{ok}");
        }
        assert_eq!(Tag::new("Skill"), Err(TagError::BadCharacter('S')));
        assert_eq!(Tag::new("two words"), Err(TagError::BadCharacter(' ')));
        assert_eq!(Tag::new(""), Err(TagError::Empty));
    }

    #[test]
    fn a_tag_set_is_sorted_and_has_no_repeats() {
        let tags = Tag::set(&["skill".into(), "lang/rust".into(), "skill".into()]).unwrap();
        let names: Vec<&str> = tags.iter().map(Tag::as_str).collect();
        assert_eq!(names, ["lang/rust", "skill"]);
    }
}

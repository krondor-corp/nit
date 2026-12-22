//! [`Picker`] — choosing the repo the TUI is on: typed to narrow, moved
//! through with the arrows.

use nit_api::repos::RepoInfo;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Picker {
    /// What has been typed: a repo is shown if its name contains it.
    pub query: String,
    /// The cursor, into what matches.
    pub at: usize,
}

impl Picker {
    /// The repos whose names contain what was typed, in name order.
    pub fn matches<'a>(&self, repos: &'a [RepoInfo]) -> Vec<&'a RepoInfo> {
        let query = self.query.to_lowercase();
        repos
            .iter()
            .filter(|repo| repo.name.to_lowercase().contains(&query))
            .collect()
    }

    /// The repo under the cursor.
    pub fn chosen<'a>(&self, repos: &'a [RepoInfo]) -> Option<&'a RepoInfo> {
        let matches = self.matches(repos);
        matches
            .get(self.at.min(matches.len().saturating_sub(1)))
            .copied()
    }

    pub fn type_char(&mut self, c: char) {
        self.query.push(c);
        self.at = 0;
    }

    pub fn backspace(&mut self) {
        self.query.pop();
        self.at = 0;
    }

    pub fn move_by(&mut self, rows: isize, repos: &[RepoInfo]) {
        let last = self.matches(repos).len().saturating_sub(1);
        self.at = self.at.saturating_add_signed(rows).min(last);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn repos(names: &[&str]) -> Vec<RepoInfo> {
        names
            .iter()
            .map(|name| RepoInfo {
                name: name.to_string(),
                path: format!("/code/{name}"),
                created_at: String::new(),
                origin: None,
                trouble: None,
                home_of: None,
            })
            .collect()
    }

    #[test]
    fn typing_narrows_to_the_repos_whose_names_contain_it() {
        let repos = repos(&["nit", "nit-playground", "zim"]);
        let mut picker = Picker::default();
        picker.type_char('p');
        picker.type_char('L');
        let names: Vec<&str> = picker
            .matches(&repos)
            .iter()
            .map(|r| r.name.as_str())
            .collect();
        assert_eq!(names, ["nit-playground"]);
        picker.backspace();
        picker.backspace();
        picker.move_by(5, &repos);
        assert_eq!(picker.chosen(&repos).unwrap().name, "zim");
    }
}

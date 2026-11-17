//! Which login provider an account belongs to.

use std::fmt;
use std::str::FromStr;

/// A login provider's name: its `NIT_AUTH` token and the
/// `users.auth_provider` value for accounts it creates. `DevTrust` is
/// always nameable (rows may carry it); whether it can be *used* is the
/// `dev-login` feature's business.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProviderKind {
    Google,
    DevTrust,
}

impl ProviderKind {
    pub fn as_str(self) -> &'static str {
        match self {
            ProviderKind::Google => "google",
            ProviderKind::DevTrust => "dev-trust",
        }
    }

    /// What a person calls it.
    pub fn label(self) -> &'static str {
        match self {
            ProviderKind::Google => "Google",
            ProviderKind::DevTrust => "Dev login",
        }
    }
}

impl fmt::Display for ProviderKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for ProviderKind {
    type Err = ();

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "google" => Ok(ProviderKind::Google),
            "dev-trust" => Ok(ProviderKind::DevTrust),
            _ => Err(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_provider_round_trips_through_its_name() {
        for kind in [ProviderKind::Google, ProviderKind::DevTrust] {
            assert_eq!(kind.as_str().parse(), Ok(kind));
        }
        assert!("github".parse::<ProviderKind>().is_err());
    }
}

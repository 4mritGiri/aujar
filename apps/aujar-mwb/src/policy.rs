//! The machine-wide policy file, where an administrator can forbid capabilities.

use anyhow::{Context, Result};
use aujar_core::Capability;
use std::{collections::HashSet, path::PathBuf};

/// The machine-wide policy file an administrator can use to forbid capabilities.
fn policy_path() -> PathBuf {
    #[cfg(windows)]
    {
        let base = std::env::var_os("ProgramData")
            .map_or_else(|| PathBuf::from(r"C:\ProgramData"), PathBuf::from);

        base.join("Aujar").join("policy.toml")
    }

    #[cfg(target_os = "macos")]
    {
        PathBuf::from("/Library/Application Support/Aujar/policy.toml")
    }

    #[cfg(not(any(windows, target_os = "macos")))]
    {
        PathBuf::from("/etc/aujar/policy.toml")
    }
}

pub fn denied_capabilities() -> Result<HashSet<Capability>> {
    let path = policy_path();

    Ok(aujar_config::Policy::load_optional(&path)
        .with_context(|| format!("cannot load {}", path.display()))?
        .denied_capabilities
        .iter()
        .filter_map(|name| Capability::parse(name))
        .collect())
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_policy_file_lives_in_a_machine_wide_place() {
        let path = policy_path();

        assert!(path.ends_with("policy.toml"));
        assert!(path.is_absolute());
    }

    #[test]
    fn a_missing_policy_file_denies_nothing() {
        // Nothing is installed at the machine-wide path on a developer machine.
        if !policy_path().exists() {
            assert!(denied_capabilities().unwrap().is_empty());
        }
    }
}

// endregion: --- Tests

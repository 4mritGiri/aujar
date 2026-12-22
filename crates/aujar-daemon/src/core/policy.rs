//! The system policy that can deny capabilities.

use anyhow::{Context, Result};
use aujar_core::Capability;
use std::collections::HashSet;

/// System policy file; a missing file means no restrictions.
const POLICY_PATH: &str = "/etc/aujar/policy.toml";

pub(crate) fn load_denied_capabilities() -> Result<HashSet<Capability>> {
    let policy = aujar_config::Policy::load_optional(POLICY_PATH)
        .with_context(|| format!("failed to load policy {POLICY_PATH}"))?;

    policy
        .denied_capabilities
        .iter()
        .map(|name| {
            Capability::parse(name)
                .ok_or_else(|| anyhow::anyhow!("unknown capability `{name}` in {POLICY_PATH}"))
        })
        .collect()
}

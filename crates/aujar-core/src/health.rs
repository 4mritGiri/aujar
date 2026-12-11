//! What the daemon reports about itself.

use crate::platform::{Platform, Session};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Health {
    pub name: String,
    pub version: String,
    pub session: Session,
    #[serde(default)]
    pub platform: Platform,
}

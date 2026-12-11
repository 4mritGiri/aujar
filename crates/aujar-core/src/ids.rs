//! Identifiers for windows and modules.

use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub type WindowId = u64;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModuleId(pub Uuid);

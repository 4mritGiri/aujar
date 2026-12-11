//! How a command reaches the engine: the [`Transport`] trait, and
//! [`ControlTransport`] for the standalone agent's control channel.

use anyhow::Result;
use async_trait::async_trait;
use aujar_mouse_borders::{
    api::{MouseBordersRequest, MouseBordersResponse},
    control::{self, Endpoint},
};

/// How a request reaches the running service.
#[async_trait]
pub trait Transport: Send + Sync {
    async fn call(&self, request: MouseBordersRequest) -> Result<MouseBordersResponse>;
}

/// Talks to a standalone agent over its control channel (Unix socket or Windows named pipe).
pub struct ControlTransport(pub Endpoint);

impl ControlTransport {
    pub fn user_default() -> Self {
        Self(Endpoint::user_default())
    }
}

#[async_trait]
impl Transport for ControlTransport {
    async fn call(&self, request: MouseBordersRequest) -> Result<MouseBordersResponse> {
        control::request(&self.0, &request)
            .await
            .map_err(anyhow::Error::from)
    }
}

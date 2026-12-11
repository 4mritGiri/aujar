//! Text Extractor as a runtime module: its metadata and the capabilities it needs.

use crate::ocr;
use anyhow::Result;
use async_trait::async_trait;
use aujar_runtime::{Capability, Module, ModuleContext, ModuleMetadata, RuntimeError};

const CAPABILITIES: &[Capability] = &[Capability::ScreenCapture, Capability::ExecuteCommand];

static METADATA: ModuleMetadata = ModuleMetadata::new(
    "text_extractor",
    "Text Extractor",
    env!("CARGO_PKG_VERSION"),
    "Select part of the screen and copy the text in it (OCR with Tesseract).",
    CAPABILITIES,
);

/// Registers Text Extractor with the daemon's runtime (`aujar modules`).
#[derive(Debug, Clone, Default)]
pub struct TextExtractorModule;

#[async_trait]
impl Module for TextExtractorModule {
    fn metadata(&self) -> &'static ModuleMetadata {
        &METADATA
    }

    async fn start(&self, _context: ModuleContext) -> Result<(), RuntimeError> {
        // Tesseract is optional: without it the module stays idle and requests explain why.
        match tokio::task::spawn_blocking(ocr::status).await {
            Ok(Ok(status)) => tracing::info!(
                version = %status.version,
                languages = %status.languages.join("+"),
                "Text Extractor ready"
            ),
            _ => tracing::info!("Tesseract is not installed; Text Extractor stays idle"),
        }

        Ok(())
    }

    async fn stop(&self) -> Result<(), RuntimeError> {
        Ok(())
    }
}

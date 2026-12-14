//! Serves `Request::Adb` by asking the Android (adb) module.

use aujar_adb::{AdbModule, api};
use aujar_ipc::{AdbRequest, Response};

pub async fn handle(request: AdbRequest, module: &AdbModule) -> Response {
    match api::handle(request, module).await {
        Ok(response) => Response::Adb(response),
        Err(message) => Response::Error(message),
    }
}

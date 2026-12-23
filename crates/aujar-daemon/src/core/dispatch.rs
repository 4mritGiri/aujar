//! Answering one IPC request.

use anyhow::Result;
use aujar_core::WindowId;
use aujar_ipc::{
    ColorResponse, Event, ExecuteResponse, ModuleInfo, ModulesResponse, RenameResponse, Request,
    Response, SearchHit, SearchResponse, StatusResponse, VersionResponse,
};
use aujar_launcher::LaunchSpec;
use aujar_rename::{RenameOptions, RenamePlanner};
use std::sync::atomic::Ordering;

use super::{
    adb, awake, launcher_state::current_launcher, mouse_borders, nexdesk, shared::Shared,
    spawn::spawn_detached,
};

/// Text Extractor: the request's options over the saved settings.
async fn extract_text(request: aujar_ipc::ExtractTextRequest) -> Response {
    let settings = aujar_config::Settings::load_or_default().text_extractor;

    let backend = match settings.backend.parse::<aujar_text_extractor::Backend>() {
        Ok(backend) => backend,
        Err(error) => return Response::Error(format!("text_extractor.backend: {error}")),
    };
    let options = aujar_text_extractor::Options {
        languages: if request.languages.is_empty() {
            settings.languages
        } else {
            request.languages
        },
        single_line: request.single_line || settings.single_line,
        backend,
        engine: settings.engine.parse().unwrap_or_default(),
    };

    match aujar_text_extractor::extract_from_screen(options).await {
        Ok(extracted) => Response::Text(aujar_ipc::ExtractTextResponse {
            text: extracted.text,
            languages: extracted.languages,
            cancelled: false,
        }),
        Err(error)
            if error
                .downcast_ref::<aujar_text_extractor::Cancelled>()
                .is_some() =>
        {
            Response::Text(aujar_ipc::ExtractTextResponse {
                text: String::new(),
                languages: Vec::new(),
                cancelled: true,
            })
        }
        Err(error) => Response::Error(format!("{error:#}")),
    }
}

async fn resolve_off_thread(shared: &Shared, id: String) -> Result<LaunchSpec, String> {
    let launcher = current_launcher(shared);

    tokio::task::spawn_blocking(move || launcher.resolve(&id))
        .await
        .unwrap_or_else(|_| Err("the launcher stopped while resolving the result".to_owned()))
}

pub(crate) async fn dispatch(request: Request, shared: &Shared) -> Response {
    if let Some(capability) = request
        .required_capability()
        .filter(|capability| shared.denied.contains(capability))
    {
        return Response::Error(format!("capability `{capability}` is denied by policy"));
    }

    match request {
        Request::Ping => Response::Pong,

        Request::Health => Response::Health(shared.health.clone()),

        Request::Version => Response::Version(VersionResponse::current()),

        Request::Windows => Response::Windows(Vec::<WindowId>::new()),

        Request::Modules => Response::Modules(ModulesResponse {
            modules: shared
                .registry
                .metadata()
                .into_iter()
                .map(|module| ModuleInfo {
                    id: module.id.to_owned(),
                    name: module.name.to_owned(),
                    version: module.version.to_owned(),
                    api_version: module.api_version,
                    description: module.description.to_owned(),
                    capabilities: module
                        .capabilities
                        .iter()
                        .map(|capability| capability.as_str().to_owned())
                        .collect(),
                })
                .collect(),
        }),

        Request::Status => Response::Status(StatusResponse {
            subscribers: shared.subscribers.load(Ordering::SeqCst),
            hotkeys: shared
                .hotkey_status
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .clone(),
        }),

        Request::PickColor => match aujar_color::pick().await {
            Ok(color) => Response::Color(ColorResponse {
                hex: color.to_hex(),
                rgb: color.to_rgb_string(),
                hsl: color.to_hsl_string(),
            }),
            Err(error) => Response::Error(format!("{error:#}")),
        },

        Request::ExtractText(request) => extract_text(request).await,

        Request::CaptureScreen => crate::screen::capture().await,

        Request::Subscribe => {
            Response::Error("Subscribe is handled by the connection layer".into())
        }

        Request::MouseBorders(request) => {
            mouse_borders::handle(request, &shared.mouse_borders).await
        }

        Request::NexDesk(request) => nexdesk::handle(request, &shared.nexdesk),

        Request::Adb(request) => adb::handle(request, &shared.adb).await,

        Request::Awake(request) => awake::handle(request, &shared.awake).await,

        Request::Launcher(command) => {
            let subscribers = shared.events.send(Event::Launcher(command)).unwrap_or(0);

            Response::Delivered { subscribers }
        }

        Request::Execute(request) => match resolve_off_thread(shared, request.id.clone()).await {
            Ok(spec) => match spawn_detached(&spec) {
                Ok(pid) => {
                    tracing::info!(id = %request.id, program = %spec.program, ?pid, "launched application");

                    Response::Executed(ExecuteResponse {
                        title: spec.title,
                        pid,
                    })
                }
                Err(error) => {
                    Response::Error(format!("failed to launch `{}`: {error}", spec.title))
                }
            },
            Err(message) => Response::Error(message),
        },

        Request::Search(request) => {
            let limit = request
                .limit
                .unwrap_or(10)
                .clamp(1, aujar_ipc::MAX_SEARCH_LIMIT);

            // Providers read the disk and spawn helpers: keep that off the async workers.
            let launcher = current_launcher(shared);
            let query = request.query;

            let results = tokio::task::spawn_blocking(move || launcher.search(&query, limit))
                .await
                .unwrap_or_default()
                .into_iter()
                .map(|result| SearchHit {
                    id: result.id,
                    title: result.title,
                    subtitle: result.subtitle,
                    kind: result.kind.as_str().to_owned(),
                    score: result.score,
                    icon: result.icon,
                    detail: result.detail,
                    weather: result.weather,
                    quote: result.quote,
                })
                .collect();

            Response::Search(SearchResponse { results })
        }

        Request::Rename(request) => {
            let options = RenameOptions {
                pattern: request.pattern,
                replacement: request.replacement,
                regex: request.regex,
                apply: request.apply,
            };

            match RenamePlanner::new(options).plan(&request.paths) {
                Ok(plan) => {
                    let applied = if request.apply {
                        match plan.execute() {
                            Ok(()) => true,
                            Err(error) => {
                                return Response::Error(error.to_string());
                            }
                        }
                    } else {
                        false
                    };

                    Response::Rename(RenameResponse { plan, applied })
                }

                Err(error) => Response::Error(error.to_string()),
            }
        }
    }
}

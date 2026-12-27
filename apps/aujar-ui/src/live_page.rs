//! Real web pages inside of Aujar's own window. GPUI has no web view, and on Wayland no window can lie in another, so
//! a browser that is installed (Chrome, Chromium, Brave, Edge or Vivaldi) runs without a window, sends what a page
//! looks like as pictures, and is told what the mouse and the keyboard do. It is spoken to over a pipe only its own
//! process has: no port is opened. It has a profile of its own, apart from the one of the person.

use crate::support::files::{cache_dir, on_path};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    io::{BufRead, BufReader, Write},
    path::PathBuf,
    process::{Child, ChildStdin, Command, Stdio},
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicU64, Ordering},
        mpsc,
    },
    time::Duration,
};

const NAMES: [&str; 10] = [
    "google-chrome-stable",
    "google-chrome",
    "chromium",
    "chromium-browser",
    "brave-browser",
    "brave",
    "microsoft-edge-stable",
    "microsoft-edge",
    "vivaldi-stable",
    "vivaldi",
];
const MAC: [&str; 4] = [
    "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
    "/Applications/Chromium.app/Contents/MacOS/Chromium",
    "/Applications/Brave Browser.app/Contents/MacOS/Brave Browser",
    "/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge",
];
/// How long the browser may take to answer.
const PATIENCE: Duration = Duration::from_secs(20);
/// And to end by itself.
const END: Duration = Duration::from_secs(3);
/// Links that would open a new window, which there is none of, open here.
const STAY: &str = "window.open = address => { if (address) location.href = address; return null; };\
    addEventListener('click', event => { const link = event.target.closest?.('a[target]'); \
    if (link) link.target = '_self'; }, true);";

/// The browser that shows pages, when one is installed.
pub fn found() -> Option<PathBuf> {
    // The pipe needs a shell to be laid.
    if !cfg!(unix) {
        return None;
    }

    NAMES
        .into_iter()
        .find(|name| on_path(name))
        .map(PathBuf::from)
        .or_else(|| {
            MAC.into_iter()
                .map(PathBuf::from)
                .find(|path| cfg!(target_os = "macos") && path.is_file())
        })
}

/// What happens to a page. `page` is the name it was opened with.
#[derive(Debug)]
pub enum News {
    /// What it looks like now: a JPEG in base64, and ready to be drawn. `frame` is to be given to [`Browser::seen`].
    Shown {
        page: String,
        data: String,
        picture: Arc<gpui::RenderImage>,
        frame: i64,
    },
    Moved {
        page: String,
        address: String,
    },
    Copied(String),
    Failed {
        page: String,
        why: String,
    },
}

/// What the mouse does on a page.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Mouse {
    Move { held: bool },
    Down { clicks: usize },
    Up,
    Wheel { x: f64, y: f64 },
}

/// The keys held down, as the browser counts them.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Held {
    pub alt: bool,
    pub control: bool,
    pub shift: bool,
}

impl Held {
    fn number(self) -> u8 {
        u8::from(self.alt) | u8::from(self.control) << 1 | u8::from(self.shift) << 3
    }
}

struct Pipe {
    to: Mutex<Option<ChildStdin>>,
    next: AtomicU64,
    waiting: Mutex<HashMap<u64, mpsc::Sender<Value>>>,
    /// The browser's own names of the pages: a session, and the target it belongs to.
    pages: Mutex<HashMap<String, (String, String)>>,
    news: async_channel::Sender<News>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Pipe {
    fn write(&self, method: &str, what: &Value, session: Option<&str>) -> Option<u64> {
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        let mut message = json!({ "id": id, "method": method, "params": what });

        if let Some(session) = session {
            message["sessionId"] = session.into();
        }

        let mut bytes = message.to_string().into_bytes();

        bytes.push(0);
        lock(&self.to).as_mut()?.write_all(&bytes).ok()?;
        Some(id)
    }

    /// Say something and wait for the answer. Not on the thread that reads, nor on the one that draws.
    fn ask(&self, method: &str, what: &Value, session: Option<&str>) -> Result<Value, String> {
        let gone = || "The browser is not running".to_owned();
        let (sender, answer) = mpsc::channel();
        let id = {
            // Held until the question is known: the answer may be quick.
            let mut waiting = lock(&self.waiting);
            let id = self.write(method, what, session).ok_or_else(gone)?;

            waiting.insert(id, sender);
            id
        };
        let answer = answer.recv_timeout(PATIENCE);

        lock(&self.waiting).remove(&id);

        let mut answer = answer.map_err(|_| "The browser did not answer".to_owned())?;

        match answer
            .get("error")
            .and_then(|error| error.get("message"))
            .and_then(Value::as_str)
        {
            Some(error) => Err(error.to_owned()),
            None => Ok(answer["result"].take()),
        }
    }

    /// Say something to a page, if it is open.
    fn tell(&self, page: &str, method: &str, what: &Value) {
        let session = lock(&self.pages)
            .get(page)
            .map(|(session, _)| session.clone());

        if let Some(session) = session {
            self.write(method, what, Some(&session));
        }
    }

    fn page_of(&self, session: &str) -> Option<String> {
        lock(&self.pages)
            .iter()
            .find(|(_, (own, _))| own == session)
            .map(|(page, _)| page.clone())
    }

    fn heard(&self, mut message: Value) {
        if let Some(id) = message.get("id").and_then(Value::as_u64) {
            if let Some(waiting) = lock(&self.waiting).remove(&id) {
                let _ = waiting.send(message);
            }

            return;
        }

        let Some(session) = message
            .get("sessionId")
            .and_then(Value::as_str)
            .map(str::to_owned)
        else {
            return;
        };
        let Some(page) = self.page_of(&session) else {
            return;
        };
        let method = message["method"].as_str().unwrap_or_default().to_owned();
        let what = message["params"].take();
        let news = match method.as_str() {
            "Page.screencastFrame" => shown(page, what),
            "Page.frameNavigated" if what["frame"].get("parentId").is_none() => {
                what["frame"]["url"].as_str().map(|address| News::Moved {
                    page,
                    address: address.to_owned(),
                })
            }
            // Nobody sees the question: without an answer the page would stand still.
            "Page.javascriptDialogOpening" => {
                self.write(
                    "Page.handleJavaScriptDialog",
                    &json!({ "accept": false }),
                    Some(&session),
                );
                None
            }
            "Inspector.targetCrashed" => Some(News::Failed {
                page,
                why: "The page crashed".to_owned(),
            }),
            _ => None,
        };

        if let Some(news) = news {
            let _ = self.news.send_blocking(news);
        }
    }

    /// The browser ended: whoever waits is told.
    fn ended(&self) {
        lock(&self.waiting).clear();

        let pages: Vec<String> = lock(&self.pages).drain().map(|(page, _)| page).collect();

        for page in pages {
            let _ = self.news.send_blocking(News::Failed {
                page,
                why: "The browser ended".to_owned(),
            });
        }
    }

    fn open(&self, page: &str, address: &str, size: (u32, u32), scale: f32) -> Result<(), String> {
        let version = self.ask("Browser.getVersion", &json!({}), None)?;
        let target = self.ask(
            "Target.createTarget",
            &json!({ "url": "about:blank", "newWindow": true, "width": size.0, "height": size.1 }),
            None,
        )?;
        let target = target["targetId"]
            .as_str()
            .ok_or("The browser made no page")?;
        let attached = self.ask(
            "Target.attachToTarget",
            &json!({ "targetId": target, "flatten": true }),
            None,
        )?;
        let session = attached["sessionId"]
            .as_str()
            .ok_or("The browser made no page")?;

        lock(&self.pages).insert(page.to_owned(), (session.to_owned(), target.to_owned()));

        let ask = |method: &str, what: Value| self.ask(method, &what, Some(session));

        // Many sites have no page for a browser that says it has no window.
        if let Some(agent) = version["userAgent"].as_str() {
            ask(
                "Emulation.setUserAgentOverride",
                json!({ "userAgent": agent.replace("HeadlessChrome", "Chrome") }),
            )?;
        }

        ask("Page.enable", json!({}))?;
        ask(
            "Page.addScriptToEvaluateOnNewDocument",
            json!({ "source": STAY }),
        )?;
        ask(
            "Emulation.setFocusEmulationEnabled",
            json!({ "enabled": true }),
        )?;
        ask("Emulation.setDeviceMetricsOverride", metrics(size, scale))?;
        ask(
            "Page.startScreencast",
            json!({ "format": "jpeg", "quality": 85 }),
        )?;

        let gone = ask("Page.navigate", json!({ "url": address }))?;

        match gone["errorText"].as_str() {
            Some(why) => Err(reason(why)),
            None => Ok(()),
        }
    }
}

/// Why a page did not open, for people.
fn reason(why: &str) -> String {
    match why {
        "net::ERR_NAME_NOT_RESOLVED" => "There is no such site",
        "net::ERR_INTERNET_DISCONNECTED" => "No internet connection",
        "net::ERR_CONNECTION_REFUSED" => "The site does not answer",
        "net::ERR_CONNECTION_TIMED_OUT" | "net::ERR_TIMED_OUT" => "The site did not answer in time",
        _ => "The page could not be opened",
    }
    .to_owned()
}

fn metrics((wide, high): (u32, u32), scale: f32) -> Value {
    json!({ "width": wide, "height": high, "deviceScaleFactor": scale, "mobile": false })
}

fn shown(page: String, mut what: Value) -> Option<News> {
    let frame = what["sessionId"].as_i64()?;
    let Value::String(data) = what["data"].take() else {
        return None;
    };
    let bytes = STANDARD.decode(&data).ok()?;
    let picture = image::load_from_memory_with_format(&bytes, image::ImageFormat::Jpeg).ok()?;

    Some(News::Shown {
        page,
        data,
        picture: crate::snip::render_image(&picture.to_rgba8()),
        frame,
    })
}

/// A key that writes nothing, as browsers call it, with its old number.
fn named(key: &str) -> Option<(&'static str, u32)> {
    Some(match key {
        "enter" => ("Enter", 13),
        "backspace" => ("Backspace", 8),
        "tab" => ("Tab", 9),
        "delete" => ("Delete", 46),
        "left" => ("ArrowLeft", 37),
        "up" => ("ArrowUp", 38),
        "right" => ("ArrowRight", 39),
        "down" => ("ArrowDown", 40),
        "home" => ("Home", 36),
        "end" => ("End", 35),
        "pageup" => ("PageUp", 33),
        "pagedown" => ("PageDown", 34),
        _ => return None,
    })
}

/// How a key press is told: going down and coming up. `None` when it is only text to write.
fn key_events(key: &str, text: Option<&str>, held: Held) -> Option<[Value; 2]> {
    let mut down = if let Some((name, number)) = named(key) {
        json!({ "key": name, "code": name, "windowsVirtualKeyCode": number })
    } else {
        let mut letters = key.chars();
        let letter = letters
            .next()
            .filter(|c| c.is_ascii() && letters.next().is_none());
        let letter = letter.or_else(|| (key == "space").then_some(' '))?;

        // A letter of another keyboard than the page would guess.
        if !held.control && text.is_none_or(|text| !text.is_ascii()) {
            return None;
        }

        json!({
            "key": text.unwrap_or(key),
            "windowsVirtualKeyCode": u32::from(letter.to_ascii_uppercase()),
        })
    };

    down["modifiers"] = held.number().into();

    let mut up = down.clone();

    down["type"] = "keyDown".into();
    up["type"] = "keyUp".into();

    if key == "enter" {
        down["text"] = "\r".into();
    } else if named(key).is_none() && !held.control && !held.alt {
        down["text"] = text.unwrap_or_default().into();
    }

    Some([down, up])
}

pub struct Browser {
    pipe: Arc<Pipe>,
    child: Option<Child>,
}

impl Browser {
    /// Start one. What its pages do comes over `news`.
    pub fn start(news: async_channel::Sender<News>) -> Result<Self, String> {
        let program = found().ok_or("No browser was found that can show pages here")?;
        let profile = cache_dir().join("web-pages");

        std::fs::create_dir_all(&profile)
            .map_err(|error| format!("No room for the browser: {error}"))?;

        // It reads from 3 and writes to 4; the shell lays them there, and is then the browser itself.
        let mut child = Command::new("sh")
            .args(["-c", "exec \"$0\" \"$@\" 3<&0 4>&1 </dev/null >/dev/null"])
            .arg(program)
            .args([
                "--headless=new",
                "--remote-debugging-pipe",
                "--no-first-run",
                "--no-default-browser-check",
                "--disable-sync",
                "--disable-extensions",
                "--disable-features=Translate",
                "--password-store=basic",
                "--autoplay-policy=document-user-activation-required",
            ])
            .arg(format!("--user-data-dir={}", profile.display()))
            .arg("about:blank")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|error| format!("The browser did not start: {error}"))?;
        let from = child.stdout.take().ok_or("The browser cannot be heard")?;
        let pipe = Arc::new(Pipe {
            to: Mutex::new(child.stdin.take()),
            next: AtomicU64::new(1),
            waiting: Mutex::default(),
            pages: Mutex::default(),
            news,
        });
        let own = Arc::clone(&pipe);

        std::thread::spawn(move || {
            let mut from = BufReader::with_capacity(1 << 20, from);
            let mut bytes = Vec::new();

            while matches!(from.read_until(0, &mut bytes), Ok(count) if count > 0) {
                bytes.pop();

                if let Ok(message) = serde_json::from_slice(&bytes) {
                    own.heard(message);
                }

                bytes.clear();
            }

            own.ended();
        });
        // Nothing a page offers is put on the disk.
        pipe.write(
            "Browser.setDownloadBehavior",
            &json!({ "behavior": "deny" }),
            None,
        );

        Ok(Self {
            pipe,
            child: Some(child),
        })
    }

    /// Open `address` as `page`, so many dots wide and high.
    pub fn open(&self, page: String, address: String, size: (u32, u32), scale: f32) {
        let pipe = Arc::clone(&self.pipe);

        std::thread::spawn(move || {
            if let Err(why) = pipe.open(&page, &address, size, scale) {
                let _ = pipe.news.send_blocking(News::Failed { page, why });
            }
        });
    }

    /// The picture was shown: the next one may come.
    pub fn seen(&self, page: &str, frame: i64) {
        self.pipe.tell(
            page,
            "Page.screencastFrameAck",
            &json!({ "sessionId": frame }),
        );
    }

    pub fn resize(&self, page: &str, size: (u32, u32), scale: f32) {
        self.pipe.tell(
            page,
            "Emulation.setDeviceMetricsOverride",
            &metrics(size, scale),
        );
    }

    pub fn close(&self, page: &str) {
        let target = lock(&self.pipe.pages)
            .remove(page)
            .map(|(_, target)| target);

        if let Some(target) = target {
            self.pipe
                .write("Target.closeTarget", &json!({ "targetId": target }), None);
        }
    }

    pub fn mouse(&self, page: &str, (x, y): (f64, f64), mouse: Mouse, held: Held) {
        let mut what = json!({ "x": x, "y": y, "modifiers": held.number() });
        let (kind, more) = match mouse {
            Mouse::Move { held } => (
                "mouseMoved",
                json!({ "button": if held { "left" } else { "none" }, "buttons": u8::from(held) }),
            ),
            Mouse::Down { clicks } => (
                "mousePressed",
                json!({ "button": "left", "buttons": 1, "clickCount": clicks }),
            ),
            Mouse::Up => (
                "mouseReleased",
                json!({ "button": "left", "clickCount": 1 }),
            ),
            Mouse::Wheel { x, y } => ("mouseWheel", json!({ "deltaX": x, "deltaY": y })),
        };

        what["type"] = kind.into();

        if let (Some(what), Value::Object(more)) = (what.as_object_mut(), more) {
            what.extend(more);
        }

        self.pipe.tell(page, "Input.dispatchMouseEvent", &what);
    }

    pub fn key(&self, page: &str, key: &str, text: Option<&str>, held: Held) {
        match key_events(key, text, held) {
            Some(events) => {
                for event in events {
                    self.pipe.tell(page, "Input.dispatchKeyEvent", &event);
                }
            }
            None => self.write(page, text.unwrap_or_default()),
        }
    }

    /// Write `text` where the caret is.
    pub fn write(&self, page: &str, text: &str) {
        if !text.is_empty() {
            self.pipe
                .tell(page, "Input.insertText", &json!({ "text": text }));
        }
    }

    /// Ask for the words that are marked; they come as [`News::Copied`].
    pub fn copy(&self, page: &str) {
        let pipe = Arc::clone(&self.pipe);
        let session = lock(&pipe.pages)
            .get(page)
            .map(|(session, _)| session.clone());

        std::thread::spawn(move || {
            let marked = pipe.ask(
                "Runtime.evaluate",
                &json!({ "expression": "getSelection().toString()", "returnByValue": true }),
                Some(session.as_deref()?),
            );
            let text = marked.ok()?["result"]["value"].as_str()?.to_owned();

            if !text.is_empty() {
                let _ = pipe.news.send_blocking(News::Copied(text));
            }

            Some(())
        });
    }

    pub fn back(&self, page: &str) {
        self.pipe.tell(
            page,
            "Runtime.evaluate",
            &json!({ "expression": "history.back()" }),
        );
    }

    pub fn reload(&self, page: &str) {
        self.pipe.tell(page, "Page.reload", &json!({}));
    }
}

impl Drop for Browser {
    fn drop(&mut self) {
        // It ends when nobody speaks to it any more.
        self.pipe.write("Browser.close", &json!({}), None);
        lock(&self.pipe.to).take();
        lock(&self.pipe.pages).clear();

        let Some(mut child) = self.child.take() else {
            return;
        };

        std::thread::spawn(move || {
            let step = Duration::from_millis(100);
            let mut waited = Duration::ZERO;

            while waited < END {
                if !matches!(child.try_wait(), Ok(None)) {
                    return;
                }

                std::thread::sleep(step);
                waited += step;
            }

            let _ = child.kill();
            let _ = child.wait();
        });
    }
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_are_told_as_the_browser_knows_them() {
        let none = Held::default();
        let [down, up] = key_events(
            "a",
            Some("A"),
            Held {
                shift: true,
                ..none
            },
        )
        .unwrap();

        assert_eq!(
            (&down["type"], &down["text"], &down["windowsVirtualKeyCode"]),
            (&json!("keyDown"), &json!("A"), &json!(65))
        );
        assert_eq!((&up["type"], up.get("text")), (&json!("keyUp"), None));

        let [down, _] = key_events(
            "a",
            None,
            Held {
                control: true,
                ..none
            },
        )
        .unwrap();

        assert_eq!((down.get("text"), &down["modifiers"]), (None, &json!(2)));
        assert_eq!(key_events("enter", None, none).unwrap()[0]["text"], "\r");
        // Another writing is text, not keys.
        assert!(key_events("k", Some("क"), none).is_none());
        assert!(key_events("f5", None, none).is_none());
    }

    /// Needs a browser: `cargo test -p aujar-ui live_page -- --ignored`.
    #[test]
    #[ignore = "starts a browser"]
    fn a_page_is_shown_and_can_be_used() {
        let (sender, news) = async_channel::unbounded();
        let browser = Browser::start(sender).unwrap();
        let page = "data:text/html,<body style='margin:0;background:rgb(200,0,0)' \
            onclick=\"document.body.style.background='rgb(0,0,200)'\">";
        let until = std::time::Instant::now() + Duration::from_secs(20);
        let mut clicked = false;

        browser.open("one".to_owned(), page.to_owned(), (400, 300), 1.);

        while std::time::Instant::now() < until {
            match news.try_recv() {
                Ok(News::Shown {
                    page,
                    picture,
                    frame,
                    ..
                }) => {
                    let dots = picture.as_bytes(0).unwrap();
                    // Blue, green, red.
                    let dot = &dots[(150 * 400 + 200) * 4..][..3];

                    assert_eq!(dots.len(), 400 * 300 * 4);
                    browser.seen(&page, frame);

                    if dot[2] > 150 && dot[0] < 50 && !clicked {
                        clicked = true;
                        browser.mouse(
                            &page,
                            (200., 150.),
                            Mouse::Down { clicks: 1 },
                            Held::default(),
                        );
                        browser.mouse(&page, (200., 150.), Mouse::Up, Held::default());
                    } else if clicked && dot[0] > 150 {
                        return;
                    }
                }
                Ok(News::Failed { why, .. }) => panic!("{why}"),
                _ => std::thread::sleep(Duration::from_millis(20)),
            }
        }

        panic!("the page did not change; clicked: {clicked}");
    }
}

// endregion: --- Tests

//! Aujar's own utilities from the launcher: `snip`, `ocr`, `pick`, `awake`, `timer`, `backup`,
//! `mwb`.
//!
//! Each word lists what the utility can do; Enter runs the `aujar` command for it (the daemon
//! passes in the path of its own executable). Settings pages (`tool:settings:<page>`) are
//! opened by the launcher itself and never run here.
//!
//! Result ids carry the action (`tool:awake:for:2h`) and are checked again when run, so an
//! id from anywhere can only ever become one of these fixed command lines.

use crate::model::{LaunchSpec, Provider, ResultKind, SearchResult};
use crate::timers;

/// Seconds a snip waits by default, so the launcher has gone before the screen is taken.
const SNIP_DELAY: u64 = 1;
/// Most seconds a snip may wait (the CLI's own limit).
const MAX_SNIP_DELAY: u64 = 60;
/// Awake durations offered when nothing is typed.
const AWAKE_PRESETS: [(&str, &str); 3] =
    [("30m", "30 minutes"), ("1h", "1 hour"), ("2h", "2 hours")];
/// Results rank above apps and files: the word was typed on purpose.
const SCORE: u32 = 1900;

/// A utility the launcher knows by a word.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tool {
    Snip,
    Ocr,
    Pick,
    Awake,
    Timer,
    Ruler,
    Backup,
    MouseBorders,
}

impl Tool {
    /// The words that bring the tool up, first word of the query.
    fn from_word(word: &str) -> Option<Self> {
        match word {
            "snip" | "screenshot" => Some(Self::Snip),
            "ocr" => Some(Self::Ocr),
            "pick" | "color" | "colour" => Some(Self::Pick),
            "awake" | "caffeine" => Some(Self::Awake),
            "timer" | "timers" | "countdown" | "remind" | "reminder" | "pomodoro" => {
                Some(Self::Timer)
            }
            "ruler" | "measure" => Some(Self::Ruler),
            "backup" | "backups" => Some(Self::Backup),
            "mwb" | "borders" => Some(Self::MouseBorders),
            _ => None,
        }
    }
}

/// One thing a tool result does.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Action {
    Snip {
        delay: u64,
    },
    Ocr {
        single_line: bool,
    },
    PickColor,
    ColorEditor,
    AwakeOn,
    AwakeOff,
    AwakeFor(String),
    /// `aujar timer start <time> [label]`.
    TimerStart {
        time: String,
        label: String,
    },
    /// `aujar timer cancel <id|all>`.
    TimerCancel(String),
    /// `aujar ruler`.
    Ruler,
    BackupAll,
    BackupJob(String),
    /// Opened by the launcher (`tool:settings:<page>`), not run.
    Settings(&'static str),
}

/// `30`, `45m`, `2h`, `1h30m`, `1d`: digits with optional d/h/m units.
fn valid_duration(text: &str) -> bool {
    (1..=12).contains(&text.len())
        && text.starts_with(|c: char| c.is_ascii_digit())
        && text
            .chars()
            .all(|c| c.is_ascii_digit() || matches!(c, 'd' | 'h' | 'm'))
}

/// Backup job names: letters, digits, `-`, `_`, `.`.
fn valid_job(name: &str) -> bool {
    (1..=64).contains(&name.len())
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

/// The settings pages tool results may open.
const SETTINGS_PAGES: [&str; 5] = [
    "text-extractor",
    "color-picker",
    "awake",
    "backup",
    "mouse-borders",
];

impl Action {
    /// The id the result carries.
    fn id(&self) -> String {
        match self {
            Self::Snip { delay } => format!("tool:snip:{delay}"),
            Self::Ocr { single_line } => {
                format!("tool:ocr:{}", if *single_line { "line" } else { "area" })
            }
            Self::PickColor => "tool:pick:screen".to_owned(),
            Self::ColorEditor => "tool:pick:editor".to_owned(),
            Self::AwakeOn => "tool:awake:on".to_owned(),
            Self::AwakeOff => "tool:awake:off".to_owned(),
            Self::AwakeFor(time) => format!("tool:awake:for:{time}"),
            Self::TimerStart { time, label } => format!("tool:timer:start:{time}:{label}"),
            Self::TimerCancel(id) => format!("tool:timer:cancel:{id}"),
            Self::Ruler => "tool:ruler:screen".to_owned(),
            Self::BackupAll => "tool:backup:all".to_owned(),
            Self::BackupJob(name) => format!("tool:backup:job:{name}"),
            Self::Settings(page) => format!("tool:settings:{page}"),
        }
    }

    /// The action an id names, or `None` for anything else (checked again before running).
    fn from_id(id: &str) -> Option<Self> {
        let rest = id.strip_prefix("tool:")?;
        let (tool, detail) = rest.split_once(':')?;

        match (tool, detail) {
            ("snip", delay) => delay
                .parse()
                .ok()
                .filter(|delay| *delay <= MAX_SNIP_DELAY)
                .map(|delay| Self::Snip { delay }),
            ("ocr", "area") => Some(Self::Ocr { single_line: false }),
            ("ocr", "line") => Some(Self::Ocr { single_line: true }),
            ("pick", "screen") => Some(Self::PickColor),
            ("pick", "editor") => Some(Self::ColorEditor),
            ("awake", "on") => Some(Self::AwakeOn),
            ("awake", "off") => Some(Self::AwakeOff),
            ("awake", detail) => detail
                .strip_prefix("for:")
                .filter(|time| valid_duration(time))
                .map(|time| Self::AwakeFor(time.to_owned())),
            ("timer", detail) => {
                if let Some(id) = detail.strip_prefix("cancel:") {
                    return (id == "all" || timers::valid_id(id))
                        .then(|| Self::TimerCancel(id.to_owned()));
                }

                let (time, label) = detail.strip_prefix("start:")?.split_once(':')?;

                (timers::parse_duration(time).is_some() && timers::clean_label(label) == label)
                    .then(|| Self::TimerStart {
                        time: time.to_owned(),
                        label: label.to_owned(),
                    })
            }
            ("ruler", "screen") => Some(Self::Ruler),
            ("backup", "all") => Some(Self::BackupAll),
            ("backup", detail) => detail
                .strip_prefix("job:")
                .filter(|name| valid_job(name))
                .map(|name| Self::BackupJob(name.to_owned())),
            ("settings", page) => SETTINGS_PAGES
                .into_iter()
                .find(|known| *known == page)
                .map(Self::Settings),
            _ => None,
        }
    }

    /// The `aujar` arguments, or `None` for actions the launcher handles itself.
    fn args(&self) -> Option<Vec<String>> {
        let args: Vec<&str> = match self {
            Self::Snip { delay } => {
                return Some(vec!["snip".into(), "--delay".into(), delay.to_string()]);
            }
            Self::Ocr { single_line: false } => vec!["text"],
            Self::Ocr { single_line: true } => vec!["text", "--single-line"],
            Self::PickColor => vec!["color", "pick"],
            Self::ColorEditor => vec!["color", "editor"],
            Self::AwakeOn => vec!["awake", "on"],
            Self::AwakeOff => vec!["awake", "off"],
            Self::AwakeFor(time) => return Some(vec!["awake".into(), "for".into(), time.clone()]),
            Self::TimerStart { time, label } => {
                let mut args = vec!["timer".into(), "start".into(), time.clone()];

                if !label.is_empty() {
                    args.push(label.clone());
                }

                return Some(args);
            }
            Self::TimerCancel(id) => {
                return Some(vec!["timer".into(), "cancel".into(), id.clone()]);
            }
            Self::Ruler => vec!["ruler"],
            Self::BackupAll => vec!["backup", "run", "--all"],
            Self::BackupJob(name) => {
                return Some(vec!["backup".into(), "run".into(), name.clone()]);
            }
            Self::Settings(_) => return None,
        };

        Some(args.into_iter().map(str::to_owned).collect())
    }
}

/// A result for `action`.
fn result(action: Action, title: impl Into<String>, subtitle: &str, rank: u32) -> SearchResult {
    SearchResult::new(action.id(), title, ResultKind::Tool, SCORE - rank).with_subtitle(subtitle)
}

/// What a tool offers for the text typed after its word.
fn offers(tool: Tool, rest: &str) -> Vec<SearchResult> {
    match tool {
        Tool::Snip => match rest.parse::<u64>() {
            Ok(delay) if (1..=MAX_SNIP_DELAY).contains(&delay) => vec![result(
                Action::Snip { delay },
                format!("Snip in {delay} seconds"),
                "Aujar Snip: select an area, then copy, read its text or save it",
                0,
            )],
            _ => vec![
                result(
                    Action::Snip { delay: SNIP_DELAY },
                    "Snip an area",
                    "Aujar Snip: select an area, then copy, read its text or save it",
                    0,
                ),
                result(
                    Action::Snip { delay: 5 },
                    "Snip in 5 seconds",
                    "Time to open a menu or hover a tooltip first",
                    1,
                ),
            ],
        },
        Tool::Ocr => vec![
            result(
                Action::Ocr { single_line: false },
                "Extract text from an area",
                "Text Extractor: select part of the screen; its text is copied",
                0,
            ),
            result(
                Action::Ocr { single_line: true },
                "Extract text as one line",
                "The same, joined into a single line",
                1,
            ),
            result(
                Action::Settings("text-extractor"),
                "Text Extractor settings",
                "Languages, shortcut and capture",
                2,
            ),
        ],
        Tool::Pick => vec![
            result(
                Action::PickColor,
                "Pick a color from the screen",
                "Copied in your default format and added to the history",
                0,
            ),
            result(
                Action::ColorEditor,
                "Open the color editor",
                "Your color history, every format",
                1,
            ),
            result(
                Action::Settings("color-picker"),
                "Color Picker settings",
                "Formats, shortcut and history",
                2,
            ),
        ],
        Tool::Awake => {
            let typed = rest.to_lowercase();

            if valid_duration(&typed) {
                let shown = if typed.chars().all(|c| c.is_ascii_digit()) {
                    format!("{typed} minutes")
                } else {
                    typed.clone()
                };

                return vec![result(
                    Action::AwakeFor(typed),
                    format!("Keep awake for {shown}"),
                    "The computer will not sleep until then",
                    0,
                )];
            }

            match typed.as_str() {
                "off" | "stop" | "sleep" => vec![result(
                    Action::AwakeOff,
                    "Let the computer sleep again",
                    "Turn Awake off",
                    0,
                )],
                "on" => vec![result(
                    Action::AwakeOn,
                    "Keep awake until turned off",
                    "The computer will not sleep",
                    0,
                )],
                _ => {
                    let mut list = vec![result(
                        Action::AwakeOn,
                        "Keep awake until turned off",
                        "The computer will not sleep",
                        0,
                    )];

                    for (rank, (time, words)) in AWAKE_PRESETS.into_iter().enumerate() {
                        list.push(result(
                            Action::AwakeFor(time.to_owned()),
                            format!("Keep awake for {words}"),
                            "Or type a time: awake 45m, awake 1h30m",
                            rank as u32 + 1,
                        ));
                    }

                    list.push(result(
                        Action::AwakeOff,
                        "Let the computer sleep again",
                        "Turn Awake off",
                        5,
                    ));
                    list.push(result(
                        Action::Settings("awake"),
                        "Awake settings",
                        "Screen, timer and status",
                        6,
                    ));
                    list
                }
            }
        }
        Tool::Timer => timer_offers(rest, timers::list(), timers::now()),
        Tool::Ruler => vec![result(
            Action::Ruler,
            "Measure the screen",
            "Screen Ruler: distances between edges and boxes, in pixels; click copies",
            0,
        )],
        Tool::Backup => {
            if valid_job(rest) {
                return vec![result(
                    Action::BackupJob(rest.to_owned()),
                    format!("Run backup \u{201c}{rest}\u{201d} now"),
                    "Runs the job as cron would",
                    0,
                )];
            }

            vec![
                result(
                    Action::BackupAll,
                    "Run every backup now",
                    "Or type a job name: backup nightly",
                    0,
                ),
                result(
                    Action::Settings("backup"),
                    "Backup settings",
                    "Jobs, schedules and restore",
                    1,
                ),
            ]
        }
        Tool::MouseBorders => vec![result(
            Action::Settings("mouse-borders"),
            "Mouse Borders settings",
            "Machines, layout and pairing",
            0,
        )],
    }
}

/// Timers offered when nothing (or only a label) is typed: (time, words).
const TIMER_PRESETS: [(&str, &str); 4] = [
    ("5m", "5 minutes"),
    ("10m", "10 minutes"),
    ("25m", "25 minutes (a Pomodoro)"),
    ("1h", "1 hour"),
];

/// `5m tea`, `5 min tea`, `tea` → (the time typed, if any; the label).
fn split_timer(rest: &str) -> (Option<String>, String) {
    let mut words = rest.split_whitespace().peekable();
    let Some(first) = words.peek().copied() else {
        return (None, String::new());
    };

    if timers::parse_duration(first).is_none() {
        return (None, timers::clean_label(rest));
    }

    words.next();

    let mut time = first.to_lowercase();

    // `5 min`, `2 hours`, `30 sec`: the unit as a word of its own.
    if time.chars().all(|c| c.is_ascii_digit())
        && let Some(unit) = words
            .peek()
            .and_then(|word| match word.to_lowercase().as_str() {
                "s" | "sec" | "secs" | "second" | "seconds" => Some('s'),
                "m" | "min" | "mins" | "minute" | "minutes" => Some('m'),
                "h" | "hr" | "hrs" | "hour" | "hours" => Some('h'),
                _ => None,
            })
    {
        words.next();
        time.push(unit);
    }

    let label: Vec<&str> = words.collect();

    (Some(time), timers::clean_label(&label.join(" ")))
}

/// What `timer` offers: start the typed time, or the running timers (Enter cancels) and the
/// presets.
fn timer_offers(rest: &str, running: Vec<timers::Timer>, now: u64) -> Vec<SearchResult> {
    let (time, label) = split_timer(rest);
    let for_label = |label: &str| {
        if label.is_empty() {
            String::new()
        } else {
            format!(" for \u{201c}{label}\u{201d}")
        }
    };

    if let Some(seconds) = time.as_deref().and_then(timers::parse_duration) {
        return vec![result(
            Action::TimerStart {
                time: time.unwrap_or_default(),
                label: label.clone(),
            },
            format!(
                "Start a {} timer{}",
                timers::describe(seconds),
                for_label(&label)
            ),
            "A notification when the time is up. Type timer to see it or cancel it",
            0,
        )];
    }

    let mut list = Vec::new();

    for timer in &running {
        list.push(
            result(
                Action::TimerCancel(timer.id.clone()),
                format!(
                    "{} \u{b7} {} left",
                    timer.name(),
                    timers::clock(timer.left(now))
                ),
                "Running. Enter cancels it",
                0,
            )
            .with_detail(format!(
                "Set for {}\nEnter cancels it; no notification is shown",
                timers::describe(timer.seconds)
            )),
        );
    }

    if running.len() > 1 {
        list.push(result(
            Action::TimerCancel("all".to_owned()),
            format!("Cancel all {} timers", running.len()),
            "None of them will go off",
            1,
        ));
    }

    for (rank, (time, words)) in TIMER_PRESETS.into_iter().enumerate() {
        list.push(result(
            Action::TimerStart {
                time: time.to_owned(),
                label: label.clone(),
            },
            format!("Timer for {words}{}", for_label(&label)),
            "Or type a time: timer 90s, timer 1h30m tea",
            rank as u32 + 2,
        ));
    }

    list
}

/// Aujar's utilities as launcher results.
pub struct ToolsProvider {
    /// The `aujar` executable the actions run.
    program: String,
}

impl ToolsProvider {
    /// `program` is the path of the `aujar` executable (the daemon's own).
    pub fn new(program: impl Into<String>) -> Self {
        Self {
            program: program.into(),
        }
    }
}

impl Provider for ToolsProvider {
    fn id(&self) -> &'static str {
        "tool"
    }

    fn search(&self, query: &str) -> Vec<SearchResult> {
        let query = query.trim();
        let (word, rest) = query.split_once(char::is_whitespace).unwrap_or((query, ""));

        match Tool::from_word(&word.to_lowercase()) {
            Some(tool) => offers(tool, rest.trim()),
            None => Vec::new(),
        }
    }

    fn resolve(&self, id: &str) -> Option<Result<LaunchSpec, String>> {
        if !id.starts_with("tool:") {
            return None;
        }

        let Some(action) = Action::from_id(id) else {
            return Some(Err("not an Aujar action".to_owned()));
        };

        Some(match action.args() {
            Some(args) => Ok(LaunchSpec {
                title: format!("aujar {}", args.join(" ")),
                program: self.program.clone(),
                args,
            }),
            None => Err("settings pages open in the launcher".to_owned()),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec(id: &str) -> Option<LaunchSpec> {
        provider().resolve(id).and_then(Result::ok)
    }

    #[test]
    fn timer_starts_with_a_time_and_label() {
        let found = timer_offers("5 min tea time", Vec::new(), 0);

        assert_eq!(ids(&found), ["tool:timer:start:5m:tea time"]);
        assert_eq!(
            found[0].title,
            "Start a 5 min timer for \u{201c}tea time\u{201d}"
        );
        assert_eq!(
            spec("tool:timer:start:5m:tea time").map(|spec| spec.args),
            Some(vec![
                "timer".into(),
                "start".into(),
                "5m".into(),
                "tea time".into()
            ])
        );
        assert_eq!(
            spec("tool:timer:start:90s:").map(|spec| spec.args),
            Some(vec!["timer".into(), "start".into(), "90s".into()])
        );
    }

    #[test]
    fn timer_lists_running_and_presets() {
        let running = vec![timers::Timer {
            id: "abc1".into(),
            label: "tea".into(),
            seconds: 300,
            ends: 245,
        }];
        let found = timer_offers("", running, 0);

        assert_eq!(found[0].id, "tool:timer:cancel:abc1");
        assert_eq!(found[0].title, "tea \u{b7} 4:05 left");
        assert_eq!(found.len(), 1 + TIMER_PRESETS.len());
        assert_eq!(
            timer_offers("tea", Vec::new(), 0)[0].id,
            "tool:timer:start:5m:tea"
        );
    }

    #[test]
    fn timer_ids_are_checked() {
        assert!(spec("tool:timer:cancel:all").is_some());
        assert!(spec("tool:timer:cancel:../x").is_none());
        assert!(spec("tool:timer:start:5x:").is_none());
        assert!(spec("tool:timer:start:5m:a:b").is_none());
        assert!(spec("tool:timer:start:5m").is_none());
    }

    fn provider() -> ToolsProvider {
        ToolsProvider::new("/usr/bin/aujar")
    }

    fn ids(results: &[SearchResult]) -> Vec<&str> {
        results.iter().map(|result| result.id.as_str()).collect()
    }

    #[test]
    fn words_bring_up_their_tool() {
        assert_eq!(ids(&provider().search("snip"))[0], "tool:snip:1");
        assert_eq!(ids(&provider().search("snip 8")), ["tool:snip:8"]);
        assert_eq!(ids(&provider().search("OCR"))[0], "tool:ocr:area");
        assert_eq!(ids(&provider().search("pick"))[1], "tool:pick:editor");
        assert_eq!(ids(&provider().search("awake 45m")), ["tool:awake:for:45m"]);
        assert_eq!(ids(&provider().search("awake off")), ["tool:awake:off"]);
        assert_eq!(
            ids(&provider().search("backup nightly")),
            ["tool:backup:job:nightly"]
        );
        assert_eq!(
            ids(&provider().search("mwb")),
            ["tool:settings:mouse-borders"]
        );
        assert!(provider().search("firefox").is_empty());
        assert!(
            provider()
                .search("awake")
                .iter()
                .all(|result| result.kind == ResultKind::Tool)
        );
    }

    #[test]
    fn ids_become_fixed_command_lines() {
        let spec = |id: &str| provider().resolve(id).and_then(Result::ok);

        assert_eq!(
            spec("tool:awake:for:1h30m").map(|spec| spec.args),
            Some(vec!["awake".into(), "for".into(), "1h30m".into()])
        );
        assert_eq!(
            spec("tool:snip:5").map(|spec| spec.args),
            Some(vec!["snip".into(), "--delay".into(), "5".into()])
        );
        assert_eq!(
            spec("tool:ocr:line").map(|spec| spec.program),
            Some("/usr/bin/aujar".into())
        );
    }

    #[test]
    fn anything_else_is_refused() {
        for id in [
            "tool:snip:61",
            "tool:awake:for:1h; rm -rf ~",
            "tool:backup:job:../../etc",
            "tool:backup:job:a b",
            "tool:settings:anything",
            "tool:nope:x",
        ] {
            assert!(matches!(provider().resolve(id), Some(Err(_))), "{id}");
        }

        assert!(provider().resolve("apps:firefox").is_none());
        // Settings pages are the launcher's business.
        assert!(matches!(
            provider().resolve("tool:settings:awake"),
            Some(Err(_))
        ));
    }

    #[test]
    fn durations_and_job_names_are_checked() {
        assert!(valid_duration("90") && valid_duration("1h30m") && valid_duration("2d"));
        assert!(!valid_duration("h") && !valid_duration("1x") && !valid_duration(""));
        assert!(valid_job("db-prod_1.daily") && !valid_job("a/b") && !valid_job(""));
    }
}

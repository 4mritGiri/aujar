//! Aujar's own utilities from the launcher: `snip`, `ocr`, `pick`, `awake`, `backup`, `mwb`.
//!
//! Each word lists what the utility can do; Enter runs the `aujar` command for it (the daemon
//! passes in the path of its own executable). Settings pages (`tool:settings:<page>`) are
//! opened by the launcher itself and never run here.
//!
//! Result ids carry the action (`tool:awake:for:2h`) and are checked again when run, so an
//! id from anywhere can only ever become one of these fixed command lines.

use crate::model::{LaunchSpec, Provider, ResultKind, SearchResult};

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

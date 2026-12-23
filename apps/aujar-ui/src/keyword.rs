//! Tokens: a word typed at the start of the field (`weather `, `snip `, `awake `, `g `) or a
//! symbol (`<`, `>`) turns into a token. The word leaves the search field, the magnifier
//! becomes the token's icon and the placeholder says what to type next; the daemon still gets
//! `weather <text>`. Backspace in the empty field puts the word back as text.
//!
//! Every utility reachable from the launcher has one: lookups (weather, stocks, NEPSE,
//! dictionary), Aujar's tools (snip, text extractor, color picker, awake, backup, Mouse
//! Borders), windows, shell commands, remote desktop, the clipboard, and each web shortcut
//! from the settings. Pure rules only: which words are tokens and how a query splits.

/// A built-in token: its words, how it looks, and the plugin it needs (`None`: always on).
struct Builtin {
    id: &'static str,
    /// What the daemon is sent in front of the text.
    word: &'static str,
    /// Words (or one symbol) that turn into the token.
    triggers: &'static [&'static str],
    /// A symbol (`<`, `>`) needs no space after it.
    symbol: bool,
    icon: &'static str,
    placeholder: &'static str,
    plugin: Option<&'static str>,
}

const BUILTINS: &[Builtin] = &[
    Builtin {
        id: "weather",
        word: "weather",
        triggers: &["weather", "forecast"],
        symbol: false,
        icon: "icons/cloud.svg",
        placeholder: "City or place\u{2026}",
        plugin: Some("weather"),
    },
    Builtin {
        id: "stock",
        word: "stock",
        triggers: &["stock", "quote"],
        symbol: false,
        icon: "icons/trend.svg",
        placeholder: "Ticker, e.g. AAPL\u{2026}",
        plugin: Some("stocks"),
    },
    Builtin {
        id: "nepse",
        word: "nepse",
        triggers: &["nepse"],
        symbol: false,
        icon: "icons/trend.svg",
        placeholder: "Company or symbol\u{2026}",
        plugin: Some("nepse"),
    },
    Builtin {
        id: "define",
        word: "define",
        triggers: &["define"],
        symbol: false,
        icon: "icons/book.svg",
        placeholder: "Word to look up\u{2026}",
        plugin: Some("dictionary"),
    },
    Builtin {
        id: "snip",
        word: "snip",
        triggers: &["snip", "screenshot"],
        symbol: false,
        icon: "icons/crop.svg",
        placeholder: "Seconds to wait (optional)\u{2026}",
        plugin: None,
    },
    Builtin {
        id: "ocr",
        word: "ocr",
        triggers: &["ocr"],
        symbol: false,
        icon: "icons/scan-text.svg",
        placeholder: "Enter to select an area\u{2026}",
        plugin: None,
    },
    Builtin {
        id: "pick",
        word: "pick",
        triggers: &["pick"],
        symbol: false,
        icon: "icons/eyedropper.svg",
        placeholder: "Enter to pick from the screen\u{2026}",
        plugin: None,
    },
    Builtin {
        id: "awake",
        word: "awake",
        triggers: &["awake", "caffeine"],
        symbol: false,
        icon: "icons/timer.svg",
        placeholder: "How long, e.g. 45m or 2h\u{2026}",
        plugin: None,
    },
    Builtin {
        id: "backup",
        word: "backup",
        triggers: &["backup"],
        symbol: false,
        icon: "icons/database.svg",
        placeholder: "Job name (empty: every job)\u{2026}",
        plugin: None,
    },
    Builtin {
        id: "mwb",
        word: "mwb",
        triggers: &["mwb"],
        symbol: false,
        icon: "icons/mouse.svg",
        placeholder: "Mouse Borders\u{2026}",
        plugin: None,
    },
    Builtin {
        id: "rdp",
        word: "rdp",
        triggers: &["rdp", "nexdesk"],
        symbol: false,
        icon: "icons/monitor.svg",
        placeholder: "Saved connection\u{2026}",
        plugin: Some("nexdesk"),
    },
    Builtin {
        id: "clip",
        word: "clip",
        triggers: &["clip", "cb"],
        symbol: false,
        icon: "icons/clipboard.svg",
        placeholder: "Search the clipboard history\u{2026}",
        plugin: Some("clipboard"),
    },
    Builtin {
        id: "note",
        word: "note",
        triggers: &["note"],
        symbol: false,
        icon: "icons/note.svg",
        placeholder: "Write a note, Enter saves it\u{2026}",
        plugin: Some("notes"),
    },
    Builtin {
        id: "notes",
        word: "notes",
        triggers: &["notes"],
        symbol: false,
        icon: "icons/note.svg",
        placeholder: "Search your notes\u{2026}",
        plugin: Some("notes"),
    },
    Builtin {
        id: "pw",
        word: "pw",
        triggers: &["pw", "vault", "password", "passwords"],
        symbol: false,
        icon: "icons/lock.svg",
        placeholder: "Search your passwords\u{2026}",
        plugin: Some("vault"),
    },
    Builtin {
        id: "windows",
        word: "<",
        triggers: &["<"],
        symbol: true,
        icon: "icons/window.svg",
        placeholder: "Window or app to switch to\u{2026}",
        plugin: Some("windows"),
    },
    Builtin {
        id: "shell",
        word: ">",
        triggers: &[">"],
        symbol: true,
        icon: "icons/terminal.svg",
        placeholder: "Command to run in a shell\u{2026}",
        plugin: Some("shell"),
    },
];

/// One token the field can hold.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Token {
    /// Stable name: `weather`, `snip`, `web:g`.
    pub id: String,
    word: String,
    triggers: Vec<String>,
    symbol: bool,
    pub icon: &'static str,
    pub placeholder: String,
}

impl Token {
    /// The word typed for it (`weather`, `<`), put back by Backspace.
    pub(crate) fn word(&self) -> &str {
        &self.word
    }

    /// What it looked like typed: `weather ` (with its space) or `<`.
    pub(crate) fn typed(&self) -> String {
        if self.symbol {
            self.word.clone()
        } else {
            format!("{} ", self.word)
        }
    }

    /// The query sent for `text` typed after the token (the bare word when nothing is).
    pub(crate) fn query(&self, text: &str) -> String {
        let text = text.trim_start();

        match (text.is_empty(), self.symbol) {
            (true, _) => self.word.clone(),
            (false, true) => format!("{}{text}", self.word),
            (false, false) => format!("{} {text}", self.word),
        }
    }

    /// How many bytes at the start of `query` make this token, if they do.
    fn prefix_of(&self, query: &str) -> Option<usize> {
        self.triggers.iter().find_map(|trigger| {
            if self.symbol {
                let rest = query.strip_prefix(trigger.as_str())?;

                // `<` and `< ` both work; the space goes with the symbol.
                Some(trigger.len() + usize::from(rest.starts_with(' ')))
            } else {
                let head = query.get(..trigger.len() + 1)?;
                // Checked slicing: a non-ASCII character must not split mid-way.
                let word = head.get(..trigger.len())?;

                (word.eq_ignore_ascii_case(trigger) && head.ends_with(' '))
                    .then_some(trigger.len() + 1)
            }
        })
    }
}

/// Every token, built-ins first (they win over a web shortcut with the same word).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Tokens(Vec<Token>);

impl Tokens {
    /// The built-ins whose plugin `enabled` says is on, then one token per web shortcut
    /// (`(keyword, name)`, e.g. `("g", "Google")`).
    pub(crate) fn new(enabled: impl Fn(&str) -> bool, shortcuts: &[(String, String)]) -> Self {
        let builtins = BUILTINS
            .iter()
            .filter(|builtin| builtin.plugin.is_none_or(&enabled))
            .map(|builtin| Token {
                id: builtin.id.to_owned(),
                word: builtin.word.to_owned(),
                triggers: builtin
                    .triggers
                    .iter()
                    .map(|word| (*word).to_owned())
                    .collect(),
                symbol: builtin.symbol,
                icon: builtin.icon,
                placeholder: builtin.placeholder.to_owned(),
            });
        let web = shortcuts
            .iter()
            .filter(|(keyword, _)| {
                !keyword.is_empty()
                    && !keyword.contains(char::is_whitespace)
                    && keyword.chars().any(char::is_alphanumeric)
            })
            .map(|(keyword, name)| Token {
                id: format!("web:{keyword}"),
                word: keyword.clone(),
                triggers: vec![keyword.clone()],
                symbol: false,
                icon: "icons/globe.svg",
                placeholder: format!("Search {name}\u{2026}"),
            });

        Self(builtins.chain(web).collect())
    }

    /// The token `query` starts with and how many bytes that takes, so the rest stays in the
    /// field.
    pub(crate) fn split(&self, query: &str) -> Option<(Token, usize)> {
        self.0
            .iter()
            .find_map(|token| token.prefix_of(query).map(|prefix| (token.clone(), prefix)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tokens() -> Tokens {
        Tokens::new(
            |_| true,
            &[
                ("g".into(), "Google".into()),
                ("weather".into(), "Shadowed".into()),
                ("a b".into(), "Broken".into()),
            ],
        )
    }

    fn split(query: &str) -> Option<(String, usize)> {
        tokens()
            .split(query)
            .map(|(token, prefix)| (token.id, prefix))
    }

    #[test]
    fn words_and_a_space_make_a_token() {
        assert_eq!(split("weather pokhara"), Some(("weather".into(), 8)));
        assert_eq!(split("Forecast "), Some(("weather".into(), 9)));
        assert_eq!(split("awake 2h"), Some(("awake".into(), 6)));
        assert_eq!(split("snip "), Some(("snip".into(), 5)));
        assert_eq!(split("g rust"), Some(("web:g".into(), 2)));
    }

    #[test]
    fn symbols_need_no_space() {
        assert_eq!(split("<"), Some(("windows".into(), 1)));
        assert_eq!(split("< fire"), Some(("windows".into(), 2)));
        assert_eq!(split(">ls"), Some(("shell".into(), 1)));
    }

    #[test]
    fn other_text_stays_text() {
        assert_eq!(split("weather"), None);
        assert_eq!(split("weatherman "), None);
        assert_eq!(split("pokhara weather"), None);
        assert_eq!(split("text editor"), None);
        assert_eq!(split("wéather x"), None);
        assert_eq!(split(""), None);
    }

    #[test]
    fn built_ins_win_and_bad_shortcuts_are_skipped() {
        let tokens = tokens();

        assert_eq!(
            tokens
                .split("weather x")
                .map(|(token, _)| token.placeholder),
            Some("City or place\u{2026}".into())
        );
        assert_eq!(tokens.split("a b x"), None);
    }

    #[test]
    fn disabled_plugins_keep_their_words() {
        let tokens = Tokens::new(|plugin| plugin != "stocks", &[]);

        assert!(tokens.split("stock aapl").is_none());
        // Aujar's own tools need no plugin.
        assert!(tokens.split("backup nightly").is_some());
    }

    #[test]
    fn the_daemon_gets_the_word_back() {
        let token = |query: &str| tokens().split(query).map(|(token, _)| token);

        assert_eq!(
            token("weather x").map(|t| t.query("Pokhara")),
            Some("weather Pokhara".into())
        );
        assert_eq!(
            token("nepse x").map(|t| t.query("  ")),
            Some("nepse".into())
        );
        assert_eq!(token("< x").map(|t| t.query("fire")), Some("<fire".into()));
        assert_eq!(token("< x").map(|t| t.typed()), Some("<".into()));
        assert_eq!(token("g x").map(|t| t.typed()), Some("g ".into()));
    }
}

//! Tokens of a line, with where each is in it.

use std::ops::Range;

#[derive(Debug, Clone, PartialEq)]
pub enum Token {
    Number(f64),
    /// In lower case.
    Word(String),
    /// `+ - * / ^ ( ) % , : = °`, or a sign that no sum has.
    Sign(char),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Lexed {
    pub token: Token,
    pub range: Range<usize>,
}

impl Lexed {
    pub fn is(&self, sign: char) -> bool {
        self.token == Token::Sign(sign)
    }

    pub fn word(&self) -> Option<&str> {
        match &self.token {
            Token::Word(word) => Some(word),
            _ => None,
        }
    }

    pub fn is_number(&self) -> bool {
        matches!(self.token, Token::Number(_))
    }
}

/// `==`, `<=`, `=>`: signs with `=` in them that ask for nothing.
pub const OTHER: char = '\u{0}';

/// Functions that take several numbers: a comma in them parts two of them.
const MANY: [&str; 9] = [
    "sum", "total", "avg", "average", "mean", "min", "max", "count", "round",
];

/// Written before or after an amount, and left out.
const MONEY: [&str; 14] = [
    "rs", "npr", "inr", "usd", "eur", "gbp", "rupee", "rupees", "dollar", "dollars", "euro",
    "euros", "रु", "रू",
];

fn digit(c: char) -> Option<char> {
    match c {
        '0'..='9' => Some(c),
        // Devanagari.
        '\u{966}'..='\u{96f}' => char::from_digit(c as u32 - 0x966, 10),
        _ => None,
    }
}

fn is_word(c: char) -> bool {
    // A virama or a nukta is inside of a Devanagari word.
    c.is_alphanumeric() && !matches!(c, '²' | '³') || c == '_' || matches!(c, '\u{94d}' | '\u{93c}')
}

/// How many characters of `chars` are digits.
fn digits(chars: &[(usize, char)]) -> usize {
    chars
        .iter()
        .take_while(|(_, c)| digit(*c).is_some())
        .count()
}

/// The end of the number that starts at `at`: `1,250.5`, `12,50,000`, `1e5`.
fn number_end(chars: &[(usize, char)], at: usize, commas: bool) -> usize {
    let mut end = at + digits(&chars[at..]);
    let is = |at: usize, sign: char| chars.get(at).is_some_and(|(_, c)| *c == sign);

    if commas && (1..=3).contains(&(end - at)) {
        // Groups of two or three, the last one of three.
        let (mut next, mut good) = (end, end);

        while is(next, ',') {
            match digits(&chars[next + 1..]) {
                3 => {
                    next += 4;
                    good = next;
                }
                2 => next += 3,
                _ => break,
            }
        }

        end = good;
    }

    if is(end, '.') && digits(&chars[(end + 1).min(chars.len())..]) > 0 {
        end += 1 + digits(&chars[end + 1..]);
    }

    if is(end, 'e') || is(end, 'E') {
        let sign = usize::from(is(end + 1, '+') || is(end + 1, '-'));
        let from = (end + 1 + sign).min(chars.len());
        let power = digits(&chars[from..]);

        if power > 0 && !chars.get(from + power).is_some_and(|(_, c)| is_word(*c)) {
            end = from + power;
        }
    }

    end
}

pub fn lex(text: &str) -> Vec<Lexed> {
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let place = |at: usize| chars.get(at).map_or(text.len(), |(offset, _)| *offset);
    let mut out: Vec<Lexed> = Vec::new();
    // Of each open parenthesis: whether commas part numbers in it.
    let mut open: Vec<bool> = Vec::new();
    let mut at = 0;

    while let Some(&(_, c)) = chars.get(at) {
        let next = chars.get(at + 1).map(|(_, c)| *c);
        let from = at;
        let token =
            if digit(c).is_some() || (c == '.' && next.is_some_and(|next| digit(next).is_some())) {
                at = number_end(&chars, at, !open.last().copied().unwrap_or_default());

                let written: String = chars[from..at]
                    .iter()
                    .filter(|(_, c)| *c != ',')
                    .map(|(_, c)| digit(*c).unwrap_or(*c))
                    .collect();

                match written.parse() {
                    Ok(number) => Token::Number(number),
                    Err(_) => Token::Sign(OTHER),
                }
            } else if is_word(c) || (c == '°' && next.is_some_and(|next| "CcFf".contains(next))) {
                at += 1;

                while chars.get(at).is_some_and(|(_, c)| is_word(*c)) {
                    at += 1;
                }

                Token::Word(text[place(from)..place(at)].to_lowercase())
            } else if matches!(c, '=' | '<' | '>' | '!' | ':' | '~') && next == Some('=')
                || c == '=' && next == Some('>')
            {
                at += 2;
                Token::Sign(OTHER)
            } else if c == '*' && next == Some('*') {
                // Bold: not a part of the sum.
                at += 2;
                continue;
            } else {
                at += 1;

                match c {
                    ' ' | '\t' | '\u{a0}' | '`' | '$' | '€' | '£' | '¥' | '₹' => continue,
                    '×' | '·' | '∙' => Token::Sign('*'),
                    '÷' => Token::Sign('/'),
                    '−' => Token::Sign('-'),
                    '√' => Token::Word("sqrt".to_owned()),
                    '²' | '³' => {
                        out.push(Lexed {
                            token: Token::Sign('^'),
                            range: place(from)..place(from),
                        });
                        Token::Number(if c == '²' { 2. } else { 3. })
                    }
                    '(' => {
                        let many = out
                            .last()
                            .and_then(Lexed::word)
                            .is_some_and(|word| MANY.contains(&word));

                        open.push(many);
                        Token::Sign(c)
                    }
                    ')' => {
                        open.pop();
                        Token::Sign(c)
                    }
                    '+' | '-' | '*' | '/' | '^' | '%' | ',' | ':' | '=' | '°' => Token::Sign(c),
                    _ => Token::Sign(OTHER),
                }
            };

        out.push(Lexed {
            token,
            range: place(from)..place(at),
        });
    }

    without_money(out, text)
}

/// `Rs 500` and `500 rupees` are 500.
fn without_money(tokens: Vec<Lexed>, text: &str) -> Vec<Lexed> {
    let is_money = |at: usize| {
        let word = tokens[at].word();

        word.is_some_and(|word| MONEY.contains(&word)) && {
            // `Rs. 500` too.
            let after = at + 1 + usize::from(is_dot(&tokens, at + 1, text));

            tokens.get(after).is_some_and(Lexed::is_number) || at > 0 && tokens[at - 1].is_number()
        }
    };
    let drop: Vec<bool> = (0..tokens.len())
        .map(|at| is_money(at) || at > 0 && is_dot(&tokens, at, text) && is_money(at - 1))
        .collect();

    tokens
        .into_iter()
        .zip(drop)
        .filter(|(_, drop)| !drop)
        .map(|(token, _)| token)
        .collect()
}

fn is_dot(tokens: &[Lexed], at: usize, text: &str) -> bool {
    tokens
        .get(at)
        .is_some_and(|token| &text[token.range.clone()] == ".")
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;

    fn numbers(text: &str) -> Vec<f64> {
        lex(text)
            .into_iter()
            .filter_map(|lexed| match lexed.token {
                Token::Number(number) => Some(number),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn commas_group_digits_or_part_numbers() {
        assert_eq!(numbers("1,250 * 4"), [1250., 4.]);
        assert_eq!(numbers("12,50,000"), [1_250_000.]);
        assert_eq!(numbers("3,4"), [3., 4.]);
        assert_eq!(numbers("max(10,200)"), [10., 200.]);
        assert_eq!(numbers("sqrt(1,600)"), [1600.]);
    }

    #[test]
    fn numbers_of_many_kinds() {
        assert_eq!(numbers(".5 1e3 2.5e-1"), [0.5, 1000., 0.25]);
        assert_eq!(numbers("१२०० + ५"), [1200., 5.]);
    }

    #[test]
    fn money_is_left_out_beside_an_amount_only() {
        assert_eq!(lex("Rs. 500").len(), 1);
        assert_eq!(lex("500 rupees").len(), 1);
        assert_eq!(lex("$5").len(), 1);
        assert_eq!(lex("rupees went").len(), 2);
    }

    #[test]
    fn ranges_are_places_in_the_text() {
        let text = "किराया = 5";
        let tokens = lex(text);

        assert_eq!(&text[tokens[0].range.clone()], "किराया");
        assert_eq!(&text[tokens[2].range.clone()], "5");
    }
}

// endregion: --- Tests

use super::*;

#[test]
fn characters_step_over_multibyte_text() {
    let text = "a\u{e9}b";

    assert_eq!(next_char(text, 0), 1);
    assert_eq!(next_char(text, 1), 3);
    assert_eq!(previous_char(text, 3), 1);
    assert_eq!(previous_char(text, 0), 0);
    assert_eq!(next_char(text, text.len()), text.len());
}

#[test]
fn words_skip_spaces_and_punctuation() {
    let text = "cargo run -p aujar";

    assert_eq!(next_word(text, 0), 5);
    assert_eq!(next_word(text, 5), 9);
    assert_eq!(previous_word(text, text.len()), 13);
    assert_eq!(previous_word(text, 9), 6);
    assert_eq!(previous_word(text, 0), 0);
}

#[test]
fn a_double_click_selects_the_word_under_it() {
    let text = "sanchar git:(master) make";

    assert_eq!(&text[word_at(text, 2)], "sanchar");
    assert_eq!(&text[word_at(text, 14)], "master");
    assert_eq!(&text[word_at(text, text.len())], "make");
    assert_eq!(word_at("", 0), 0..0);
}

#[test]
fn lines_are_found_around_an_offset() {
    let text = "one\ntwo\nthree";

    assert_eq!(line_start(text, 5), 4);
    assert_eq!(line_end(text, 5), 7);
    assert_eq!(line_start(text, 0), 0);
    assert_eq!(line_end(text, 9), text.len());
}

#[test]
fn search_matches_ignore_case() {
    let text = "Compiling sanchar; compiling client";

    assert_eq!(find_all(text, "compiling"), [0..9, 19..28]);
    assert_eq!(find_all(text, "  CLIENT "), vec![29..35]);
    assert!(find_all(text, "").is_empty());
    assert!(find_all(text, "nothing").is_empty());

    // Offsets stay on the original text when lower-casing changes lengths.
    let text = "\u{130}stanbul istanbul";
    let matches = find_all(text, "stanbul");

    assert_eq!(matches.len(), 2);
    for range in matches {
        assert_eq!(&text[range], "stanbul");
    }
}

#[test]
fn a_hidden_password_keeps_its_offsets() {
    let text = "p\u{e9}\u{928}w";

    assert_eq!(mask(text), "*".repeat(text.len()));
    assert_eq!(mask(""), "");
}

#[test]
fn markdown_is_found_without_overlaps() {
    let text = "# Trip\nLeave **Friday** *early*, see [[Fewa Mail]]. 2 * 3 * 4\n> `code`";
    let found: Vec<(&str, Look)> = spans(text)
        .into_iter()
        .filter(|span| span.look != Look::Mark)
        .map(|span| (&text[span.range], span.look))
        .collect();

    assert_eq!(
        found,
        [
            ("Trip", Look::Bold),
            ("Friday", Look::Bold),
            ("early", Look::Italic),
            ("Fewa Mail", Look::Link),
            ("code", Look::Code),
        ]
    );
    assert!(
        spans(text)
            .windows(2)
            .all(|pair| pair[0].range.end <= pair[1].range.start)
    );
    // Unfinished marks, and letters of several bytes.
    assert!(spans("**\u{928}\u{947} [[ `").is_empty());
}

#[test]
fn marks_go_on_and_off() {
    let toggle = |text: &str, selection: Range<usize>| {
        let (range, new) = marked(text, &selection, "**");
        let mut text = text.to_owned();

        text.replace_range(range, &new);
        text
    };

    assert_eq!(toggle("go now", 3..6), "go **now**");
    assert_eq!(toggle("go now", 4..4), "go **now**");
    assert_eq!(toggle("go **now**", 5..8), "go now");
    assert_eq!(toggle("go **now**", 3..10), "go now");
    assert_eq!(toggle("", 0..0), "****");
    assert_eq!(toggle("a\nb", 0..3), "**a**\n**b**");
    assert_eq!(prefixed("a\n- b", "# "), "# a\n# b");
    assert_eq!(prefixed("# a", "# "), "a");
    assert_eq!(plain("# **a** [[b]] ~~c~~"), "a [[b]] c");
}

#[test]
fn places_go_through_what_is_folded() {
    // `ab **cd** $x^2$ e`: the marks are gone, and six letters stand for the formula.
    let folds = [Fold::gone(3..5), Fold::gone(7..9), Fold::room(10..15, 6)];

    assert_eq!(folded_at(&folds, 0), 0);
    assert_eq!(folded_at(&folds, 5), 3);
    assert_eq!(folded_at(&folds, 10), 6);
    assert_eq!(folded_at(&folds, 15), 12);
    assert_eq!(folded_at(&folds, 17), 14);
    // Behind the formula and before it.
    assert_eq!(unfolded(&folds, 12), 15);
    assert_eq!(unfolded(&folds, 7), 10);
    assert_eq!(unfolded(&folds, 11), 15);
    assert_eq!(unfolded(&folds, 14), 17);

    // An indent stands for nothing in the text.
    let indent = [Fold::room(0..0, 4)];

    assert_eq!(folded_at(&indent, 2), 6);
    assert_eq!(unfolded(&indent, 6), 2);
    assert_eq!(unfolded(&indent, 1), 0);
}

#[test]
fn the_caret_stands_before_an_answer() {
    // `2+2=` with ` 4` shown behind it, and a line under it.
    let folds = [Fold {
        range: 4..4,
        shown: 2,
        ghost: Some(0),
    }];

    assert_eq!(folded_at(&folds, 4), 4);
    assert_eq!(folded_at(&folds, 5), 7);
    // A click on the answer, and behind it.
    assert_eq!(unfolded(&folds, 5), 4);
    assert_eq!(unfolded(&folds, 6), 4);
    assert_eq!(unfolded(&folds, 7), 5);
}

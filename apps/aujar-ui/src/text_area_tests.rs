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

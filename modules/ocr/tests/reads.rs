//! Reads a small bill with the models as they are.

use aujar_ocr::{Models, Page, Reader, Word};

fn file(name: &str) -> Vec<u8> {
    std::fs::read(format!("{}/{name}", env!("CARGO_MANIFEST_DIR"))).unwrap_or_default()
}

/// Of a picture of 420 to 110 dots.
fn read(name: &str) -> Vec<Word> {
    let gray = file(name);
    let (wide, high) = (420, 110);
    let dots: Vec<u8> = gray[gray.len().saturating_sub(wide * high)..]
        .iter()
        .flat_map(|dot| [*dot, *dot, *dot, 255])
        .collect();
    let models = Models {
        find: file("models/find.onnx"),
        quick: file("models/quick.onnx"),
        sure: file("models/sure.onnx"),
        numerals: file("models/numerals.onnx"),
    };

    Reader::new(models)
        .and_then(|reader| reader.read(Page::new(wide, high, &dots)?))
        .unwrap_or_default()
}

#[test]
fn a_bill_is_read_with_its_numbers() {
    let words = read("tests/bill.pgm");
    let text: Vec<&str> = words.iter().map(|word| word.text.as_str()).collect();
    let starts: Vec<&str> = words
        .iter()
        .filter(|word| word.start)
        .map(|word| word.text.as_str())
        .collect();

    assert_eq!(
        text.join(" "),
        "Total amount 91,648,148 Café in Zürich, paid 1,250.75"
    );
    assert_eq!(starts, ["Total", "Café"]);
    // Where the number stands: the page finds the columns of a table by it.
    assert!((words[2].at[0] - 270.0).abs() < 8.0, "{:?}", words[2]);
    assert!(words.iter().all(|word| word.sure > 0.8));
}

#[test]
fn numbers_in_digits_of_devanagari_are_read() {
    let words = read("tests/numerals.pgm");
    let text: Vec<&str> = words.iter().map(|word| word.text.as_str()).collect();

    assert_eq!(
        text,
        ["९,३८१,८२९,१६९", "(५२०,६९०)", "१,९६०,००४,०९८", "६७.४५%"]
    );
    assert!(words.iter().all(|word| word.sure > 0.8));
}

#[test]
fn what_is_no_picture_is_said() {
    assert!(Page::new(10, 10, &[0; 399]).is_err());
    assert!(Page::new(0, 0, &[]).is_err());
}

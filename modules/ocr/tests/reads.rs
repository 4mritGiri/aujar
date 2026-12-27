//! Reads a small bill with the models as they are.

use aujar_ocr::{Models, Page, Reader};

fn file(name: &str) -> Vec<u8> {
    std::fs::read(format!("{}/{name}", env!("CARGO_MANIFEST_DIR"))).unwrap_or_default()
}

#[test]
fn a_bill_is_read_with_its_numbers() {
    let gray = file("tests/bill.pgm");
    let (wide, high) = (420, 110);
    let dots: Vec<u8> = gray[gray.len() - wide * high..]
        .iter()
        .flat_map(|dot| [*dot, *dot, *dot, 255])
        .collect();
    let models = Models {
        find: file("models/find.onnx"),
        quick: file("models/quick.onnx"),
        sure: file("models/sure.onnx"),
    };
    let reader = Reader::new(models).expect("models");
    let words = reader
        .read(Page::new(wide, high, &dots).expect("picture"))
        .expect("words");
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
fn what_is_no_picture_is_said() {
    assert!(Page::new(10, 10, &[0; 399]).is_err());
    assert!(Page::new(0, 0, &[]).is_err());
}

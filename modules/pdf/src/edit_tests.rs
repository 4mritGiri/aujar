use super::*;
use crate::{Picture, read::Book};

const RED: [u8; 4] = [200, 0, 0, 255];
const BLUE: [u8; 4] = [0, 0, 200, 255];

/// Pages in one color each, 300 by 400 points, with their boxes and names in the tree over them.
fn file(colors: &[[u8; 4]]) -> Vec<u8> {
    let mut file = Document::with_version("1.4");
    let tree = file.new_object_id();
    let kids: Vec<Object> = colors
        .iter()
        .map(|color| {
            // Ends in the middle of a changed state, as real files do.
            let drawing = format!(
                "q {} {} {} rg 0 0 300 400 re f 0.5 0 0 0.5 9 9 cm",
                f32::from(color[0]) / 255.0,
                f32::from(color[1]) / 255.0,
                f32::from(color[2]) / 255.0,
            );
            let drawing = file.add_object(Stream::new(Dictionary::new(), drawing.into_bytes()));

            file.add_object(dictionary! {
                "Type" => "Page", "Parent" => tree, "Contents" => drawing,
            })
            .into()
        })
        .collect();

    file.set_object(
        tree,
        dictionary! {
            "Type" => "Pages", "Count" => kids.len() as i64, "Kids" => kids,
            "MediaBox" => vec![0.into(), 0.into(), 300.into(), 400.into()],
            "Resources" => Dictionary::new(),
        },
    );

    let root = file.add_object(dictionary! { "Type" => "Catalog", "Pages" => tree });

    file.trailer.set("Root", root);

    let mut out = Vec::new();

    file.save_to(&mut out).unwrap();
    out
}

fn dot(page: &Picture, x: f32, y: f32) -> [u8; 4] {
    let at = ((y * page.high as f32) as usize * page.wide + (x * page.wide as f32) as usize) * 4;

    page.dots[at..at + 4].try_into().unwrap()
}

fn near(a: [u8; 4], b: [u8; 4]) -> bool {
    a.iter().zip(b).all(|(a, b)| a.abs_diff(b) < 12)
}

fn plan(text: &str) -> Plan {
    serde_json::from_str(text).unwrap()
}

#[test]
fn pages_move_turn_and_go() {
    let mut making = Making::new();

    making
        .add_file(&file(&[RED, BLUE, [0, 200, 0, 255]]), "")
        .unwrap();

    let out = making
        .finish(&plan(
            r#"{"title":"दुई","pages":[{"from":[0,1],"turn":1},{"from":[0,0]},{"from":[0,1]}]}"#,
        ))
        .unwrap();
    let book = Book::open(out.clone(), "").unwrap();

    assert_eq!(
        book.sizes(),
        [(400.0, 300.0), (300.0, 400.0), (400.0, 300.0)]
    );
    assert!(near(dot(&book.draw(0, 80.0).unwrap(), 0.5, 0.5), BLUE));
    assert!(near(dot(&book.draw(1, 80.0).unwrap(), 0.5, 0.5), RED));
    assert!(matches!(book.draw(3, 80.0), Err(Fault::NoPage)));

    // The page that was taken out is not in the file any more.
    let again = Document::load_mem(&out).unwrap();
    let streams = again
        .objects
        .values()
        .filter_map(|object| object.as_stream().ok())
        // The list of the objects is one too.
        .filter(|stream| !stream.dict.has_type(b"XRef"))
        .count();

    assert_eq!(streams, 2);
}

#[test]
fn drawing_is_where_it_was_drawn() {
    // Turned in every way, in the file already and now.
    for before in 0..4 {
        let mut making = Making::new();

        making.add_file(&file(&[RED]), "").unwrap();

        let turned = making
            .finish(&plan(&format!(
                r#"{{"pages":[{{"from":[0,0],"turn":{before}}}]}}"#
            )))
            .unwrap();

        for turn in 0..4 {
            let mut making = Making::new();

            making.add_file(&turned, "").unwrap();

            let picture = Picture::new(1, 2, [BLUE, [0, 200, 0, 255]].concat()).unwrap();

            making.add_picture(&picture).unwrap();

            let out = making
                .finish(&plan(&format!(
                    r##"{{"pages":[{{"from":[0,0],"turn":{turn},"marks":[
                        {{"line":{{"color":"#0000c8","wide":0.1,"solid":1,"points":[[0.1,0.1],[0.6,0.1]]}}}},
                        {{"picture":{{"picture":0,"at":[0.6,0.6,0.2,0.2]}}}}
                    ]}}]}}"##
                )))
                .unwrap();
            let page = Book::open(out, "").unwrap().draw(0, 200.0).unwrap();
            let way = format!("{before} then {turn}");

            assert!(near(dot(&page, 0.3, 0.1), BLUE), "the line, {way}");
            assert!(near(dot(&page, 0.3, 0.3), RED), "beside it, {way}");
            assert!(
                near(dot(&page, 0.7, 0.63), BLUE),
                "the picture's top, {way}"
            );
            assert!(
                near(dot(&page, 0.7, 0.77), [0, 200, 0, 255]),
                "its bottom, {way}"
            );
        }
    }
}

#[test]
fn a_highlighter_leaves_the_text() {
    let mut making = Making::new();

    making.add_file(&file(&[[0, 0, 0, 255]]), "").unwrap();

    let out = making
        .finish(&plan(
            r##"{"pages":[
                {"from":[0,0],"marks":[{"line":{"color":"#ffff00","wide":0.2,"solid":0.5,"points":[[0.5,0.5]]}}]},
                {"marks":[{"line":{"color":"#ffff00","wide":0.2,"solid":0.5,"points":[[0.5,0.5]]}}]}
            ]}"##,
        ))
        .unwrap();
    let book = Book::open(out, "").unwrap();

    assert!(near(
        dot(&book.draw(0, 100.0).unwrap(), 0.5, 0.5),
        [0, 0, 0, 255]
    ));

    let [red, green, blue, _] = dot(&book.draw(1, 100.0).unwrap(), 0.5, 0.5);

    assert!(
        red > 240 && green > 240 && blue < 160,
        "{red} {green} {blue}"
    );
}

#[test]
fn files_are_put_together() {
    let mut making = Making::new();

    assert_eq!(making.add_file(&file(&[RED]), "").unwrap(), 0);
    assert_eq!(making.add_file(&file(&[BLUE, RED]), "").unwrap(), 1);

    let out = making
        .finish(&plan(
            r#"{"pages":[{"from":[1,0]},{"from":[0,0]},{"from":[1,1]}]}"#,
        ))
        .unwrap();
    let book = Book::open(out, "").unwrap();
    let colors = [BLUE, RED, RED];

    for (at, color) in colors.into_iter().enumerate() {
        assert!(near(dot(&book.draw(at, 40.0).unwrap(), 0.5, 0.5), color));
    }
}

#[test]
fn what_is_no_pdf_is_said() {
    assert!(matches!(
        Book::open(b"hello".to_vec(), ""),
        Err(Fault::Damaged)
    ));
    assert!(Making::new().add_file(b"%PDF-1.4 hello", "").is_err());
    assert!(matches!(
        Making::new().finish(&Plan::default()),
        Err(Fault::NoPage)
    ));
    assert!(matches!(
        Making::new().add_jpeg(vec![0xff, 0xd8, 0xff]),
        Err(Fault::Picture)
    ));
}

#[test]
fn the_size_of_a_jpeg_is_read() {
    let mut jpeg = vec![0xff, 0xd8, 0xff, 0xe0, 0, 4, 1, 2, 0xff, 0xc2, 0, 17, 8];

    jpeg.extend([0x01, 0x00, 0x02, 0x03, 3]);
    jpeg.extend([0; 12]);
    assert_eq!(jpeg_size(&jpeg), Some((0x203, 0x100, 3)));

    for end in 0..jpeg.len() - 12 {
        assert_eq!(jpeg_size(&jpeg[..end]), None);
    }
}

#[test]
fn words_on_a_picture_are_there_and_not_seen() {
    let mut making = Making::new();
    let picture = crate::Picture::new(4, 8, vec![255; 4 * 8 * 4]).unwrap();

    making.add_picture(&picture).unwrap();

    let out = making
        .finish(&plan(
            r#"{"pages":[{"picture":0,"words":[["Rice",[0.1,0.1,0.3,0.05]],["घर",[0.5,0.1,0.2,0.05]]]}]}"#,
        ))
        .unwrap();
    let file = Document::load_mem(&out).unwrap();
    let page = file.get_pages()[&1];
    let drawing = String::from_utf8(file.get_page_content(page)).unwrap();

    assert!(drawing.contains("3 Tr"));
    assert!(drawing.contains("<00520069006300650020> Tj"));
    assert!(drawing.contains("<091809300020> Tj"));

    let seen = Book::open(out, "").unwrap().draw(0, 60.0).unwrap();

    assert!(seen.dots.iter().all(|dot| *dot > 250));
}

use super::*;

fn sheet(text: &str) -> Sheet {
    let mut sheet = Sheet::default();

    sheet.update(rows_of(text), Options::default());
    sheet
}

/// The last answer of the last line.
fn last(text: &str) -> Option<String> {
    let sheet = sheet(text);
    let answer = sheet.lines().last()?.answers.last()?.clone();

    Some(match answer.value {
        Ok(_) => answer.shown,
        Err(trouble) => format!("! {trouble}"),
    })
}

#[track_caller]
fn is(text: &str, answer: &str) {
    assert_eq!(last(text).as_deref(), Some(answer), "{text}");
}

#[track_caller]
fn quiet(text: &str) {
    assert_eq!(last(text), None, "{text}");
}

#[test]
fn operators_in_their_order() {
    is("240 * 1.13 =", "271.2");
    is("2 + 3 * 4 =", "14");
    is("(2 + 3) * 4 =", "20");
    is("2^3^2 =", "512");
    is("-3^2 =", "-9");
    is("2 * -3 =", "-6");
    is("10 - 4 - 3 =", "3");
    is("100 / 10 / 2 =", "5");
    is("3 × 4 ÷ 2 =", "6");
    is("3 x 4 =", "12");
    is("2(3 + 4) =", "14");
    is("1,250 * 4 =", "5,000");
    is("5² =", "25");
}

#[test]
fn functions_and_constants() {
    is("sqrt(144) =", "12");
    is("sqrt 144 + 1 =", "13");
    is("sin(pi) =", "0");
    is("sin(30°) =", "0.5");
    is("cos(60 deg) =", "0.5");
    is("log(1000) =", "3");
    is("ln(e) =", "1");
    is("2pi =", "6.28");
    is("max(3, 10, 7) =", "10");
    is("round(2.3456, 2) =", "2.35");
    is("avg(2, 4) =", "3");
}

#[test]
fn percentages_as_they_are_said() {
    is("15% of 800 =", "120");
    is("1200 + 13% =", "1,356");
    is("500 - 20% =", "400");
    is("20% off 500 =", "400");
    is("13% on 500 =", "565");
    is("200 * 10% =", "20");
    is("5% + 3% =", "8%");
    is("100 + 50 * 10% =", "105");
    is("15% of 800 + 20 =", "140");
}

#[test]
fn units_become_others() {
    is("10 km in mi =", "6.21 mi");
    is("5 ft 3 in to cm =", "160.02 cm");
    is("12 in in cm =", "30.48 cm");
    is("100 C to F =", "212 °F");
    is("0 °C in K =", "273.15 K");
    is("2 hr + 30 min =", "2.5 h");
    is("1 gal to l =", "3.79 l");
    is("2 cup in ml =", "473.18 ml");
    is("3 day in hr =", "72 h");
    is("5 kg * 3 =", "15 kg");
    is("10 km / 500 m =", "20");
    is("120 km / 2 hr =", "60 km/h");
    is("16 oz to lb =", "1 lb");
}

#[test]
fn clear_trouble_is_told() {
    is("5 / 0 =", "! Nothing can be divided by zero");
    is("5 kg + 3 m =", "! kg and m do not go together");
    is("5 kg in cm =", "! kg and cm do not go together");
    is("5 kg + 3 =", "! kg and a plain number do not go together");
    is("sqrt(-1) =", "! This has no answer among the real numbers");
}

#[test]
fn what_is_not_finished_is_quiet() {
    for text in [
        "12 + =",
        "=",
        "* 5 =",
        "(3 + 4 =",
        "3 + 4) =",
        "foo * 5 + 2 =",
        "foo - 5 + 3 =",
        "10 % 4 =",
        "nothing here =",
        "5 =",
        "13% =",
        "5 km =",
        "2 + 2",
        "a == b",
        "x => 3 + 4",
        "https://a.b/?q=5",
        "max(3, =",
        "total =",
    ] {
        quiet(text);
    }

    // Deep enough to be no one's sum.
    quiet(&format!("{}1{} + 1 =", "(".repeat(500), ")".repeat(500)));
    // Of these the end is one. Nothing is read deeper than the stack goes.
    is(&format!("{} 1 =", "sqrt ".repeat(5000)), "1");
    quiet(&format!("2{} =", "^2".repeat(5000)));
}

#[test]
fn sums_among_words() {
    is("The shirts cost 240 * 1.13 =", "271.2");
    is("With tax: Rs. 1200 + 13% =", "1,356");
    is("Half of that is 50 / 2 = each", "25");
    is("- 5 + 3 =", "8");
    is("1. 5 + 3 =", "8");
    is("- [ ] 5 + 3 =", "8");
    is("**240 * 2** =", "480");

    let sheet = sheet("2 + 3 = and 4 * 5 =");
    let shown: Vec<&str> = sheet.lines()[0]
        .answers
        .iter()
        .map(|answer| answer.shown.as_str())
        .collect();

    assert_eq!(shown, ["5", "20"]);
}

#[test]
fn names_carry_down() {
    is("rent = 25000\nrent * 12 =", "300,000");
    is(
        "Rent = 25000\nutilities = 3,500\nmonthly total = rent + utilities\nMonthly total =",
        "28,500",
    );
    is("tax_rate = 13%\n1200 + tax_rate =", "1,356");
    is("cost of goods = 500\ncost of goods * 2 =", "1,000");
    is("किराया = ५००\nकिराया * 2 =", "1,000");
    is("let x = 5\nx^2 =", "25");
    is("distance = 12 km\ndistance in mi =", "7.46 mi");
    is("a = 5\nb = a * 2 =", "10");
    // Not up.
    quiet("rent * 2 =\nrent = 5");
}

#[test]
fn a_name_given_again_changes_what_is_below_only() {
    let sheet = sheet("x = 5\nx * 2 =\nx = 7\nx * 2 =\nx = x + 1\nx * 2 =");
    let shown: Vec<&str> = sheet
        .lines()
        .iter()
        .flat_map(|line| &line.answers)
        .map(|answer| answer.shown.as_str())
        .collect();

    assert_eq!(shown, ["10", "14", "16"]);
}

#[test]
fn totals_run_from_the_last_break() {
    is("100\n250\ntotal =", "350");
    is("Rice: 120\nDal: 1,250.50\ntotal =", "1,370.5");
    is("5\n\n100\n200\nsum =", "300");
    is("5\n# Food\n100\n200\nsum =", "300");
    is("rent = 100\nfood = 50 * 2\nsome words\ntotal =", "200");
    is("tax = 13%\n100\ntotal =", "100");
    is("100\ntotal =\n200\ntotal =", "300");
    is("100\n300\naverage =", "200");
    is("100\n300\nall = total\nall * 2 =", "800");
    is("1 km\n500 m\ntotal =", "1.5 km");
    is("1 km\n5 kg\ntotal =", "! km and kg do not go together");
}

#[test]
fn written_answers_are_seen_and_followed() {
    let text = |x: &str| format!("x = {x}\nx * 2 = 10\nx * 3 = 16");
    let mut sheet = sheet(&text("5"));
    let line = &sheet.lines()[1];

    assert!(line.answers[0].agrees);
    assert_eq!(line.answers[0].written, Some(8..10));
    // Written by hand, and wrong: told, not changed.
    assert!(!sheet.lines()[2].answers[0].agrees);

    assert_eq!(
        sheet.update(rows_of(&text("6")), Options::default()),
        [Follow {
            row: 1,
            cell: None,
            range: 8..10,
            text: "12".to_owned(),
        }]
    );
}

#[test]
fn a_rounded_answer_agrees() {
    for text in [
        "10 / 3 = 3.33",
        "10 / 3 = 3",
        "10 km in mi = 6.21 mi",
        "1250 * 4 = 5,000",
    ] {
        assert!(sheet(text).lines()[0].answers[0].agrees, "{text}");
    }

    assert!(!sheet("10 / 3 = 3.34").lines()[0].answers[0].agrees);
    // It goes on: no answer.
    assert!(sheet("5 + 3 = 8 + 2").lines()[0].answers.is_empty());
}

#[test]
fn only_what_changed_is_worked_out_again() {
    let text = |a: &str, b: &str| {
        format!(
            "a = {a}\nb = {b}\na * 2 =\nb * 2 =\nplain words\nc = a + 1\nc * 3 =\nb = 1\nb * 5 ="
        )
    };
    let mut sheet = sheet(&text("1", "2"));

    assert_eq!(sheet.worked, 9);
    sheet.worked = 0;
    sheet.update(rows_of(&text("1", "2")), Options::default());
    assert_eq!(sheet.worked, 0);

    // `b`, `b * 2`, and where it is given again: not what comes after that.
    sheet.update(rows_of(&text("1", "3")), Options::default());
    assert_eq!(sheet.worked, 3);

    // `a`, `a * 2`, `c`, `c * 3`.
    sheet.worked = 0;
    sheet.update(rows_of(&text("4", "3")), Options::default());
    assert_eq!(sheet.worked, 4);
    assert_eq!(sheet.lines()[6].answers[0].shown, "15");
}

/// However a note came to be, it has the answers it would have if it were read anew.
#[test]
fn changes_come_to_the_same_as_reading_anew() {
    let lines = [
        "a = 2",
        "b = a * 3",
        "a * b =",
        "total =",
        "",
        "a = b",
        "12",
        "b + 13% =",
        "a = zz",
        "words",
        "a b = 4",
        "a b + a =",
        "sum * 2 =",
        "# x",
        "b = total",
    ];
    let mut note: Vec<&str> = lines.to_vec();
    let mut kept = Sheet::default();
    let mut seed = 7_u32;
    let mut next = |below: usize| {
        seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
        (seed >> 16) as usize % below
    };

    for _ in 0..600 {
        let at = next(note.len());

        match next(3) {
            0 if note.len() > 4 => {
                note.remove(at);
            }
            1 => note.insert(at, lines[next(lines.len())]),
            _ => note[at] = lines[next(lines.len())],
        }

        let text = note.join("\n");

        kept.update(rows_of(&text), Options::default());
        assert_eq!(kept.lines(), sheet(&text).lines(), "{text}");
    }
}

#[test]
fn a_name_leads_to_where_it_is_used() {
    let sheet = sheet("rent = 5\nrent * 2 =\nwords\nrent + 1 =\nrent = 6\nrent =");

    assert_eq!(sheet.linked(0, 1), [(0, 0..4), (1, 0..4), (3, 0..4)]);
    assert_eq!(sheet.linked(3, 2), sheet.linked(0, 1));
    assert_eq!(sheet.linked(5, 2), [(4, 0..4), (5, 0..4)]);
    assert!(sheet.linked(2, 2).is_empty());
}

#[test]
fn code_is_left_alone() {
    let sheet = sheet("```\n2 + 2 =\n```\n2 + 2 =");

    assert!(sheet.lines()[1].answers.is_empty());
    assert_eq!(sheet.lines()[3].answers[0].shown, "4");
}

fn table(before: &str, rows: &[&[&str]]) -> Vec<(Place, String)> {
    let mut sheet = Sheet::default();
    let rows = rows
        .iter()
        .map(|row| row.iter().map(|cell| (*cell).to_owned()).collect())
        .collect();
    let mut all = rows_of(before);

    all.push(Row::Table(rows, true));
    sheet.update(all, Options::default());

    sheet
        .lines()
        .last()
        .map(|line| line.cells.clone())
        .unwrap_or_default()
        .into_iter()
        .map(|(place, cell)| {
            let shown = match cell {
                Cell::Stands(Ok(text)) => text,
                Cell::Stands(Err(trouble)) => format!("! {trouble}"),
                Cell::Among(answers) => answers[0].shown.clone(),
            };

            (place, shown)
        })
        .collect()
}

#[test]
fn sums_in_a_table() {
    let cells = table(
        "tax = 13%",
        &[
            &["Thing", "Price", "Qty", "Total"],
            &["Rice", "Rs. 120", "2", "=Price * Qty"],
            &["Dal", "250", "3", "=B3*C3"],
            &["Oil", "", "1", "=price * qty"],
            &["Sum", "=sum", "=sum(C2:C4)", "=SUM(above)"],
            &["Tax", "2 + 3 =", "=max(left)", "=D5 + tax"],
        ],
    );

    assert_eq!(
        cells,
        [
            ((1, 3), "240".to_owned()),
            ((2, 3), "750".to_owned()),
            ((3, 3), "0".to_owned()),
            ((4, 1), "370".to_owned()),
            ((4, 2), "6".to_owned()),
            ((4, 3), "990".to_owned()),
            ((5, 1), "5".to_owned()),
            ((5, 2), "5".to_owned()),
            ((5, 3), "1,118.7".to_owned()),
        ]
    );
}

#[test]
fn a_column_by_its_name_leaves_the_cell_itself_out() {
    let cells = table(
        "",
        &[
            &["Price"],
            &["10"],
            &["20"],
            &["2024-05-12"],
            &["=sum(Price)"],
            &["=average"],
        ],
    );

    // The average is in the column too, and needs the sum: a circle, told and not endless.
    assert_eq!(cells[0].1, "! This cell needs its own answer");

    let cells = table(
        "",
        &[
            &["Price"],
            &["10"],
            &["20"],
            &["2024-05-12"],
            &["=sum(Price)"],
        ],
    );

    assert_eq!(cells, [((4, 0), "30".to_owned())]);
}

#[test]
fn trouble_in_a_table_is_told() {
    let cells = table(
        "",
        &[
            &["A", "B"],
            &["=B2", "=A2"],
            &["=B9", "words"],
            &["=B3 + 1", "=B2 +"],
            &["=1/0", "=sum(A5)"],
        ],
    );
    let told: Vec<&str> = cells.iter().map(|(_, shown)| shown.as_str()).collect();

    assert_eq!(told[0], "! This cell needs its own answer");
    assert_eq!(told[2], "! There is no cell B9");
    assert_eq!(told[3], "! B3 is not a number");
    // `=B2 +` is not finished: quiet.
    assert_eq!(told[4], "! Nothing can be divided by zero");
    assert_eq!(told[5], "! Nothing can be divided by zero");
    assert_eq!(told.len(), 6);
}

#[test]
fn an_answer_waits_while_its_name_is_empty() {
    let note = |rent: &str, tax: &str| {
        rows_of(&format!(
            "rent = {rent}\n13% of rent = {tax}\nwords\nrent * 2 = 50000"
        ))
    };
    let mut sheet = Sheet::default();

    sheet.update(note("25000", "3250"), Options::default());
    assert!(
        sheet
            .update(note("", "3250"), Options::default())
            .is_empty()
    );
    assert!(
        sheet
            .update(note("", "3250"), Options::default())
            .is_empty()
    );

    let follows = sheet.update(note("3", "3250"), Options::default());
    let texts: Vec<_> = follows.iter().map(|follow| follow.text.as_str()).collect();

    assert_eq!(texts, ["0.39", "6"]);

    // One that was never right stays as it is written.
    let mut sheet = Sheet::default();

    sheet.update(note("25000", "11"), Options::default());
    sheet.update(note("", "11"), Options::default());
    assert_eq!(sheet.update(note("3", "11"), Options::default()).len(), 1);
}

#[test]
fn names_are_known_before_they_have_a_value() {
    let text = "Monthly rent = 500\nc = b * 2\nc * 2 =\nc =\nlet x = 1\nplan";

    assert_eq!(names_given(text), ["monthly rent", "c", "x"]);
}

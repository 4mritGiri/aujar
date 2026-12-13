use super::*;

#[test]
fn months_go_round_into_the_next_and_last_year() {
    let mut jump = Jump::from_bs((2083, 12, 1));

    jump.step(Field::Month, 1);
    assert_eq!((jump.year, jump.month), (2084, 1));

    jump.step(Field::Month, -1);
    assert_eq!((jump.year, jump.month), (2083, 12));
}

#[test]
fn the_day_stays_within_its_month() {
    // Mangsir 2083 has 29 days.
    let mut jump = Jump::from_bs((2083, 8, 29));

    jump.step(Field::Day, 1);
    assert_eq!(jump.day, 1);

    jump.step(Field::Day, -1);
    assert_eq!(jump.day, 29);

    // Jestha 2083 has 31: its 31st becomes Mangsir's 29th.
    let mut jump = Jump::from_bs((2083, 2, 31));
    jump.month = 8;
    jump.step(Field::Year, 0);
    assert_eq!(jump.day, 29);
}

#[test]
fn years_stay_within_the_tables() {
    let mut jump = Jump::from_bs((2099, 1, 1));

    jump.step(Field::Year, 50);
    assert_eq!(jump.year, 2100);
}

#[test]
fn switching_keeps_the_same_day() {
    let mut jump = Jump::from_bs((2083, 8, 27));

    jump.switch(true);
    assert_eq!(
        (jump.ad, jump.year, jump.month, jump.day),
        (true, 2026, 12, 13)
    );
    assert_eq!(jump.shown(), ["2026", "Dec", "13"]);
    assert_eq!(jump.target(), Some((2083, 8, 27)));

    jump.switch(false);
    assert_eq!((jump.year, jump.month, jump.day), (2083, 8, 27));
    assert_eq!(jump.shown(), ["२०८३", "मंसिर", "२७"]);
}

#[test]
fn an_ad_february_has_its_own_length() {
    let mut jump = Jump {
        ad: true,
        year: 2028,
        month: 1,
        day: 31,
    };

    jump.step(Field::Month, 1);
    assert_eq!((jump.month, jump.day), (2, 29));
}

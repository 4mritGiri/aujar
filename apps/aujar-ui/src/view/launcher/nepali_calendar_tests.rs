use super::*;

#[test]
fn a_bs_date_is_read_as_numbers() {
    assert_eq!(parse_bs("2083-08-27"), Some((2083, 8, 27)));
    assert_eq!(parse_bs("2083-08"), None);
    assert_eq!(parse_bs("2083-08-27-1"), None);
    assert_eq!(parse_bs("today"), None);
}

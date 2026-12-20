use super::*;

fn hit(kind: &str, id: &str) -> SearchHit {
    SearchHit {
        id: id.to_owned(),
        title: "x".to_owned(),
        subtitle: None,
        kind: kind.to_owned(),
        score: 0,
        icon: None,
        detail: None,
        weather: None,
        quote: None,
    }
}

#[test]
fn only_file_and_folder_results_have_a_path() {
    assert_eq!(
        file_path(&hit("folder", "files:open:/home/u/Docs")),
        Some(PathBuf::from("/home/u/Docs"))
    );
    assert_eq!(
        file_path(&hit("file", "files:open:/home/u/a.pdf")),
        Some(PathBuf::from("/home/u/a.pdf"))
    );
    assert_eq!(file_path(&hit("clip", "clip:0")), None);
    assert_eq!(file_path(&hit("application", "apps:x.desktop")), None);
}

#[test]
fn going_up_stops_at_the_roots() {
    let roots = [PathBuf::from("/home/u"), PathBuf::from("/data/shared")];

    assert_eq!(
        parent_within(Path::new("/home/u/Docs/Work"), &roots),
        Some(PathBuf::from("/home/u/Docs"))
    );
    assert_eq!(
        parent_within(Path::new("/home/u/Docs"), &roots),
        Some(PathBuf::from("/home/u"))
    );
    // A root itself has nowhere to go; nor does a sibling-looking folder.
    assert_eq!(parent_within(Path::new("/home/u"), &roots), None);
    assert_eq!(parent_within(Path::new("/home/u2/x"), &roots), None);
    assert_eq!(parent_within(Path::new("/"), &roots), None);
}

#[test]
fn roots_expand_home_and_skip_relative_ones() {
    if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
        assert_eq!(expand("~"), Some(home.clone()));
        assert_eq!(expand("~/Documents"), Some(home.join("Documents")));
    }

    // What counts as absolute is per platform: `/data` is only rooted on Windows, not absolute.
    let absolute = if cfg!(windows) { r"C:\data" } else { "/data" };
    assert_eq!(expand(absolute), Some(PathBuf::from(absolute)));
    assert_eq!(expand("relative"), None);
    assert_eq!(expand("~other"), None);
}

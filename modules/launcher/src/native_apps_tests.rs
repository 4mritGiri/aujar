use super::*;

#[test]
fn start_menu_shortcuts_become_applications() {
    let base = Path::new("/menu");
    let entry = shortcut_entry(Path::new("/menu/Accessories/Paint.lnk"), base).unwrap();

    assert_eq!(entry.name, "Paint");
    assert_eq!(entry.id, "Accessories-Paint.lnk");
    assert_eq!(entry.group(), "Utilities");
    assert_eq!(entry.comment.as_deref(), Some("Accessories"));
    assert_eq!(
        entry.target.as_deref(),
        Some(Path::new("/menu/Accessories/Paint.lnk"))
    );
    assert!(is_native_icon(entry.icon.as_deref().unwrap()));

    // At the top of the menu: no folder, no group.
    let top = shortcut_entry(Path::new("/menu/Firefox.lnk"), base).unwrap();

    assert_eq!(top.group(), "Other");
    assert_eq!(top.comment, None);
}

#[test]
fn uninstallers_help_links_and_startup_items_are_left_out() {
    let base = Path::new("/menu");

    for skipped in [
        "/menu/7-Zip/Uninstall 7-Zip.lnk",
        "/menu/Git/Git Release Notes.lnk",
        "/menu/Python 3.12/Python 3.12 Manuals.lnk",
        "/menu/App/App Website.url",
        "/menu/Startup/OneDrive.lnk",
        "/menu/App/README.lnk",
    ] {
        assert!(
            shortcut_entry(Path::new(skipped), base).is_none(),
            "{skipped}"
        );
    }

    assert!(shortcut_entry(Path::new("/menu/Git/Git Bash.lnk"), base).is_some());
}

#[test]
fn only_shortcuts_and_bundles_are_recognised() {
    assert!(is_shortcut(Path::new("a/Word.lnk")));
    assert!(is_shortcut(Path::new("a/Site.URL")));
    assert!(is_shortcut(Path::new("a/Tool.appref-ms")));
    assert!(!is_shortcut(Path::new("a/firefox.desktop")));
    assert!(is_bundle(Path::new("/Applications/Safari.app")));
    assert!(!is_bundle(Path::new("/Applications/notes.txt")));
}

#[test]
fn bundles_read_their_category_and_icon() {
    let dir = tempfile::tempdir().unwrap();
    let bundle = dir.path().join("Code.app");

    std::fs::create_dir_all(bundle.join("Contents/Resources")).unwrap();
    std::fs::write(
        bundle.join("Contents/Info.plist"),
        r#"<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
  <key>CFBundleIconFile</key>
  <string>Code</string>
  <key>LSApplicationCategoryType</key>
  <string>public.app-category.developer-tools</string>
</dict></plist>"#,
    )
    .unwrap();

    let entry = bundle_entry(&bundle, dir.path()).unwrap();

    assert_eq!(entry.name, "Code");
    assert_eq!(entry.id, "Code.app");
    assert_eq!(entry.group(), "Development");
    assert_eq!(
        entry.icon.as_deref().map(PathBuf::from),
        Some(bundle.join("Contents").join("Resources").join("Code.icns"))
    );
    assert_eq!(launch_command(&bundle).0, "open");

    // No Info.plist: still an application, without a category or icon.
    let bare = dir.path().join("Bare.app");

    std::fs::create_dir_all(&bare).unwrap();

    let entry = bundle_entry(&bare, dir.path()).unwrap();

    assert_eq!(entry.group(), "Other");
    assert_eq!(entry.icon, None);
}

#[test]
fn property_lists_give_their_strings() {
    let plist = "<key>A</key>\n  <string>Tom &amp; Jerry</string><key>B</key><true/>";

    assert_eq!(plist_string(plist, "A").as_deref(), Some("Tom & Jerry"));
    assert_eq!(plist_string(plist, "B"), None);
    assert_eq!(plist_string(plist, "C"), None);
}

#[test]
fn app_store_categories_map_to_groups() {
    assert_eq!(
        app_store_category("public.app-category.puzzle-games"),
        Some("Game")
    );
    assert_eq!(
        app_store_category("public.app-category.music"),
        Some("AudioVideo")
    );
    assert_eq!(app_store_category("public.app-category.weather"), None);
    assert_eq!(app_store_category("com.example"), None);
}

#[test]
fn shortcuts_open_through_explorer() {
    let (program, args) = launch_command(Path::new(r"C:\Menu\Paint.lnk"));

    assert_eq!(program, "explorer.exe");
    assert_eq!(args, [r"C:\Menu\Paint.lnk"]);
}

#[test]
fn the_icon_cache_name_is_stable() {
    assert_eq!(icon_png("a.lnk"), icon_png("a.lnk"));
    assert_ne!(icon_png("a.lnk"), icon_png("b.lnk"));
    assert!(icon_png("a.lnk").to_string_lossy().ends_with(".png"));
}

#[test]
fn the_apps_provider_finds_bundles_and_shortcuts() {
    use crate::model::Provider;

    let dir = tempfile::tempdir().unwrap();

    std::fs::create_dir_all(dir.path().join("Calculator.app/Contents")).unwrap();
    std::fs::create_dir_all(dir.path().join("Tools")).unwrap();
    std::fs::write(dir.path().join("Tools/Paint.lnk"), b"").unwrap();
    std::fs::write(dir.path().join("Tools/Uninstall Paint.lnk"), b"").unwrap();

    let provider = crate::apps::AppsProvider::from_dirs(&[dir.path().to_path_buf()]);

    assert_eq!(provider.len(), 2);

    let hits = provider.search("calc");

    assert_eq!(hits[0].title, "Calculator");

    let spec = provider.resolve(&hits[0].id).unwrap().unwrap();

    assert_eq!(spec.program, "open");
    assert_eq!(spec.args[0], "-a");

    let paint = provider.search("paint");

    assert_eq!(paint.len(), 1);
    assert_eq!(
        provider.resolve(&paint[0].id).unwrap().unwrap().program,
        "explorer.exe"
    );
}

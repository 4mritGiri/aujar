use super::*;

const GLOBS: &str = "\
# comment
50:application/pdf:*.pdf
50:text/x-rust:*.rs
50:text/x-makefile:makefile
60:application/x-compressed-tar:*.tar.gz
50:application/gzip:*.gz
50:text/x-c++src:*.C:cs
";

#[test]
fn types_come_from_the_name() {
    let mime = |name: &str| glob_match(name, GLOBS).map(|(_, _, mime)| mime);

    assert_eq!(mime("Report.PDF").as_deref(), Some("application/pdf"));
    assert_eq!(mime("main.rs").as_deref(), Some("text/x-rust"));
    // Literal names, and the longer pattern (higher weight) for double extensions.
    assert_eq!(mime("Makefile").as_deref(), Some("text/x-makefile"));
    assert_eq!(
        mime("backup.tar.gz").as_deref(),
        Some("application/x-compressed-tar")
    );
    assert_eq!(mime("data.gz").as_deref(), Some("application/gzip"));
    // `cs` lines only match the exact case; a bare extension is not a match.
    assert_eq!(mime("a.C").as_deref(), Some("text/x-c++src"));
    assert_eq!(mime("a.c"), None);
    assert_eq!(mime(".pdf"), None);
    assert_eq!(mime("notes"), None);
}

#[test]
fn related_types_follow_aliases_and_parents() {
    let aliases = "application/x-pdf application/pdf\n";
    let subclasses = "application/x-shellscript text/plain\ntext/x-rust text/plain\n";

    assert_eq!(
        related_types_from("application/x-pdf", aliases, subclasses),
        ["application/pdf", "application/x-pdf"]
    );
    assert_eq!(
        related_types_from("application/x-shellscript", aliases, subclasses),
        ["application/x-shellscript", "text/plain"]
    );
    // Any text type falls back to plain text.
    assert_eq!(
        related_types_from("text/markdown", "", ""),
        ["text/markdown", "text/plain"]
    );
}

fn entry(id: &str, name: &str, mimes: &[&str], no_display: bool) -> (String, Entry) {
    (
        id.to_owned(),
        Entry {
            id: id.to_owned(),
            name: name.to_owned(),
            exec: format!("{name} %f"),
            icon: None,
            mime_types: mimes.iter().map(|mime| (*mime).to_owned()).collect(),
            no_display,
            file: PathBuf::from(format!("/usr/share/applications/{id}")),
        },
    )
}

#[test]
fn the_default_comes_first_then_added_then_declared() {
    let entries: HashMap<String, Entry> = [
        entry(
            "evince.desktop",
            "Document Viewer",
            &["application/pdf"],
            false,
        ),
        entry("okular.desktop", "Okular", &["application/pdf"], false),
        entry("gimp.desktop", "GIMP", &["image/png"], false),
        entry("editor.desktop", "Text Editor", &["text/plain"], false),
        entry("hidden.desktop", "Previewer", &["application/pdf"], true),
        entry("browser.desktop", "Browser", &["application/pdf"], false),
    ]
    .into_iter()
    .collect();

    let lists = vec![
        // The user's own file wins.
        parse_mimeapps(
            "[Default Applications]\napplication/pdf=gone.desktop;okular.desktop;\n\
             [Added Associations]\napplication/pdf=gimp.desktop;\n\
             [Removed Associations]\napplication/pdf=browser.desktop;\n",
        ),
        parse_mimeapps("[Default Applications]\napplication/pdf=evince.desktop\n"),
    ];
    let types = ["application/pdf".to_owned()];
    let apps = rank_apps(&types, &entries, &lists);
    let names: Vec<&str> = apps.iter().map(|app| app.name.as_str()).collect();

    // A default that is not installed is skipped; NoDisplay and removed ones are left out.
    assert_eq!(names, ["Okular", "GIMP", "Document Viewer"]);
    assert!(apps[0].default);
    assert!(!apps[1].default);

    // A broader type comes after the specific one.
    let types = ["text/x-rust".to_owned(), "text/plain".to_owned()];
    let apps = rank_apps(&types, &entries, &[]);

    assert_eq!(apps.len(), 1);
    assert_eq!(apps[0].name, "Text Editor");
    assert!(!apps[0].default);
}

#[test]
fn desktop_files_that_cannot_open_a_window_are_skipped() {
    let file = Path::new("/usr/share/applications/x.desktop");
    let parse = |content: &str| parse_entry("x.desktop", file, content);

    let viewer = parse(
        "[Desktop Entry]\nType=Application\nName=Viewer\nExec=viewer %U\n\
         MimeType=image/png;image/jpeg;\n[Desktop Action new]\nName=Other\nExec=other\n",
    )
    .unwrap();

    assert_eq!(viewer.name, "Viewer");
    assert_eq!(viewer.exec, "viewer %U");
    assert_eq!(viewer.mime_types, ["image/png", "image/jpeg"]);

    assert!(parse("[Desktop Entry]\nType=Application\nName=V\nExec=v\nTerminal=true\n").is_none());
    assert!(parse("[Desktop Entry]\nType=Application\nName=V\nExec=v\nHidden=true\n").is_none());
    assert!(parse("[Desktop Entry]\nType=Link\nName=V\nExec=v\n").is_none());
    assert!(
        parse("[Desktop Entry]\nType=Application\nName=V\nExec=v\nTryExec=/definitely/not/here\n")
            .is_none()
    );
}

#[test]
fn exec_lines_get_the_file() {
    let file = Path::new("/home/u/My Docs/a&b.pdf");
    let desktop = Path::new("/usr/share/applications/viewer.desktop");
    let args = |exec: &str| exec_args(exec, file, "Viewer", Some("viewer-icon"), desktop);

    assert_eq!(args("viewer %f"), ["viewer", "/home/u/My Docs/a&b.pdf"]);
    assert_eq!(
        args("viewer --new %U"),
        ["viewer", "--new", "file:///home/u/My%20Docs/a%26b.pdf"]
    );
    // No file code: the path is added at the end.
    assert_eq!(args("viewer"), ["viewer", "/home/u/My Docs/a&b.pdf"]);
    // Quotes, `%%`, `%i`, `%c`, and codes that are dropped.
    assert_eq!(
        args("\"/opt/My App/run\" %i --title=%c --pct=100%% %d %F"),
        [
            "/opt/My App/run",
            "--icon",
            "viewer-icon",
            "--title=Viewer",
            "--pct=100%",
            "/home/u/My Docs/a&b.pdf",
        ]
    );
    // Flatpak's forwarding markers pass through untouched.
    assert_eq!(
        args("/usr/bin/flatpak run --file-forwarding org.x.App @@u %u @@"),
        [
            "/usr/bin/flatpak",
            "run",
            "--file-forwarding",
            "org.x.App",
            "@@u",
            "file:///home/u/My%20Docs/a%26b.pdf",
            "@@",
        ]
    );
}

#[test]
fn text_files_without_a_known_name_are_plain_text() {
    let dir = std::env::temp_dir().join(format!("aujar-open-with-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();

    let text = dir.join("NOTES");
    let binary = dir.join("blob");
    fs::write(&text, "hello\nworld\n").unwrap();
    fs::write(&binary, [0u8, 1, 2, 3]).unwrap();

    assert_eq!(mime_type(&text, &[]).as_deref(), Some("text/plain"));
    assert_eq!(mime_type(&binary, &[]), None);
    assert_eq!(mime_type(&dir, &[]).as_deref(), Some("inode/directory"));

    fs::remove_dir_all(dir).unwrap();
}

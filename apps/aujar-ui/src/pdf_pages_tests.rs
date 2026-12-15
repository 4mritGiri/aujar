use super::*;

/// A fresh, empty folder for one test (removed when dropped).
struct TempDir(PathBuf);

impl TempDir {
    fn new(label: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "aujar-pdf-pages-{label}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |since| since.as_nanos())
        ));

        fs::create_dir_all(&path).expect("temp dir");
        Self(path)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn page_numbers_come_from_pdftoppm_names() {
    assert_eq!(page_number("page-1.png"), Some(1));
    assert_eq!(page_number("page-07.png"), Some(7));
    assert_eq!(page_number("page-120.png"), Some(120));
    assert_eq!(page_number("document.pdf"), None);
    assert_eq!(page_number("page-x.png"), None);
}

#[test]
fn drawn_pages_are_in_order_and_stop_at_a_gap() {
    let dir = TempDir::new("pages");

    for name in [
        "page-02.png",
        "page-01.png",
        "page-03.png",
        "page-05.png",
        "document.pdf",
    ] {
        fs::write(dir.path().join(name), b"x").expect("file");
    }

    let names: Vec<String> = drawn_pages(dir.path())
        .iter()
        .map(|path| {
            path.file_name()
                .expect("name")
                .to_string_lossy()
                .into_owned()
        })
        .collect();

    assert_eq!(names, ["page-01.png", "page-02.png", "page-03.png"]);
    assert!(drawn_pages(&dir.path().join("missing")).is_empty());
}

#[test]
fn the_page_count_is_read_from_pdfinfo() {
    let info =
        "Title:          AGM Minutes\nProducer:       x\nPages:          12\nEncrypted:      no\n";

    assert_eq!(parse_page_count(info), Some(12));
    assert_eq!(parse_page_count("Title: x\n"), None);
}

#[test]
fn a_file_gets_a_new_folder_when_it_changes() {
    let dir = TempDir::new("folder");
    let pdf = dir.path().join("a.pdf");

    fs::write(&pdf, b"%PDF-1.7").expect("file");

    let first = file_folder(&pdf);

    assert_eq!(first, file_folder(&pdf));
    assert_ne!(first, file_folder(&dir.path().join("b.pdf")));
    assert!(first.starts_with(cache_dir().join("file-pages")));

    let later = std::time::SystemTime::now() + std::time::Duration::from_secs(120);
    fs::File::options()
        .write(true)
        .open(&pdf)
        .and_then(|file| file.set_modified(later))
        .expect("touch");

    assert_ne!(first, file_folder(&pdf));
}

/// Give a folder a modification time. Windows opens a folder only with backup semantics, and
/// changing its times needs write access.
fn set_folder_modified(folder: &Path, time: std::time::SystemTime) {
    let mut options = fs::OpenOptions::new();

    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;

        const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;

        options.write(true).custom_flags(FILE_FLAG_BACKUP_SEMANTICS);
    }

    #[cfg(not(windows))]
    options.read(true);

    options
        .open(folder)
        .and_then(|file| file.set_modified(time))
        .expect("touch");
}

#[test]
fn only_the_newest_folders_are_kept() {
    let dir = TempDir::new("prune");
    let base = std::time::SystemTime::now() - std::time::Duration::from_secs(1000);

    for (index, name) in ["old", "middle", "new"].into_iter().enumerate() {
        let folder = dir.path().join(name);

        fs::create_dir_all(&folder).expect("folder");
        set_folder_modified(
            &folder,
            base + std::time::Duration::from_secs(index as u64 * 100),
        );
    }

    fs::write(dir.path().join("loose.png"), b"x").expect("file");

    prune(dir.path(), 2);

    assert!(!dir.path().join("old").exists());
    assert!(dir.path().join("middle").is_dir());
    assert!(dir.path().join("new").is_dir());
    assert!(
        dir.path().join("loose.png").is_file(),
        "only folders are pruned"
    );

    prune(&dir.path().join("missing"), 1);
}

#[test]
fn extracted_text_is_tidied_and_scans_have_none() {
    assert_eq!(
        tidy_text("Title   \n\n\n\nBody line\u{c}Page two\n\n"),
        "Title\n\nBody line\nPage two"
    );
    assert_eq!(tidy_text("\n\n  \n"), "");

    assert!(has_words("Annual General Meeting notice"));
    assert!(!has_words(" . , ' \n 1 2 "));
}

/// Draws a real PDF: `AUJAR_TEST_PDF=/path/doc.pdf cargo test -p aujar-ui -- --ignored`.
#[test]
#[ignore = "needs poppler and a PDF"]
fn a_real_file_is_drawn_and_read() {
    let Ok(path) = std::env::var("AUJAR_TEST_PDF") else {
        return;
    };
    let pdf = PathBuf::from(path);

    let started = std::time::Instant::now();
    let rendered = for_file(&pdf, 3).expect("pages");

    assert!(!rendered.pages.is_empty() && rendered.pages.len() <= 3);
    println!(
        "{} pages of {:?} in {:?}; text layer: {:?} characters",
        rendered.pages.len(),
        rendered.total,
        started.elapsed(),
        text_layer(&pdf).map(|text| text.chars().count())
    );
}

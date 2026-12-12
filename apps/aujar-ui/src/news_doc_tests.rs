use super::*;

/// A fresh, empty folder for one test (removed when dropped).
struct TempDir(PathBuf);

impl TempDir {
    fn new(label: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "aujar-news-doc-{label}-{}-{:?}",
            std::process::id(),
            std::time::Instant::now()
        ));

        std::fs::create_dir_all(&path).expect("temp dir");
        Self(path)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn only_harmless_nepse_links_are_fetched() {
    assert!(allowed(
        "https://nepalstock.com.np/api/nots/application/fetchFiles?encryptedId=de94589c4d72"
    ));

    for bad in [
        "http://nepalstock.com.np/a.pdf",
        "https://nepalstock.com.np.evil.example/a.pdf",
        "https://evil.example/https://nepalstock.com.np/",
        "https://nepalstock.com.np/a b.pdf",
        "https://nepalstock.com.np/a\".pdf",
        "https://nepalstock.com.np/a\n.pdf",
        "file:///etc/passwd",
    ] {
        assert!(!allowed(bad), "{bad}");
    }

    assert_eq!(
        pages("https://evil.example/a.pdf", 1),
        Err("This document is not on NEPSE's site.".to_owned())
    );
}

#[test]
fn each_link_has_its_own_cache_folder() {
    let a = folder_for("https://nepalstock.com.np/a");
    let b = folder_for("https://nepalstock.com.np/b");

    assert_ne!(a, b);
    assert_eq!(a, folder_for("https://nepalstock.com.np/a"));
    assert!(a.starts_with(cache_dir().join("nepse-docs")));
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
        std::fs::write(dir.path().join(name), b"x").expect("file");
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
fn only_real_pdfs_are_kept() {
    let dir = TempDir::new("pdf");
    let pdf = dir.path().join("a.pdf");
    let html = dir.path().join("b.pdf");

    std::fs::write(&pdf, b"%PDF-1.7\n...").expect("file");
    std::fs::write(&html, b"<html>error</html>").expect("file");

    assert!(is_pdf(&pdf));
    assert!(!is_pdf(&html));
    assert!(!is_pdf(&dir.path().join("missing.pdf")));
}

/// Fetches and draws a real document: `AUJAR_TEST_NEPSE_DOC=<link> cargo test -- --ignored`.
#[test]
#[ignore = "needs the network and poppler"]
fn a_real_document_is_fetched_and_drawn() {
    let Ok(link) = std::env::var("AUJAR_TEST_NEPSE_DOC") else {
        return;
    };

    let first = pages(&link, 2).expect("pages");
    assert!(!first.pages.is_empty() && first.pages.len() <= 2);
    assert!(first.pages.iter().all(|page| page.is_file()));

    // Asking again uses the cache; asking for more draws more.
    let more = pages(&link, 4).expect("more pages");
    assert!(more.pages.len() >= first.pages.len());
    println!("{} pages drawn of {:?}", more.pages.len(), more.total);
}

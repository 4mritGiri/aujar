use super::*;

/// A fresh, empty folder for one test (removed when dropped).
struct TempDir(PathBuf);

impl TempDir {
    fn new(label: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "aujar-news-doc-{label}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |since| since.as_nanos())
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

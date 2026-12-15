use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

use super::*;

const MB: u64 = 1024 * 1024;

fn name(text: &str) -> MachineName {
    MachineName::new(text).expect("machine name")
}

fn temp(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "aujar-paste-{label}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |since| since.as_nanos())
    ));

    std::fs::create_dir_all(&dir).expect("temp dir");
    dir
}

fn strings(items: &[&str]) -> Vec<String> {
    items.iter().map(|item| (*item).to_owned()).collect()
}

#[test]
fn relative_paths_cannot_leave_the_batch_folder() {
    assert_eq!(
        relative_path("photos/2024/a.jpg").expect("plain path"),
        PathBuf::from("photos").join("2024").join("a.jpg")
    );

    for bad in [
        "",
        "/etc/passwd",
        "../x",
        "a/../../x",
        "a/./b",
        "a//b",
        "a/",
        "C:\\x",
        "c:x",
        "a\\b",
        "a/b\u{0}",
        "line\nbreak",
    ] {
        assert!(relative_path(bad).is_err(), "accepted `{bad:?}`");
    }

    let deep = vec!["d"; MAX_DEPTH + 1].join("/");
    assert!(relative_path(&deep).is_err());
    assert!(relative_path(&"x".repeat(MAX_PATH_BYTES + 1)).is_err());
}

#[test]
fn a_plan_walks_folders_and_skips_links() {
    let root = temp("plan");
    let folder = root.join("project");

    std::fs::create_dir_all(folder.join("src")).expect("dirs");
    std::fs::create_dir_all(folder.join("empty")).expect("empty dir");
    std::fs::write(folder.join("src").join("main.rs"), b"fn main() {}").expect("file");
    std::fs::write(root.join("notes.txt"), b"hello").expect("file");

    #[cfg(unix)]
    std::os::unix::fs::symlink("/etc/passwd", folder.join("link")).expect("symlink");

    let plan = plan(&[folder.clone(), root.join("notes.txt")], 100 * MB).expect("plan");

    assert_eq!(plan.roots, strings(&["project", "notes.txt"]));
    assert_eq!(plan.empty_dirs, strings(&["project/empty"]));
    assert_eq!(
        plan.files
            .iter()
            .map(|file| file.path.as_str())
            .collect::<Vec<_>>(),
        ["project/src/main.rs", "notes.txt"]
    );
    assert_eq!(plan.bytes, 12 + 5);

    #[cfg(unix)]
    assert!(
        plan.skipped
            .iter()
            .any(|why| why.starts_with("project/link"))
    );

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_plan_names_same_named_items_apart_and_drops_oversized_files() {
    let root = temp("names");

    std::fs::create_dir_all(root.join("a")).expect("dir");
    std::fs::create_dir_all(root.join("b")).expect("dir");
    std::fs::write(root.join("a").join("report.pdf"), b"one").expect("file");
    std::fs::write(root.join("b").join("report.pdf"), b"two").expect("file");
    std::fs::write(root.join("big.bin"), vec![0_u8; 2048]).expect("file");

    let plan = plan(
        &[
            root.join("a").join("report.pdf"),
            root.join("b").join("report.pdf"),
            root.join("big.bin"),
        ],
        1024,
    )
    .expect("plan");

    assert_eq!(plan.roots, strings(&["report.pdf", "report (1).pdf"]));
    assert!(plan.skipped.iter().any(|why| why.starts_with("big.bin")));

    // Nothing usable at all is an error, with the reason.
    let error = super::plan(&[root.join("big.bin")], 1024).expect_err("nothing to send");
    assert!(error.to_string().contains("nothing to send"));

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn batch_folders_are_named_after_the_machine_and_time() {
    assert_eq!(
        batch_folder_name("yaman-Latitude-5480", 1_700_000_000),
        "Clipboard from yaman-Latitude-5480 2023-11-14 221320"
    );
    assert_eq!(
        batch_folder_name("../evil/", 0),
        "Clipboard from ..evil 1970-01-01 000000"
    );
}

#[test]
fn a_batch_places_files_and_completes_with_its_roots() {
    let receive = temp("batch");
    let laptop = name("laptop");
    let roots = strings(&["project", "notes.txt"]);
    let empty = strings(&["project/empty"]);
    let announced = Announcement {
        batch: 7,
        roots: &roots,
        empty_dirs: &empty,
        files: 2,
        bytes: 17,
    };
    let mut batches = Batches::default();
    let dir = batches
        .begin(
            &laptop,
            &announced,
            &receive,
            (Instant::now(), 1_700_000_000),
        )
        .expect("begin");

    assert!(dir.join("project").join("empty").is_dir());

    let (folder, file) = batches
        .place(&laptop, 7, "project/src/main.rs")
        .expect("place");
    assert_eq!(folder, dir.join("project").join("src"));
    assert_eq!(file, "main.rs");
    assert!(folder.is_dir());

    // Paths outside the announced items, or for another batch, are refused.
    assert!(batches.place(&laptop, 7, "other/x").is_err());
    assert!(batches.place(&laptop, 8, "notes.txt").is_err());
    assert!(batches.place(&name("desk"), 7, "notes.txt").is_err());

    assert_eq!(batches.file_done(&laptop, 7, true), None);
    assert_eq!(
        batches.file_done(&laptop, 7, true),
        Some(Finished::Complete {
            dir: dir.clone(),
            roots: vec![dir.join("project"), dir.join("notes.txt")],
            files: 2,
        })
    );
    assert_eq!(batches.file_done(&laptop, 7, true), None, "settled once");

    let _ = std::fs::remove_dir_all(&receive);
}

#[test]
fn a_batch_reports_failures_and_bad_announcements_are_refused() {
    let receive = temp("fail");
    let laptop = name("laptop");
    let roots = strings(&["a.txt", "b.txt"]);
    let mut batches = Batches::default();
    let now = (Instant::now(), 1_700_000_000);
    let announced = Announcement {
        batch: 1,
        roots: &roots,
        empty_dirs: &[],
        files: 2,
        bytes: 2,
    };

    let dir = batches
        .begin(&laptop, &announced, &receive, now)
        .expect("begin");
    assert_eq!(batches.file_done(&laptop, 1, false), None);
    assert_eq!(
        batches.file_done(&laptop, 1, true),
        Some(Finished::Incomplete {
            dir,
            arrived: 1,
            failed: 1
        })
    );

    let nested = strings(&["a/b"]);
    let traversal = strings(&["../x"]);

    for roots in [&nested, &traversal, &Vec::new()] {
        let announced = Announcement {
            batch: 2,
            roots,
            empty_dirs: &[],
            files: 1,
            bytes: 1,
        };
        assert!(batches.begin(&laptop, &announced, &receive, now).is_err());
    }

    let too_many = Announcement {
        batch: 3,
        roots: &roots,
        empty_dirs: &[],
        files: MAX_BATCH_FILES as u32 + 1,
        bytes: 1,
    };
    assert!(batches.begin(&laptop, &too_many, &receive, now).is_err());

    let _ = std::fs::remove_dir_all(&receive);
}

#[test]
fn batches_of_folders_only_finish_at_once_and_stale_ones_expire() {
    let receive = temp("expire");
    let laptop = name("laptop");
    let roots = strings(&["empty"]);
    let empty = strings(&["empty"]);
    let start = Instant::now();
    let mut batches = Batches::default();
    let folders_only = Announcement {
        batch: 1,
        roots: &roots,
        empty_dirs: &empty,
        files: 0,
        bytes: 0,
    };
    let dir = batches
        .begin(&laptop, &folders_only, &receive, (start, 1_700_000_000))
        .expect("begin");

    assert_eq!(
        batches.finish_if_empty(&laptop, 1),
        Some(Finished::Complete {
            dir: dir.clone(),
            roots: vec![dir.join("empty")],
            files: 0,
        })
    );

    // Same second again: a numbered folder, not the same one.
    let files = strings(&["f.txt"]);
    let one_file = Announcement {
        batch: 2,
        roots: &files,
        empty_dirs: &[],
        files: 1,
        bytes: 1,
    };
    let second = batches
        .begin(&laptop, &one_file, &receive, (start, 1_700_000_000))
        .expect("begin");
    assert_ne!(second, dir);
    assert_eq!(batches.finish_if_empty(&laptop, 2), None);

    assert!(batches.expire(start + Duration::from_secs(60)).is_empty());
    assert_eq!(
        batches.expire(start + BATCH_TIMEOUT + Duration::from_secs(1)),
        vec![(laptop.clone(), 2)]
    );
    assert_eq!(batches.drop_peer(&laptop), 0);

    let _ = std::fs::remove_dir_all(&receive);
}

#[test]
fn progress_counts_files_and_bytes_and_a_cancelled_batch_is_gone() {
    let receive = temp("progress");
    let laptop = name("laptop");
    let roots = strings(&["a.bin", "b.bin"]);
    let mut batches = Batches::default();
    let announced = Announcement {
        batch: 4,
        roots: &roots,
        empty_dirs: &[],
        files: 2,
        bytes: 100,
    };
    let dir = batches
        .begin(
            &laptop,
            &announced,
            &receive,
            (Instant::now(), 1_700_000_000),
        )
        .expect("begin");

    batches.add_bytes(&laptop, 4, 60);
    assert_eq!(batches.file_done(&laptop, 4, true), None);

    let progress = batches.progress();
    assert_eq!(progress.len(), 1);
    assert_eq!(
        (
            progress[0].files_done,
            progress[0].files,
            progress[0].bytes_done,
            progress[0].bytes
        ),
        (1, 2, 60, 100)
    );

    // More bytes than announced never shows more than everything.
    batches.add_bytes(&laptop, 4, 500);
    assert_eq!(batches.progress()[0].bytes_done, 100);

    assert!(batches.contains(&laptop, 4));
    assert_eq!(batches.keys(), vec![(laptop.clone(), 4)]);
    assert_eq!(batches.cancel(&laptop, 4), Some(dir));
    assert!(!batches.contains(&laptop, 4));
    assert!(batches.progress().is_empty());
    assert_eq!(batches.file_done(&laptop, 4, true), None);

    let _ = std::fs::remove_dir_all(&receive);
}

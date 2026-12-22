use super::*;

fn program(comm: &str, exe: &str, args: &[&str]) -> Program {
    Program {
        comm: comm.to_owned(),
        exe: exe.to_owned(),
        args: args.iter().map(|arg| (*arg).to_owned()).collect(),
    }
}

#[test]
fn a_program_is_found_by_any_of_its_names() {
    let vlc = program(
        "vlc",
        "/usr/bin/vlc",
        &["/usr/bin/vlc", "--started-from-file"],
    );

    assert!(matches("vlc", &vlc));
    assert!(matches("  VLC ", &vlc));
    assert!(
        matches("org.videolan.VLC.desktop", &vlc),
        "a desktop id's last part"
    );
    assert!(!matches("vl", &vlc));
    assert!(!matches("", &vlc));
    assert!(!matches("mpv", &vlc));
}

#[test]
fn a_flatpak_app_is_found_by_its_id() {
    let zoom = program(
        "bwrap",
        "/usr/bin/bwrap",
        &["bwrap", "--args", "40", "--", "us.zoom.Zoom"],
    );

    assert!(matches("us.zoom.Zoom", &zoom));
    assert!(!matches("org.videolan.VLC", &zoom));
}

#[test]
fn long_names_match_the_kernels_short_one() {
    // The kernel keeps 15 characters of a program's name.
    let long = program("gnome-text-edit", "", &[]);

    assert!(matches("gnome-text-editor", &long));
}

#[test]
fn nothing_chosen_means_nothing_running() {
    assert_eq!(running(&[]), None);
    assert_eq!(running(&["  ".to_owned()]), None);
}

#[cfg(target_os = "linux")]
#[test]
fn this_test_program_is_found_running() {
    let me = std::env::current_exe().expect("exe");
    let name = me.file_name().expect("name").to_string_lossy().into_owned();

    assert_eq!(
        running(&["no-such-app-xyz".to_owned(), name.clone()]),
        Some(name)
    );
}

#[test]
fn windows_programs_are_known_by_their_image_name() {
    let programs = parse_tasklist(
        "\"chrome.exe\",\"4321\",\"Console\",\"1\",\"120,000 K\"\r\n\"Zoom.exe\",\"88\",\"Console\",\"1\",\"9 K\"\r\n",
    );

    assert_eq!(programs.len(), 2);
    assert!(matches("chrome", &programs[0]));
    assert!(matches("chrome.exe", &programs[0]));
    assert!(matches("Zoom", &programs[1]));
    assert!(!matches("firefox", &programs[0]));
}

#[test]
fn mac_programs_are_known_by_their_app_too() {
    let programs = parse_ps(
        "/Applications/zoom.us.app/Contents/MacOS/zoom.us\n\
         /Applications/Visual Studio Code.app/Contents/MacOS/Electron\n\
         /usr/sbin/cfprefsd\n",
    );

    assert_eq!(programs.len(), 3);
    assert!(matches("zoom.us", &programs[0]));
    assert!(matches("Visual Studio Code", &programs[1]));
    assert!(matches("cfprefsd", &programs[2]));
    assert!(!matches("Safari", &programs[1]));
}

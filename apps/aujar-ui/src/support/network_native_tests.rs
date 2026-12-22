use super::*;

#[test]
fn smb_and_webdav_addresses_become_unc_paths() {
    assert_eq!(unc_for("smb://nas/media").as_deref(), Some(r"\\nas\media"));
    assert_eq!(
        unc_for("smb://me@nas:445/media/films/").as_deref(),
        Some(r"\\nas\media\films")
    );
    assert_eq!(unc_for("smb://nas").as_deref(), Some(r"\\nas"));
    assert_eq!(
        unc_for("dav://cloud/files").as_deref(),
        Some(r"\\cloud\DavWWWRoot\files")
    );
    assert_eq!(
        unc_for("davs://cloud/files").as_deref(),
        Some(r"\\cloud@SSL\DavWWWRoot\files")
    );
    assert_eq!(unc_for("sftp://pi/home"), None);
    assert_eq!(unc_for("smb:///media"), None);
}

#[test]
fn net_use_lists_the_connected_shares() {
    let output = "New connections will be remembered.\r\n\r\n\
                  Status       Local     Remote                    Network\r\n\
                  -------------------------------------------------------------------\r\n\
                  OK           Z:        \\\\nas\\media              Microsoft Windows Network\r\n\
                  Disconnected           \\\\pi\\backup              Microsoft Windows Network\r\n\
                  The command completed successfully.\r\n";

    assert_eq!(
        parse_net_use(output),
        [PathBuf::from(r"\\nas\media"), PathBuf::from(r"\\pi\backup")]
    );
    assert!(parse_net_use("There are no entries in the list.").is_empty());
}

#[test]
fn unc_paths_get_readable_names() {
    assert_eq!(unc_label(r"\\nas\media").as_deref(), Some("media on nas"));
    assert_eq!(
        unc_label(r"\\cloud@SSL\DavWWWRoot\files").as_deref(),
        Some("files on cloud")
    );
    assert_eq!(unc_label(r"\\nas").as_deref(), Some("nas"));
    assert_eq!(unc_label(r"C:\Users"), None);

    assert!(is_unc_root(r"\\nas\media"));
    assert!(is_unc_root(r"\\cloud\DavWWWRoot\files"));
    assert!(!is_unc_root(r"\\nas\media\films"));
    assert!(!is_unc_root(r"C:\media"));
}

#[test]
fn the_mac_mount_table_names_its_network_shares() {
    let output = "/dev/disk3s1s1 on / (apfs, sealed, local, read-only, journaled)\n\
                  //me@NAS._smb._tcp.local/Media on /Volumes/Media (smbfs, nodev, nosuid, mounted by me)\n\
                  pi.local:/srv/backup on /Volumes/backup (nfs, nodev, nosuid, mounted by me)\n\
                  https://cloud.example.com/remote.php/dav/files/me on /Volumes/me (webdav, nodev, noexec, nosuid, mounted by me)\n\
                  map auto_home on /System/Volumes/Data/home (autofs, automounted, nobrowse)\n";

    let mounts = parse_mount(output);

    assert_eq!(mounts.len(), 3);
    assert_eq!(mounts[0].folder, PathBuf::from("/Volumes/Media"));
    assert_eq!(mounts[0].label, "Media on NAS");
    assert_eq!(mounts[0].scheme, "smb");
    assert_eq!(
        (mounts[0].host.as_str(), mounts[0].share.as_str()),
        ("nas", "media")
    );
    assert_eq!(mounts[1].label, "backup on pi");
    assert_eq!(mounts[1].scheme, "nfs");
    assert_eq!(mounts[2].scheme, "dav");
    assert_eq!(mounts[2].host, "cloud.example.com");
}

#[test]
fn addresses_are_matched_to_their_mount() {
    assert_eq!(
        host_and_share("smb://me@NAS/Media"),
        ("nas".to_owned(), "media".to_owned())
    );
    assert_eq!(
        host_and_share("afp://server:548/"),
        ("server".to_owned(), String::new())
    );
    assert_eq!(finder_address("dav://cloud/x"), "http://cloud/x");
    assert_eq!(finder_address("davs://cloud/x"), "https://cloud/x");
    assert_eq!(finder_address("smb://nas/media"), "smb://nas/media");
}

#[test]
fn only_what_the_system_opens_is_offered() {
    assert!(offered().contains(&"smb"));
    assert!(!offered().contains(&"sftp"));
}

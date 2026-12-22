//! Launching applications so they outlive the daemon.

use aujar_launcher::LaunchSpec;
use std::process::Stdio;

pub(crate) fn spawn_detached(spec: &LaunchSpec) -> std::io::Result<Option<u32>> {
    let mut command = std::process::Command::new(&spec.program);

    command
        .args(&spec.args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());

    // Own process group: stopping the daemon must not kill launched apps.
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;

        command.process_group(0);
    }

    // No console window, and not in the daemon's console group (Ctrl-C there must not reach
    // the app).
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;

        const DETACHED_PROCESS: u32 = 0x0000_0008;
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;

        command.creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP);
    }

    let mut child = tokio::process::Command::from(command).spawn()?;
    let pid = child.id();

    // Reap the child when it exits so it does not become a zombie.
    tokio::spawn(async move {
        let _ = child.wait().await;
    });

    Ok(pid)
}

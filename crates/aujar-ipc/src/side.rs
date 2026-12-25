//! A second way in, beside the daemon's: the window's own socket, where the browser's messages go.
//! They have passwords in them, so they do not pass through the daemon, whose events every
//! subscriber sees. One line is asked and one line answered, and only the same user may connect.

use anyhow::{Context, Result};
use std::{
    future::Future,
    path::{Path, PathBuf},
    time::Duration,
};
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, BufReader};

/// How long the other side has to say what it wants.
const PATIENCE: Duration = Duration::from_secs(5);
/// A line is never longer. The longest is a picture of a page with a QR code, about 3 MB.
const LONGEST: u64 = 4 * 1024 * 1024;

/// Where the window listens for browsers, beside the daemon's `socket`.
pub fn browser_socket(socket: &Path) -> PathBuf {
    let mut name = socket.file_stem().unwrap_or_default().to_os_string();

    name.push("-browser");

    if let Some(end) = socket.extension() {
        name.push(".");
        name.push(end);
    }

    socket.with_file_name(name)
}

async fn serve_one<S, F>(stream: S, answer: impl FnOnce(String) -> F) -> Result<()>
where
    S: AsyncRead + AsyncWrite + Unpin,
    F: Future<Output = String>,
{
    let mut stream = BufReader::new(stream);
    let mut line = String::new();

    tokio::time::timeout(PATIENCE, (&mut stream).take(LONGEST).read_line(&mut line))
        .await
        .context("the question did not come")??;

    let mut reply = answer(line.trim_end().to_owned()).await;

    reply.push('\n');
    stream.write_all(reply.as_bytes()).await?;
    stream.flush().await?;
    Ok(())
}

/// Answer everyone who connects to `path`, until this is dropped.
#[cfg(unix)]
pub async fn serve_lines<F>(
    path: &Path,
    answer: impl Fn(String) -> F + Clone + Send + Sync + 'static,
) -> Result<()>
where
    F: Future<Output = String> + Send + 'static,
{
    use std::os::unix::fs::{MetadataExt, PermissionsExt};
    use tokio::net::{UnixListener, UnixStream};

    if path.exists() {
        anyhow::ensure!(
            UnixStream::connect(path).await.is_err(),
            "another Aujar listens on {}",
            path.display()
        );
        std::fs::remove_file(path).context("a stale socket could not be removed")?;
    }

    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder)?;
    }

    let listener = UnixListener::bind(path).context("the browsers' socket was not made")?;

    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;

    // Just made by this process, so it is its user's.
    let owner = std::fs::metadata(path)?.uid();

    loop {
        let (stream, _) = listener.accept().await?;
        let answer = answer.clone();

        tokio::spawn(async move {
            match stream.peer_cred() {
                Ok(peer) if peer.uid() == owner => {
                    if let Err(error) = serve_one(stream, answer).await {
                        tracing::debug!(%error, "a browser's question was not answered");
                    }
                }
                _ => tracing::warn!("another user tried to reach the vault"),
            }
        });
    }
}

/// Answer everyone who connects to `path`, until this is dropped.
#[cfg(windows)]
pub async fn serve_lines<F>(
    path: &Path,
    answer: impl Fn(String) -> F + Clone + Send + Sync + 'static,
) -> Result<()>
where
    F: Future<Output = String> + Send + 'static,
{
    use tokio::net::windows::named_pipe::ServerOptions;

    let create = |first: bool| {
        ServerOptions::new()
            .reject_remote_clients(true)
            .first_pipe_instance(first)
            .create(path)
    };
    let mut next = create(true).context("the browsers' pipe was not made")?;

    loop {
        next.connect().await?;

        // The next one is there before this one is used, so the pipe is never missing.
        let client = std::mem::replace(&mut next, create(false)?);
        let answer = answer.clone();

        tokio::spawn(async move {
            if let Err(error) = serve_one(client, answer).await {
                tracing::debug!(%error, "a browser's question was not answered");
            }
        });
    }
}

/// Ask one line of who listens on `path`.
pub async fn ask_line(path: &Path, line: &str) -> Result<String> {
    #[cfg(unix)]
    let stream = tokio::net::UnixStream::connect(path).await?;
    #[cfg(windows)]
    let stream = tokio::net::windows::named_pipe::ClientOptions::new().open(path)?;

    let mut stream = BufReader::new(stream);
    let mut reply = String::new();

    stream.write_all(line.as_bytes()).await?;
    stream.write_all(b"\n").await?;
    stream.flush().await?;
    stream.read_line(&mut reply).await?;
    anyhow::ensure!(reply.ends_with('\n'), "no answer came");
    reply.pop();
    Ok(reply)
}

// region:    --- Tests

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn it_is_beside_the_daemon() {
        assert_eq!(
            browser_socket(Path::new("/run/user/1000/aujar.sock")),
            Path::new("/run/user/1000/aujar-browser.sock")
        );
    }

    #[tokio::test]
    async fn a_line_is_answered_with_a_line() {
        use std::os::unix::fs::PermissionsExt;

        let dir = std::env::temp_dir().join(format!("aujar-side-{}", std::process::id()));
        let path = dir.join("b.sock");
        let served = path.clone();
        let server = tokio::spawn(async move {
            serve_lines(&served, |line| async move { format!("<{line}>") }).await
        });

        for _ in 0..100 {
            if path.exists() {
                break;
            }

            tokio::time::sleep(Duration::from_millis(20)).await;
        }

        assert_eq!(ask_line(&path, "one").await.unwrap(), "<one>");
        assert_eq!(ask_line(&path, "two").await.unwrap(), "<two>");
        assert_eq!(
            std::fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o600
        );
        // A second one does not push the first aside.
        assert!(
            serve_lines(&path, |line| async move { line })
                .await
                .is_err()
        );
        server.abort();
        std::fs::remove_dir_all(dir).unwrap();
    }
}

// endregion: --- Tests

//! The daemon's Unix socket: one request per connection, as one word of text.

use std::io::{self, Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// How long the listener waits for a client's request.
const READ_TIMEOUT: Duration = Duration::from_secs(1);

/// A request from a client command to the daemon.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Request {
    Check,
    Hide,
    /// Show or hide the prices over the stash tab.
    Stash,
}

impl Request {
    fn as_str(self) -> &'static str {
        match self {
            Self::Check => "check",
            Self::Hide => "hide",
            Self::Stash => "stash",
        }
    }

    fn parse(text: &str) -> Option<Self> {
        match text.trim() {
            "check" => Some(Self::Check),
            "hide" => Some(Self::Hide),
            "stash" => Some(Self::Stash),
            _ => None,
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum SocketError {
    #[error("XDG_RUNTIME_DIR is not set")]
    NoRuntimeDir,
    #[error("the daemon is not running ({path}): {source}")]
    NotRunning { path: PathBuf, source: io::Error },
    #[error("a daemon is already listening on {0}")]
    AlreadyRunning(PathBuf),
    #[error("cannot listen on {path}: {source}")]
    Listen { path: PathBuf, source: io::Error },
}

/// `$XDG_RUNTIME_DIR/oriath-gold.sock`.
pub fn default_path() -> Result<PathBuf, SocketError> {
    let dir = std::env::var_os("XDG_RUNTIME_DIR").ok_or(SocketError::NoRuntimeDir)?;
    Ok(PathBuf::from(dir).join("oriath-gold.sock"))
}

/// Sends one request to the daemon.
pub fn send(path: &Path, request: Request) -> Result<(), SocketError> {
    let not_running = |source| SocketError::NotRunning {
        path: path.to_owned(),
        source,
    };
    let mut stream = UnixStream::connect(path).map_err(not_running)?;
    stream
        .write_all(request.as_str().as_bytes())
        .map_err(not_running)
}

/// Listens on `path` in a new thread and calls `on_request` for every valid request.
pub fn listen(
    path: &Path,
    on_request: impl Fn(Request) + Send + 'static,
) -> Result<(), SocketError> {
    if UnixStream::connect(path).is_ok() {
        return Err(SocketError::AlreadyRunning(path.to_owned()));
    }
    // Left behind by a daemon that did not exit cleanly.
    let _ = std::fs::remove_file(path);
    let listener = UnixListener::bind(path).map_err(|source| SocketError::Listen {
        path: path.to_owned(),
        source,
    })?;
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            match stream.and_then(read_request) {
                // A daemon that starts connects to see whether one runs already, and sends nothing.
                Ok(text) if text.trim().is_empty() => {}
                Ok(text) => match Request::parse(&text) {
                    Some(request) => on_request(request),
                    None => tracing::warn!("ignored an unknown request"),
                },
                Err(error) => tracing::warn!(%error, "socket client failed"),
            }
        }
    });
    Ok(())
}

fn read_request(stream: UnixStream) -> io::Result<String> {
    // One client that sends nothing must not hold up the next.
    stream.set_read_timeout(Some(READ_TIMEOUT))?;
    // Requests are one short word; anything longer is not ours.
    let mut text = String::new();
    stream.take(16).read_to_string(&mut text)?;
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    #[test]
    fn requests_round_trip_through_text() {
        for request in [Request::Check, Request::Hide, Request::Stash] {
            assert_eq!(Request::parse(request.as_str()), Some(request));
        }
        assert_eq!(Request::parse("check\n"), Some(Request::Check));
        assert_eq!(Request::parse("rm -rf"), None);
    }

    #[test]
    fn send_reaches_the_listener() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("daemon.sock");
        let (tx, rx) = mpsc::channel();
        listen(&path, move |request| tx.send(request).unwrap()).unwrap();

        // A client that sends nothing holds up the next one only for a moment.
        let silent = UnixStream::connect(&path).unwrap();
        send(&path, Request::Check).unwrap();
        send(&path, Request::Hide).unwrap();

        let timeout = Duration::from_secs(5);
        assert_eq!(rx.recv_timeout(timeout).unwrap(), Request::Check);
        assert_eq!(rx.recv_timeout(timeout).unwrap(), Request::Hide);
        drop(silent);
        assert!(matches!(
            listen(&path, |_| {}),
            Err(SocketError::AlreadyRunning(_))
        ));
    }

    #[test]
    fn send_without_daemon_fails() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("daemon.sock");
        assert!(matches!(
            send(&path, Request::Check),
            Err(SocketError::NotRunning { .. })
        ));
    }
}

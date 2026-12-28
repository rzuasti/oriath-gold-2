//! The daemon's Unix socket: one request per connection, as one word of text.

use std::io::{self, Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};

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
                Ok(Some(request)) => on_request(request),
                Ok(None) => tracing::warn!("ignored an unknown request"),
                Err(error) => tracing::warn!(%error, "socket client failed"),
            }
        }
    });
    Ok(())
}

fn read_request(stream: UnixStream) -> io::Result<Option<Request>> {
    // Requests are one short word; anything longer is not ours.
    let mut text = String::new();
    stream.take(16).read_to_string(&mut text)?;
    Ok(Request::parse(&text))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;
    use std::time::Duration;

    fn temp_socket(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!(
            "oriath-gold-test-{}-{name}.sock",
            std::process::id()
        ))
    }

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
        let path = temp_socket("send");
        let (tx, rx) = mpsc::channel();
        listen(&path, move |request| tx.send(request).unwrap()).unwrap();

        send(&path, Request::Check).unwrap();
        send(&path, Request::Hide).unwrap();

        let timeout = Duration::from_secs(5);
        assert_eq!(rx.recv_timeout(timeout).unwrap(), Request::Check);
        assert_eq!(rx.recv_timeout(timeout).unwrap(), Request::Hide);
        assert!(matches!(
            listen(&path, |_| {}),
            Err(SocketError::AlreadyRunning(_))
        ));
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn send_without_daemon_fails() {
        let path = temp_socket("none");
        assert!(matches!(
            send(&path, Request::Check),
            Err(SocketError::NotRunning { .. })
        ));
    }
}

//! The trade site session: the user's private file, and the login window that fills it.

use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use og_core::files::write_private;
use og_core::trade::transport::Session;

/// The login window's binary, next to this one.
const LOGIN: &str = "oriath-gold-login";

#[derive(Debug, thiserror::Error)]
pub enum SignInError {
    #[error("cannot open the login window: {0}")]
    Window(io::Error),
    #[error("the login window closed without a sign-in")]
    Closed,
    #[error("cannot save the session: {0}")]
    Save(io::Error),
}

/// The file that keeps the session, readable only by the user.
#[derive(Debug, Clone)]
pub struct SessionFile(PathBuf);

impl SessionFile {
    pub fn new(state: &Path) -> Self {
        Self(state.join("session"))
    }

    /// Read anew for each use, so a sign-in counts at once.
    pub fn load(&self) -> Option<Session> {
        Session::parse(&std::fs::read_to_string(&self.0).ok()?)
    }

    pub fn save(&self, session: &Session) -> io::Result<()> {
        write_private(&self.0, session.secret().as_bytes())
    }

    /// Signs out on this machine.
    pub fn forget(&self) -> io::Result<()> {
        match std::fs::remove_file(&self.0) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
            _ => Ok(()),
        }
    }

    /// Opens the login window, waits for it and saves the session it gives.
    pub fn sign_in(&self) -> Result<(), SignInError> {
        let program = std::env::current_exe()
            .map_err(SignInError::Window)?
            .with_file_name(LOGIN);
        self.sign_in_with(Command::new(program))
    }

    fn sign_in_with(&self, mut window: Command) -> Result<(), SignInError> {
        // The session comes through a pipe: arguments and the environment can be read by others.
        let output = window
            .stdin(Stdio::null())
            .stderr(Stdio::inherit())
            .output()
            .map_err(SignInError::Window)?;
        let session = String::from_utf8(output.stdout)
            .ok()
            .filter(|_| output.status.success())
            .and_then(|text| Session::parse(&text))
            .ok_or(SignInError::Closed)?;
        self.save(&session).map_err(SignInError::Save)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const VALUE: &str = "0123456789abcdef0123456789abcdef";

    fn window(script: &str) -> Command {
        let mut command = Command::new("sh");
        command.args(["-c", script]);
        command
    }

    #[test]
    fn a_sign_in_is_kept_until_it_is_forgotten() {
        let dir = tempfile::tempdir().unwrap();
        let file = SessionFile::new(dir.path());
        assert!(file.load().is_none());
        file.sign_in_with(window(&format!("echo {VALUE}"))).unwrap();
        assert_eq!(file.load().unwrap().secret(), VALUE);
        file.forget().unwrap();
        assert!(file.load().is_none());
        file.forget().unwrap();
    }

    #[test]
    fn a_window_closed_without_a_sign_in_keeps_the_old_session() {
        let dir = tempfile::tempdir().unwrap();
        let file = SessionFile::new(dir.path());
        file.save(&Session::parse(VALUE).unwrap()).unwrap();
        let other = VALUE.replace('0', "1");
        for script in ["exit 1", "echo nonsense", &format!("echo {other}; exit 1")] {
            let error = file.sign_in_with(window(script)).unwrap_err();
            assert!(matches!(error, SignInError::Closed), "{script}");
        }
        assert_eq!(file.load().unwrap().secret(), VALUE);
        let missing = file.sign_in_with(Command::new("/no/such/window"));
        assert!(matches!(missing, Err(SignInError::Window(_))));
    }
}

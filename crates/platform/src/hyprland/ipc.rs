//! Requests over Hyprland's IPC socket.

use std::io::{Read as _, Write as _};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;

use crate::PlatformError;

/// Sends one request (as `hyprctl` would) and returns the reply.
pub fn request(command: &str) -> Result<String, PlatformError> {
    let mut stream = UnixStream::connect(socket_path()?)
        .map_err(|error| PlatformError::Backend(format!("Hyprland IPC: {error}")))?;
    let mut reply = String::new();
    stream
        .write_all(command.as_bytes())
        .and_then(|()| stream.read_to_string(&mut reply))
        .map_err(|error| PlatformError::Backend(format!("Hyprland IPC: {error}")))?;
    Ok(reply)
}

/// Presses Ctrl+C on the window of class `window_class`, as real key events (as EE2 does for PoE 2).
///
/// - `send_shortcut` only sets the modifier state; Wine tracks modifiers from key presses, so the game saw a plain C.
/// - Alt pins the item tooltip in PoE 2.
/// - Ctrl is released 10 ms later: EE2 found the game drops releases sent at once.
pub fn send_copy_keys(window_class: &str) -> Result<(), PlatformError> {
    // The class goes into Lua and a regex; allow only what window classes use.
    if !window_class
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || "_.-".contains(c))
    {
        return Err(PlatformError::Backend(format!(
            "invalid window class: {window_class}"
        )));
    }
    send_keys(
        window_class,
        &[
            ("", "Control_L", "down"),
            ("CTRL", "c", "down"),
            ("CTRL", "c", "up"),
        ],
    )?;
    std::thread::sleep(std::time::Duration::from_millis(10));
    send_keys(window_class, &[("", "Control_L", "up")])
}

/// Sends `(mods, key, state)` key events to the window, in one request.
fn send_keys(window_class: &str, steps: &[(&str, &str, &str)]) -> Result<(), PlatformError> {
    let steps: String = steps
        .iter()
        .map(|(mods, key, state)| {
            format!(
                r#"hl.dispatch(hl.dsp.send_key_state({{ mods = "{mods}", key = "{key}", state = "{state}", window = "class:^({window_class})$" }})); "#
            )
        })
        .collect();
    let reply = request(&format!("dispatch function() {steps}end"))?;
    match reply.trim() {
        "ok" => Ok(()),
        other => Err(PlatformError::Backend(format!("send_key_state: {other}"))),
    }
}

/// `$XDG_RUNTIME_DIR/hypr/$HYPRLAND_INSTANCE_SIGNATURE/.socket.sock`.
fn socket_path() -> Result<PathBuf, PlatformError> {
    let runtime = std::env::var_os("XDG_RUNTIME_DIR")
        .ok_or(PlatformError::Unsupported("XDG_RUNTIME_DIR is not set"))?;
    let instance = std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE")
        .ok_or(PlatformError::Unsupported("not running under Hyprland"))?;
    Ok(PathBuf::from(runtime)
        .join("hypr")
        .join(instance)
        .join(".socket.sock"))
}

/// Sends a `j/` request and parses the JSON reply.
pub fn request_json<T: serde::de::DeserializeOwned>(command: &str) -> Result<T, PlatformError> {
    let reply = request(&format!("j/{command}"))?;
    serde_json::from_str(&reply)
        .map_err(|error| PlatformError::Backend(format!("Hyprland IPC {command}: {error}")))
}

/// Calls `on_line` for every line of Hyprland's event socket, from a new thread.
pub fn watch_events(on_line: impl Fn(&str) + Send + 'static) -> Result<(), PlatformError> {
    let path = socket_path()?.with_file_name(".socket2.sock");
    let stream = UnixStream::connect(path)
        .map_err(|error| PlatformError::Backend(format!("Hyprland events: {error}")))?;
    std::thread::spawn(move || {
        use std::io::BufRead as _;
        for line in std::io::BufReader::new(stream).lines() {
            match line {
                Ok(line) => on_line(&line),
                Err(error) => {
                    tracing::warn!(%error, "Hyprland event socket closed");
                    return;
                }
            }
        }
    });
    Ok(())
}

//! Single-instance IPC handling (Unix domain sockets on Unix; stubbed on non-Unix until named pipes land).
//!
//! Ensures only one Vividex window is open at a time. When a secondary
//! instance is launched with a media target, it forwards the path to the
//! primary instance and exits cleanly.

#[cfg(unix)]
use std::io::{BufRead, BufReader, Write};
#[cfg(unix)]
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
#[cfg(unix)]
use std::sync::mpsc::channel;
use std::sync::mpsc::Receiver;
use std::sync::Arc;
#[cfg(unix)]
use std::thread;
#[cfg(unix)]
use std::time::Duration;

pub type WakeCallback = Arc<dyn Fn() + Send + Sync>;

#[cfg(unix)]
pub fn socket_path() -> PathBuf {
    if let Ok(runtime_dir) = std::env::var("XDG_RUNTIME_DIR") {
        let p = PathBuf::from(runtime_dir);
        if p.exists() {
            return p.join("vividex.sock");
        }
    }
    #[allow(unsafe_code)]
    let uid = unsafe { libc::getuid() };
    std::env::temp_dir().join(format!("vividex_{}.sock", uid))
}

#[cfg(not(unix))]
pub fn socket_path() -> PathBuf {
    std::env::temp_dir().join("vividex.sock")
}

/// Attempts to forward the media target to an existing running Vividex instance.
/// Returns `true` if connected and message was acknowledged, `false` otherwise.
#[cfg(unix)]
pub fn forward_to(path: &Path, target: Option<&str>) -> bool {
    let Ok(mut stream) = UnixStream::connect(path) else {
        return false;
    };

    let _ = stream.set_read_timeout(Some(Duration::from_millis(1000)));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(1000)));

    let msg = match target {
        Some(t) => format!("OPEN:{}\n", t),
        None => "FOCUS\n".to_string(),
    };

    if stream.write_all(msg.as_bytes()).is_err() || stream.flush().is_err() {
        return false;
    }

    let mut reader = BufReader::new(stream);
    let mut ack = String::new();
    reader.read_line(&mut ack).is_ok() && ack.trim() == "ACK"
}

#[cfg(not(unix))]
pub fn forward_to(_path: &Path, _target: Option<&str>) -> bool {
    false
}

pub fn forward_to_running_instance(target: Option<&str>) -> bool {
    forward_to(&socket_path(), target)
}

#[cfg(unix)]
pub struct IpcServer {
    socket_path: PathBuf,
}

#[cfg(not(unix))]
pub struct IpcServer;

#[cfg(unix)]
impl IpcServer {
    /// Starts the IPC server on a specified path.
    pub fn start_at(path: PathBuf, on_message: Option<WakeCallback>) -> Result<(Self, Receiver<String>), String> {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = std::fs::remove_file(&path);

        let listener = UnixListener::bind(&path)
            .map_err(|e| format!("Failed to bind IPC socket at {}: {}", path.display(), e))?;

        let (tx, rx) = channel::<String>();
        let server = Self {
            socket_path: path,
        };

        thread::spawn(move || {
            for stream in listener.incoming() {
                match stream {
                    Ok(stream) => {
                        let _ = stream.set_read_timeout(Some(Duration::from_millis(1000)));
                        let _ = stream.set_write_timeout(Some(Duration::from_millis(1000)));

                        let mut reader = BufReader::new(&stream);
                        let mut line = String::new();
                        if reader.read_line(&mut line).is_ok() {
                            let trimmed = line.trim();
                            if !trimmed.is_empty() {
                                let _ = tx.send(trimmed.to_string());
                                if let Some(ref wake) = on_message {
                                    wake();
                                }

                                let mut writer = &stream;
                                let _ = writer.write_all(b"ACK\n");
                                let _ = writer.flush();
                            }
                        }
                    }
                    Err(_) => break,
                }
            }
        });

        Ok((server, rx))
    }

    /// Starts the single-instance IPC listener on the default user socket path.
    pub fn start(on_message: WakeCallback) -> Result<(Self, Receiver<String>), String> {
        Self::start_at(socket_path(), Some(on_message))
    }
}

#[cfg(unix)]
impl Drop for IpcServer {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.socket_path);
    }
}

#[cfg(not(unix))]
impl IpcServer {
    /// Placeholder until Windows named-pipe IPC is implemented on `vividex-windows`.
    pub fn start_at(_path: PathBuf, _on_message: Option<WakeCallback>) -> Result<(Self, Receiver<String>), String> {
        let (_tx, rx) = std::sync::mpsc::channel::<String>();
        Ok((Self, rx))
    }

    pub fn start(on_message: WakeCallback) -> Result<(Self, Receiver<String>), String> {
        Self::start_at(socket_path(), Some(on_message))
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    fn test_sock_path(name: &str) -> PathBuf {
        if Path::new("target").exists() {
            PathBuf::from("target").join(name)
        } else {
            std::env::temp_dir().join(name)
        }
    }

    #[test]
    fn test_socket_path_valid() {
        let path = socket_path();
        assert!(path.to_string_lossy().contains("vividex"));
        assert_eq!(path.extension().and_then(|e| e.to_str()), Some("sock"));
    }

    #[test]
    fn test_ipc_forward_and_receive() {
        let pid = std::process::id();
        let sock = test_sock_path(&format!("vividex_test_ipc_{}.sock", pid));
        let (server, rx) = IpcServer::start_at(sock.clone(), None).expect("Failed to start test IPC server");

        // Forward a media target
        let sent = forward_to(&sock, Some("/path/to/test_video.mkv"));
        assert!(sent, "forward_to should succeed when server is listening");

        let msg = rx.recv_timeout(Duration::from_millis(1000)).expect("Did not receive message");
        assert_eq!(msg, "OPEN:/path/to/test_video.mkv");

        // Forward a focus command
        let sent_focus = forward_to(&sock, None);
        assert!(sent_focus);

        let msg_focus = rx.recv_timeout(Duration::from_millis(1000)).expect("Did not receive focus");
        assert_eq!(msg_focus, "FOCUS");

        drop(server);
        assert!(!sock.exists(), "Socket file should be removed on drop");
    }
}

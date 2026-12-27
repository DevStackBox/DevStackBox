//! Cross-process ownership only. In-process work still uses the operation guards.
use crate::utils::paths::{get_installation_path, user_data_path};
use std::fs::{self, File, OpenOptions};
use std::os::windows::fs::OpenOptionsExt;
use std::path::Path;

// main holds both handles across Tauri's non-returning event loop. Windows
// releases them on process exit. There is no assumed pipe/file close order.
// Neither file contains state. In particular a leftover profile marker is not a lock.
pub struct DesktopOwner {
    _installation: File,
    _profile: File,
}

pub fn acquire_desktop_owner() -> Result<DesktopOwner, String> {
    acquire(&get_installation_path(), &user_data_path()).map_err(owner_error)
}

pub fn desktop_launch() -> Result<Option<DesktopOwner>, String> {
    launch_at(&get_installation_path(), &user_data_path(), activation_name)
}

fn launch_at(
    installation: &Path,
    profile: &Path,
    name: impl FnOnce() -> std::io::Result<String>,
) -> Result<Option<DesktopOwner>, String> {
    let claim = || acquire(installation, profile);
    match claim() {
        Ok(owner) => Ok(Some(owner)),
        Err(error) if error.raw_os_error() == Some(32) => {
            // A maintenance process owns the same files but has no activation
            // pipe. If it exits, take both locks before starting the desktop.
            // On first launch the installation can be locked before acquire()
            // creates the profile. The activation name needs its canonical path.
            fs::create_dir_all(profile).map_err(owner_error)?;
            if let Ok(pipe) = name() {
                match activate_existing(&pipe, claim) {
                    Activation::Shown => return Ok(None),
                    Activation::Claimed(owner) => return Ok(Some(owner)),
                    Activation::Busy => return Err(owner_error(error)),
                    Activation::Unavailable => {}
                }
            }
            // The peer may have exited during the handshake or at timeout.
            claim().map(Some).map_err(owner_error)
        }
        Err(error) => Err(owner_error(error)),
    }
}

fn owner_error(error: std::io::Error) -> String {
    if error.raw_os_error() == Some(32) {
        "DevStackBox is busy. If installation or an update is in progress, wait for setup to finish and try again. Otherwise, check the system tray or close the other instance using this installation or profile.".into()
    } else {
        format!("Cannot secure the installation and profile. Check the installation files and profile permissions. {error}")
    }
}

// The two file handles remain the sole authority. This channel only requests
// that the current owner show its existing window, never forwards arguments.
use super::local_pipe::{listener, peer};
use std::os::windows::io::AsRawHandle;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

fn activation_name() -> std::io::Result<String> {
    use sha2::{Digest, Sha256};
    use std::os::windows::ffi::OsStrExt;
    let mut digest = Sha256::new();
    for path in [std::env::current_exe()?, user_data_path()] {
        for unit in path.canonicalize()?.as_os_str().encode_wide().chain([0]) {
            digest.update(unit.to_le_bytes());
        }
    }
    Ok(format!(
        r"\\.\pipe\DevStackBox-show-v1-{:x}",
        digest.finalize()
    ))
}

pub(crate) fn listen_for_launches(app: tauri::AppHandle) {
    tauri::async_runtime::spawn(async move {
        let Ok(name) = activation_name() else { return };
        loop {
            // Cancelled overlapped reads keep the previous Windows handle
            // alive briefly. Retain first-instance protection during the handoff.
            let mut attempts = 0;
            let mut server = loop {
                match listener(&name) {
                    Ok(pipe) => break pipe,
                    Err(e) if attempts < 40 && matches!(e.raw_os_error(), Some(5 | 231)) => {
                        attempts += 1;
                        tokio::time::sleep(Duration::from_millis(15)).await;
                    }
                    Err(e) => {
                        eprintln!("Desktop activation unavailable: {e}");
                        return;
                    }
                }
            };
            if server.connect().await.is_err() || peer(server.as_raw_handle(), true).is_err() {
                continue;
            }
            let _ = tokio::time::timeout(Duration::from_secs(2), async {
                if server.read_u8().await? != 1 {
                    return Ok::<(), std::io::Error>(());
                }
                let shown = crate::tray::reveal(&app).is_ok();
                server.write_u8(u8::from(shown)).await?;
                // Wait for acknowledgement before closing a Windows pipe.
                let _ = server.read_u8().await;
                Ok(())
            })
            .await;
            // Drop the handle after this request. An old connection must
            // never supply bytes to the next client.
        }
    });
}

enum Activation {
    Shown,
    Claimed(DesktopOwner),
    Busy,
    Unavailable,
}

// Bound interactive startup and handoff latency. Setup can take much longer
// and owns the installation marker independently of this deadline.
const ACTIVATION_TIMEOUT: Duration = Duration::from_secs(6);

fn activate_existing(name: &str, claim: impl Fn() -> std::io::Result<DesktopOwner>) -> Activation {
    use tokio::net::windows::named_pipe::ClientOptions;
    use windows_sys::Win32::UI::WindowsAndMessaging::AllowSetForegroundWindow;
    let Ok(runtime) = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    else {
        return Activation::Unavailable;
    };
    let mut busy = false;
    runtime.block_on(async {
        tokio::time::timeout(ACTIVATION_TIMEOUT, async {
            loop {
                match ClientOptions::new().open(name) {
                    Ok(mut client) => {
                        busy = true;
                        let Ok(pid) = peer(client.as_raw_handle(), false) else {
                            return Activation::Busy;
                        };
                        // Windows may restrict focus changes. Pass the Start menu
                        // activation right only to the authenticated desktop.
                        unsafe {
                            AllowSetForegroundWindow(pid);
                        }
                        if client.write_u8(1).await.is_err() {
                            return Activation::Unavailable;
                        }
                        let ok = matches!(client.read_u8().await, Ok(1));
                        let _ = client.write_u8(0).await;
                        return if ok { Activation::Shown } else { Activation::Unavailable };
                    }
                    // Wait for cold startup or another launch already being served.
                    Err(e) if matches!(e.raw_os_error(), Some(2 | 231)) => {
                        busy = e.raw_os_error() == Some(231);
                        if !busy {
                            if let Ok(owner) = claim() {
                                return Activation::Claimed(owner);
                            }
                        }
                        tokio::time::sleep(Duration::from_millis(100)).await;
                    }
                    Err(_) => return Activation::Unavailable,
                }
            }
        })
        .await
        .unwrap_or(if busy { Activation::Busy } else { Activation::Unavailable })
    })
}

fn acquire(installation: &Path, profile: &Path) -> std::io::Result<DesktopOwner> {
    // Resolve contention by file identity even across aliases and Windows sessions.
    // The installed marker requires no write access in Program Files.
    let install = OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(installation.join("desktop.owner"))?;
    fs::create_dir_all(profile)?;
    let profile = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .share_mode(0)
        .open(profile.join("desktop.owner"))?;
    Ok(DesktopOwner {
        _installation: install,
        _profile: profile,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        process::Command,
        time::{Duration, Instant},
    };

    fn fixture() -> (std::path::PathBuf, std::path::PathBuf, String) {
        let id = crate::utils::database_io::unique_suffix();
        let root = std::env::temp_dir().join(format!("dsb-launch-{id}"));
        let profile = root.join("profile");
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("desktop.owner"), b"").unwrap();
        (root, profile, format!(r"\\.\pipe\dsb-launch-{id}"))
    }

    #[test]
    fn second_launch_activates_owner_and_returns_none() {
        let (root, profile, pipe) = fixture();
        let owner = acquire(&root, &profile).unwrap();
        let name = pipe.clone();
        let (ready, wait) = std::sync::mpsc::channel();
        let server = std::thread::spawn(move || {
            let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
            runtime.block_on(async {
                let mut server = listener(&name).unwrap();
                ready.send(()).unwrap();
                tokio::time::timeout(Duration::from_secs(10), async {
                    server.connect().await.unwrap();
                    peer(server.as_raw_handle(), true).unwrap();
                    assert_eq!(server.read_u8().await.unwrap(), 1);
                    server.write_u8(1).await.unwrap();
                    assert_eq!(server.read_u8().await.unwrap(), 0);
                }).await.unwrap();
            });
        });
        wait.recv_timeout(Duration::from_secs(5)).unwrap();
        assert!(launch_at(&root, &profile, || Ok(pipe)).unwrap().is_none());
        server.join().unwrap();
        assert!(acquire(&root, &profile).is_err());
        drop(owner);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn timeout_keeps_both_locks_and_explains_setup_retry() {
        let (root, profile, pipe) = fixture();
        let owner = acquire(&root, &profile).unwrap();
        let start = Instant::now();
        let message = launch_at(&root, &profile, || Ok(pipe)).err().expect("must refuse");
        assert!(start.elapsed() >= ACTIVATION_TIMEOUT);
        assert!(message.contains("wait for setup to finish and try again"));
        assert!(message.contains("system tray"));
        assert!(acquire(&root, &profile).is_err());
        drop(owner);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn busy_pipe_never_attempts_a_claim() {
        let (root, _, pipe) = fixture();
        let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let (_server, _client) = runtime.block_on(async {
            let server = listener(&pipe).unwrap();
            let client = tokio::net::windows::named_pipe::ClientOptions::new().open(&pipe).unwrap();
            server.connect().await.unwrap();
            (server, client)
        });
        assert!(matches!(activate_existing(&pipe, || panic!("busy pipe")), Activation::Busy));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn desktop_takes_both_locks_after_transient_owner_exits_without_a_pipe() {
        let id = crate::utils::database_io::unique_suffix();
        let root = std::env::temp_dir().join(format!("dsb-handoff-{id}"));
        let profile = root.join("profile");
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("desktop.owner"), b"").unwrap();
        // Setup holds only the installation marker on a clean machine.
        let helper = OpenOptions::new().read(true).share_mode(0)
            .open(root.join("desktop.owner")).unwrap();
        assert!(!profile.exists());
        let owner = launch_at(&root, &profile, || {
            profile.canonicalize()?;
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(200));
                drop(helper);
            });
            Ok(format!(r"\\.\pipe\dsb-handoff-{id}"))
        }).unwrap().expect("new desktop must own the installation");
        assert!(acquire(&root, &profile).is_err());
        drop(owner);
        drop(acquire(&root, &profile).unwrap());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn exclusive_across_processes_and_released_after_termination() {
        const KEY: &str = "DSB_TEST_OWNER_CHILD_ROOT";
        if let Some(dir) = std::env::var_os(KEY) {
            let root = Path::new(&dir);
            let _guard = acquire(root, &root.join("profile")).unwrap();
            fs::write(root.join("ready"), b"").unwrap();
            std::thread::sleep(Duration::from_secs(20));
            return;
        }
        let root = std::env::temp_dir().join(format!(
            "dsb-owner-{}",
            crate::utils::database_io::unique_suffix()
        ));
        let other = root.join("other");
        let profile = root.join("profile");
        fs::create_dir_all(&other).unwrap();
        for install in [&root, &other] {
            fs::write(install.join("desktop.owner"), b"").unwrap();
        }
        let mut child = Command::new(std::env::current_exe().unwrap())
            .arg("exclusive_across_processes_and_released_after_termination")
            .env(KEY, &root)
            .spawn()
            .unwrap();
        let deadline = Instant::now() + Duration::from_secs(10);
        while !root.join("ready").exists() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(20));
        }
        let blocked_install = acquire(&root, &root.join("another")).is_err();
        let blocked_profile = acquire(&other, &profile).is_err();
        let independent = acquire(&other, &root.join("another")).is_ok();
        child.kill().unwrap();
        child.wait().unwrap();
        assert!(root.join("ready").is_file());
        assert!(blocked_install && blocked_profile && independent);
        drop(acquire(&root, &profile).unwrap());
        fs::remove_dir_all(root).unwrap();
    }
}

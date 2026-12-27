//! Voluntary desktop exit. Updater restart and command-line maintenance are separate.
use super::{database_workspace, mysql_import::MYSQL_DATA_LOCK};
use crate::utils::{
    app_settings::{read_app_settings, set_quit_policy, QuitPolicy},
    database_lock::Guard,
    mysql_connection,
    paths::*,
    process,
};
use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        Mutex,
    },
    time::{Duration, Instant},
};
use tauri::{AppHandle, Emitter, Manager};

static REQUESTED: AtomicBool = AtomicBool::new(false);
// Hold the existing guard until process teardown, including Tauri's ExitRequested.
static EXIT: Mutex<Option<Guard<'static>>> = Mutex::new(None);

pub fn approved() -> bool {
    EXIT.lock().is_ok_and(|guard| guard.is_some())
}

#[derive(Debug, PartialEq, Eq)]
struct Running {
    apache: Vec<u32>,
    mysql: Vec<u32>,
}

fn running() -> Result<Running, String> {
    let base = get_installation_path();
    let batch = process::batch_find_processes_by_image(&["httpd.exe", "mysqld.exe"])?;
    let owned = |name, path: std::path::PathBuf| {
        let mut ids = process::owned_service_pids(&batch, name, &path).ok_or_else(|| {
            format!("Cannot verify {name} ownership. Check Services before quitting.")
        })?;
        ids.sort_unstable();
        Ok::<_, String>(ids)
    };
    Ok(Running {
        apache: owned("httpd.exe", get_apache_exe(&base))?,
        mysql: owned("mysqld.exe", get_mysqld_exe(&base))?,
    })
}

fn mysql_idle(owned: &[u32]) -> Result<(), String> {
    mysql_connection::verify_mysql_datadir().map_err(|_| {
        "Cannot verify the MySQL connection and data directory. MySQL was left running."
    })?;
    // Windows MySQL normally has both a supervisor and a server. Verify
    // the server's PID file under this profile instead of counting processes.
    let mut command = mysql_connection::mysql_command()?;
    command.arg("--raw");
    let pid_file = crate::utils::database_io::query(command, "SELECT @@pid_file;")?;
    let invalid = "The MySQL server identity changed. Check the data directory and service status.";
    let path = std::path::Path::new(pid_file.trim())
        .canonicalize()
        .map_err(|_| invalid)?;
    let data = user_mysql_data_dir().canonicalize().map_err(|_| invalid)?;
    if path.parent() != Some(data.as_path())
        || path.extension().and_then(|s| s.to_str()) != Some("pid")
    {
        return Err(invalid.into());
    }
    let pid = std::fs::read_to_string(path)
        .ok()
        .and_then(|p| p.trim().parse::<u32>().ok())
        .ok_or(invalid)?;
    if !owned.contains(&pid) {
        return Err(invalid.into());
    }
    let count = crate::utils::database_io::query(mysql_connection::mysql_command()?,
        "SELECT (SELECT COUNT(*) FROM information_schema.PROCESSLIST WHERE ID <> CONNECTION_ID() AND USER <> 'event_scheduler') + (SELECT COUNT(*) FROM information_schema.INNODB_TRX WHERE trx_mysql_thread_id <> CONNECTION_ID());")?;
    if count.trim() != "0" {
        return Err("MySQL has open connections or transactions. Finish your work and disconnect other clients before trying again.".into());
    }
    Ok(())
}

fn stop_apache(ids: &[u32]) -> Result<(), String> {
    use windows_sys::Win32::{
        Foundation::CloseHandle,
        System::Threading::{OpenEventW, SetEvent, EVENT_MODIFY_STATE},
    };
    let pid = std::fs::read_to_string(user_logs_dir().join("httpd.pid"))
        .ok()
        .and_then(|s| s.trim().parse::<u32>().ok())
        .filter(|p| ids.contains(p))
        .ok_or("Cannot verify the Apache parent for this profile. Check Services.")?;
    // Signal only the portable WinNT parent. Never target a Windows service by name.
    let name: Vec<_> = format!("ap{pid}_shutdown")
        .encode_utf16()
        .chain([0])
        .collect();
    unsafe {
        let event = OpenEventW(EVENT_MODIFY_STATE, 0, name.as_ptr());
        if event.is_null() {
            return Err("Apache shutdown event unavailable. Check Apache logs.".into());
        }
        let sent = SetEvent(event);
        CloseHandle(event);
        if sent == 0 {
            return Err("Apache declined shutdown. Check Apache logs.".into());
        }
    }
    Ok(())
}

// CIM may still list an exiting process after its executable path disappears.
// Retry observation only. Never repeat a stop request or treat unknown as stopped.
fn confirmed_snapshot(mut observe: impl FnMut() -> Result<Running, String>) -> Result<Running, String> {
    for _ in 0..2 {
        if let Ok(state) = observe() {
            return Ok(state);
        }
        std::thread::sleep(Duration::from_millis(300));
    }
    observe()
}

fn wait_stopped(service: &str) -> Result<Running, String> {
    let until = Instant::now() + Duration::from_secs(40);
    loop {
        std::thread::sleep(Duration::from_millis(400));
        let state = confirmed_snapshot(running)?;
        if (if service == "Apache" {
            &state.apache
        } else {
            &state.mysql
        })
        .is_empty()
        {
            return Ok(state);
        }
        if Instant::now() >= until {
            return Err(format!("{service} is still stopping. No server was forcibly terminated. Check Services and retry."));
        }
    }
}

fn graceful(state: &Running, progress: impl Fn(&str)) -> Result<(), String> {
    if !state.mysql.is_empty() {
        mysql_idle(&state.mysql)?;
    }
    if !state.apache.is_empty() {
        let _activity = crate::tray::ServiceActivity::stopping("Apache");
        progress("apache");
        stop_apache(&state.apache)?;
        if wait_stopped("Apache")?.mysql != state.mysql {
            return Err("MySQL changed while stopping Apache. Check Services and retry.".into());
        }
    }
    if !state.mysql.is_empty() {
        stop_verified_mysql(&state.mysql)?;
        if !wait_stopped("MySQL")?.apache.is_empty() {
            return Err("Apache restarted. Check Services and retry.".into());
        }
    }
    Ok(())
}

fn prompt(
    app: &AppHandle,
    state: &Running,
    hi: bool,
) -> Result<Option<(QuitPolicy, bool)>, String> {
    use windows_sys::Win32::UI::Controls::*;
    let _ = crate::tray::reveal(app);
    let window = app.get_webview_window("main").ok_or("Window unavailable")?;
    let wide = |en: &str, hindi: &str| {
        (if hi { hindi } else { en })
            .encode_utf16()
            .chain([0])
            .collect::<Vec<_>>()
    };
    let title = wide("DevStackBox", "DevStackBox");
    let instruction = wide("Quit DevStackBox?", "DevStackBox बंद करें?");
    let names = match (state.apache.is_empty(), state.mysql.is_empty()) {
        (true, _) => "MySQL",
        (_, true) => "Apache",
        _ => "Apache + MySQL",
    };
    let body = wide(
        &format!("Running: {names}\nStopping services interrupts local sites and database access."),
        &format!("चल रही सेवाएँ: {names}\nसेवाएँ रोकने से स्थानीय साइट और डेटाबेस का उपयोग बाधित होगा।"),
    );
    let stop = wide("Stop services and quit", "सेवाएँ रोककर बंद करें");
    let keep = wide("Keep services running and quit", "सेवाएँ चालू रखकर बंद करें");
    let remember = wide("Remember my choice", "मेरा विकल्प याद रखें");
    let buttons = [
        TASKDIALOG_BUTTON {
            nButtonID: 101,
            pszButtonText: stop.as_ptr(),
        },
        TASKDIALOG_BUTTON {
            nButtonID: 102,
            pszButtonText: keep.as_ptr(),
        },
    ];
    // All buffers and the parent remain alive for the synchronous dialog.
    unsafe {
        let mut config: TASKDIALOGCONFIG = std::mem::zeroed();
        config.cbSize = std::mem::size_of_val(&config) as u32;
        config.hwndParent = window.hwnd().map_err(|e| e.to_string())?.0;
        config.dwFlags =
            TDF_ALLOW_DIALOG_CANCELLATION | TDF_USE_COMMAND_LINKS | TDF_POSITION_RELATIVE_TO_WINDOW;
        config.dwCommonButtons = TDCBF_CANCEL_BUTTON;
        config.nDefaultButton = 2;
        config.pszWindowTitle = title.as_ptr();
        config.pszMainInstruction = instruction.as_ptr();
        config.pszContent = body.as_ptr();
        config.pszVerificationText = remember.as_ptr();
        config.cButtons = buttons.len() as u32;
        config.pButtons = buttons.as_ptr();
        let (mut choice, mut save) = (0, 0);
        if TaskDialogIndirect(&config, &mut choice, std::ptr::null_mut(), &mut save) < 0 {
            return Err("Could not display quit options. DevStackBox will stay open.".into());
        }
        Ok(match choice {
            101 => Some((QuitPolicy::Stop, save != 0)),
            102 => Some((QuitPolicy::Keep, save != 0)),
            _ => None,
        })
    }
}

fn stop_verified_mysql(ids: &[u32]) -> Result<(), String> {
    let _activity = crate::tray::ServiceActivity::stopping("MySQL");
    mysql_idle(ids)?;
    // Timeout applies to the admin client alone. Never kill the database server.
    let result = mysql_connection::mysqladmin_command()?
        .args(["--connect-timeout=5", "shutdown"])
        .output()
        .map_err(|_| "MySQL shutdown could not be confirmed. Check Services before retrying.")?;
    if !result.status.success() {
        return Err("MySQL did not confirm shutdown. Check Services and MySQL logs.".into());
    }
    Ok(())
}

pub(super) fn stop_mysql_only() -> Result<(), String> {
    let _guard = MYSQL_DATA_LOCK.try_lock()?;
    if database_workspace::has_pending_jobs() {
        return Err("Wait for database jobs to finish before stopping MySQL.".into());
    }
    let state = running()?;
    if !state.mysql.is_empty() {
        stop_verified_mysql(&state.mysql)?;
        wait_stopped("MySQL")?;
    }
    Ok(())
}

// Caller holds MYSQL_DATA_LOCK through handoff to the updater or CLI exit.
pub(crate) fn stop_for_update() -> Result<(), String> {
    if database_workspace::has_pending_jobs() {
        return Err("Wait for database jobs to finish before stopping services.".into());
    }
    graceful(&running()?, |_| {})
}

pub fn stop_for_maintenance() -> Result<(), String> {
    let _guard = MYSQL_DATA_LOCK.try_lock()?;
    stop_for_update()
}

fn decide(app: &AppHandle) -> Result<bool, String> {
    let guard = MYSQL_DATA_LOCK.try_lock().map_err(|_| {
        "A database or service operation is in progress. Wait for it to finish before quitting."
    })?;
    if database_workspace::has_pending_jobs() {
        return Err("A database job is still active.".into());
    }
    let settings = read_app_settings();
    let state = running()?;
    if !state.apache.is_empty() || !state.mysql.is_empty() {
        let (policy, save) = match settings.quit_policy {
            QuitPolicy::Ask => match prompt(app, &state, settings.language == "hi")? {
                Some(answer) => answer,
                None => return Ok(false),
            },
            other => (other, false),
        };
        if policy == QuitPolicy::Stop {
            if running()? != state {
                return Err("Services changed. Review their status and try again.".into());
            }
            graceful(&state, |stage| {
                let _ = app.emit("quit-progress", stage);
            })?;
        }
        if save {
            set_quit_policy(policy)?;
        }
    }
    *EXIT.lock().map_err(|_| "Exit unavailable")? = Some(guard);
    Ok(true)
}

pub fn request(app: &AppHandle) {
    if REQUESTED.swap(true, Ordering::AcqRel) {
        return;
    }
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let _ = app.emit("quit-progress", "checking");
        let result = decide(&app);
        if matches!(result, Ok(true)) {
            app.exit(0);
            return;
        }
        let _ = app.emit("quit-progress", "");
        if let Err(message) = result {
            let _ = crate::tray::reveal(&app);
            let mut dialog = rfd::MessageDialog::new()
                .set_title("DevStackBox")
                .set_description(message)
                .set_level(rfd::MessageLevel::Warning);
            if let Some(window) = app.get_webview_window("main") {
                dialog = dialog.set_parent(&window);
            }
            dialog.show();
        }
        REQUESTED.store(false, Ordering::Release);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transient_missing_path_requires_a_confirmed_snapshot() {
        let mut calls = 0;
        let state = confirmed_snapshot(|| {
            calls += 1;
            if calls == 1 {
                return Err("unknown".into());
            }
            Ok(Running { apache: vec![], mysql: vec![42] })
        }).unwrap();
        assert_eq!(state.mysql, vec![42]);
        assert_eq!(calls, 2);
        assert_eq!(confirmed_snapshot(|| Err("unknown".into())).unwrap_err(), "unknown");
    }
}

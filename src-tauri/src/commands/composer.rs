//! Managed Composer runs only for a local user action. No client-provided command,
//! executable, directory or additional arguments are accepted.
use crate::core::environment::{project_folder, ProjectPhp};
use crate::utils::{
    contained_process::{Command, Stdio},
    database_io::wait_bounded,
    paths::{active_php_dir, active_php_ini, get_installation_path, user_data_path},
    php_defaults::ini_argument,
};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};

const DIGEST: &str = "564e8ef1c09f08d3e3244b652e61379ee5153a8ea014debce0490ac9f81ec8de";
static CANCEL: AtomicBool = AtomicBool::new(false);

#[derive(Deserialize, Clone, Copy, PartialEq, Debug)]
#[serde(rename_all = "camelCase")]
pub enum Action {
    Version,
    Validate,
    Platform,
    Audit,
    Install,
}

impl Action {
    fn args(self) -> &'static [&'static str] {
        match self {
            Self::Version => &["--version"],
            Self::Validate => &["validate", "--no-check-publish"],
            Self::Platform => &["check-platform-reqs", "--lock"],
            Self::Audit => &["audit", "--locked"],
            Self::Install => &["install", "--prefer-dist", "--no-progress"],
        }
    }
}

static ACTIVE: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

struct Job;
impl Job {
    fn begin(id: String) -> Result<Self, String> {
        if id.len() != 36 || !id.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-') {
            return Err("Invalid Composer request.".into());
        }
        let mut active = ACTIVE.lock().map_err(|_| "Composer unavailable.")?;
        if active.is_some() {
            return Err("Composer is busy.".into());
        }
        CANCEL.store(false, Ordering::Release);
        *active = Some(id);
        Ok(Self)
    }
}
impl Drop for Job {
    fn drop(&mut self) {
        if let Ok(mut active) = ACTIVE.lock() {
            *active = None;
            CANCEL.store(false, Ordering::Release);
        }
    }
}

#[tauri::command]
pub fn cancel_composer(job_id: String) -> Result<(), String> {
    let active = ACTIVE.lock().map_err(|_| "Composer unavailable.")?;
    if active.as_ref() != Some(&job_id) {
        return Err("Composer request is no longer running.".into());
    }
    CANCEL.store(true, Ordering::Release);
    Ok(())
}

fn check_path(path: &Path) -> Result<(), String> {
    for part in path.ancestors() {
        let meta = fs::symlink_metadata(part).map_err(|_| "Cannot read the project path.")?;
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            if meta.file_attributes() & 0x400 != 0 {
                return Err(
                    "Composer requires a project path without symbolic links or junctions.".into(),
                );
            }
        }
        if meta.is_symlink() {
            return Err("Linked Composer paths are unsupported.".into());
        }
    }
    Ok(())
}

fn check_project(folder: &Path, action: Action) -> Result<bool, String> {
    if !folder.is_absolute() || !folder.is_dir() {
        return Err("Save a local project folder first.".into());
    }
    let manifest = folder.join("composer.json");
    if !manifest.is_file() {
        return Err("No composer.json in the saved project folder.".into());
    }
    check_path(&manifest)?;
    if action == Action::Install {
        use std::io::Read;
        let file = fs::File::open(&manifest).map_err(|_| "Cannot open composer.json.")?;
        let json: serde_json::Value = serde_json::from_reader(file.take(32 * 1024 * 1024))
            .map_err(|_| "Invalid composer.json. Validate the project first.")?;
        let config = &json["config"];
        for (key, allowed) in [("vendor-dir", "vendor"), ("bin-dir", "vendor/bin")] {
            if config.get(key).is_some_and(|v| v.as_str() != Some(allowed)) {
                return Err(
                    "Managed install requires the default vendor and bin directories.".into(),
                );
            }
        }
        if config.get("lock") == Some(&serde_json::Value::Bool(false)) {
            return Err("Managed install requires lockfile support.".into());
        }
    }
    let lock = folder.join("composer.lock");
    for file in [&lock, &folder.join("vendor"), &folder.join("vendor/bin")] {
        match fs::symlink_metadata(file) {
            Ok(_) => check_path(file)?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
            Err(_) => return Err("Cannot inspect the project dependencies.".into()),
        }
    }
    if matches!(action, Action::Platform | Action::Audit) && !lock.is_file() {
        return Err("This check requires composer.lock in the project folder.".into());
    }
    Ok(lock.is_file())
}

fn managed_command(runtime: &ProjectPhp, home: &Path, online: bool) -> Result<Command, String> {
    let system = PathBuf::from(std::env::var_os("SystemRoot").ok_or("Windows folder missing")?);
    let ini = ini_argument(&runtime.ini);
    if !ini.is_file() || !runtime.cli().is_file() {
        return Err("PHP or its configuration is missing.".into());
    }
    let mut cmd = Command::isolated(&runtime.cli(), home);
    for name in ["SystemRoot", "WINDIR", "TEMP", "TMP", "COMSPEC", "PATHEXT"] {
        if let Some(v) = std::env::var_os(name) {
            cmd.env(name, v);
        }
    }
    cmd.env(
        "PATH",
        std::env::join_paths([runtime.directory.clone(), system.join("System32"), system])
            .map_err(|_| "Invalid PHP path")?,
    )
    .env("PHPRC", &ini)
    .env("PHP_INI_SCAN_DIR", home.join("no-scan"))
    .env("NoDefaultCurrentDirectoryInExePath", "1")
    .env("COMPOSER_HOME", home)
    .env("COMPOSER_NO_INTERACTION", "1")
    .env("COMPOSER_ALLOW_SUPERUSER", "0")
    .arg("-c")
    .arg(&ini)
    .stdout(Stdio::piped())
    .stderr(Stdio::piped());
    if !online {
        cmd.env("COMPOSER_DISABLE_NETWORK", "1");
    }
    Ok(cmd)
}

fn project_revision(folder: &Path) -> Result<Vec<u8>, String> {
    use std::io::Read;
    let mut revision = Sha256::new();
    for name in ["composer.json", "composer.lock"] {
        let path = folder.join(name);
        if !path
            .try_exists()
            .map_err(|_| "Cannot inspect Composer files.")?
        {
            revision.update([0]);
            continue;
        }
        let mut file = fs::File::open(path)
            .map_err(|_| "Cannot read Composer files.")?
            .take(32 * 1024 * 1024 + 1);
        let mut digest = Sha256::new();
        let bytes =
            std::io::copy(&mut file, &mut digest).map_err(|_| "Cannot read Composer files.")?;
        if bytes > 32 * 1024 * 1024 {
            return Err("Composer file exceeds 32 MiB.".into());
        }
        revision.update([1]);
        revision.update(digest.finalize());
    }
    Ok(revision.finalize().to_vec())
}

fn confirm(question: String) -> bool {
    rfd::MessageDialog::new()
        .set_title("DevStackBox · Composer")
        .set_description(question)
        .set_buttons(rfd::MessageButtons::OkCancel)
        .show()
        == rfd::MessageDialogResult::Ok
}

fn execute(
    approve: impl FnOnce(String) -> bool,
    runtime: &ProjectPhp,
    folder: Option<&Path>,
    action: Action,
    home: &Path,
) -> Result<String, String> {
    let phar = get_installation_path().join("tools/composer/composer.phar");
    let bytes =
        fs::read(&phar).map_err(|_| "Managed Composer is missing. Repair the installation.")?;
    if format!("{:x}", Sha256::digest(bytes)) != DIGEST {
        return Err("Composer integrity check failed. Repair the installation.".into());
    }
    fs::create_dir_all(home).map_err(|_| "Cannot prepare Composer home.")?;
    check_path(home)?;
    let mut probe = managed_command(runtime, home, false)?;
    probe.args([
        "-r",
        "echo json_encode([PHP_VERSION,php_ini_loaded_file()]);",
    ]);
    let result = wait_bounded(
        probe.spawn().map_err(|_| "Cannot launch PHP.")?,
        Duration::from_secs(10),
        16384,
        Some(&CANCEL),
    )?;
    let (version, actual): (String, PathBuf) = serde_json::from_slice(&result.stdout)
        .map_err(|_| "PHP could not load the requested configuration.")?;
    if !result.status.success()
        || !result.stderr.is_empty()
        || actual.canonicalize().ok() != runtime.ini.canonicalize().ok()
        || !actual.is_file()
    {
        return Err("Check PHP startup errors and the selected configuration.".into());
    }
    let online = matches!(action, Action::Install | Action::Audit);
    if let Some(folder) = folder {
        let locked = check_project(folder, action)?;
        if online {
            let revision = project_revision(folder)?;
            let impact = match action {
                Action::Audit => "Send locked package names and versions to configured advisory providers?",
                _ if locked => "Download dependencies and modify vendor using composer.lock? Only continue for a trusted project.",
                _ => "Resolve new dependency versions, create composer.lock and modify vendor? Only continue for a trusted project.",
            };
            let question = format!("{impact}\n\n{}\nPHP {version}\nComposer {}\nPlugins and scripts are disabled. Cancellation does not undo changes.", folder.display(), action.args().join(" "));
            if !approve(question) {
                return Err("Composer command declined.".into());
            }
            if check_project(folder, action)? != locked || project_revision(folder)? != revision {
                return Err("Composer files changed. Review the project again.".into());
            }
        }
    } else if action != Action::Version {
        return Err("Select a project first.".into());
    }
    if CANCEL.load(Ordering::Acquire) {
        return Err("Composer operation cancelled.".into());
    }
    let mut cmd = managed_command(runtime, home, online)?;
    cmd.arg(ini_argument(&phar)).args([
        "--no-plugins",
        "--no-scripts",
        "--no-interaction",
        "--no-ansi",
    ]);
    if let Some(folder) = folder {
        cmd.arg("--working-dir").arg(ini_argument(folder));
    }
    cmd.args(action.args());
    let output = wait_bounded(
        cmd.spawn().map_err(|_| "Cannot start Composer.")?,
        Duration::from_secs(if online { 600 } else { 60 }),
        1024 * 1024,
        Some(&CANCEL),
    )
    .map_err(|_| {
        "Composer was interrupted or exceeded its limits. Check project files before retrying."
    })?;
    if !output.status.success() {
        return Err(match action {
            Action::Platform => "Platform requirements failed. Check the selected PHP version and installed extensions.",
            Action::Audit => "Audit did not pass. Check advisories and repository connectivity.",
            Action::Validate => "Validation failed. Check composer.json and its consistency with composer.lock.",
            Action::Install => "Install failed. Dependencies may be partially installed. Review the project before retrying.",
            Action::Version => "Cannot verify the bundled Composer version.",
        }.into());
    }
    if action == Action::Version && !output.stdout.starts_with(b"Composer version 2.11.4 ") {
        return Err("Unexpected bundled Composer version.".into());
    }
    Ok(format!(
        "Composer 2.11.4 · PHP {version} · {}",
        action.args().join(" ")
    ))
}

#[tauri::command]
pub async fn run_composer(
    job_id: String,
    project_id: Option<String>,
    action: Action,
) -> Result<String, String> {
    #[cfg(windows)]
    {
        #[link(name = "shell32")]
        extern "system" {
            fn IsUserAnAdmin() -> i32;
        }
        // Do not run third-party dependencies from an elevated desktop instance.
        if unsafe { IsUserAnAdmin() } != 0 {
            return Err(
                "Reopen DevStackBox without administrator privileges to use Composer.".into(),
            );
        }
    }
    let _site = super::ssl::SITE_LOCK
        .try_lock()
        .map_err(|_| "Another project operation is in progress.")?;
    let guard = super::mysql_import::MYSQL_DATA_LOCK.try_lock()?;
    let config = super::ssl::lock_configuration()?;
    let job = Job::begin(job_id)?;
    tauri::async_runtime::spawn_blocking(move || {
        let _hold = (guard, config, job);
        let (php, folder) = match project_id {
            Some(id) => {
                let site = super::vhosts::load_vhosts()?
                    .into_iter()
                    .find(|s| s.id == id && !id.is_empty())
                    .ok_or("Project not found.")?;
                (ProjectPhp::resolve(&site)?, Some(project_folder(&site)?))
            }
            None if action == Action::Version => (
                ProjectPhp {
                    directory: active_php_dir(),
                    ini: active_php_ini(),
                },
                None,
            ),
            _ => return Err("Choose a saved project.".into()),
        };
        execute(
            confirm,
            &php,
            folder.as_deref(),
            action,
            &user_data_path().join("composer-home"),
        )
    })
    .await
    .map_err(|_| "Composer worker stopped.".to_string())?
}

#[cfg(all(windows, test, debug_assertions))]
mod tests {
    use super::*;
    #[test]
    fn isolated_composer_uses_selected_ini_and_rejects_missing_inputs() {
        let root = std::env::temp_dir().join(format!(
            "dsb composer परीक्षण {}",
            crate::utils::database_io::unique_suffix()
        ));
        let project = root.join("project");
        fs::create_dir_all(&project).unwrap();
        let directory = get_installation_path().join("php/8.3");
        let ini = root.join("php.ini");
        fs::write(
            &ini,
            format!(
                "extension_dir={:?}\nextension=openssl\n",
                directory.join("ext").to_string_lossy().replace('\\', "/")
            ),
        )
        .unwrap();
        let runtime = ProjectPhp { directory, ini };
        let home = root.join("home");
        assert!(check_project(&project, Action::Validate).is_err());
        let old = "a".repeat(36);
        let new = "b".repeat(36);
        drop(Job::begin(old.clone()).unwrap());
        let job = Job::begin(new.clone()).unwrap();
        assert!(cancel_composer(old).is_err());
        assert!(!CANCEL.load(Ordering::Acquire));
        cancel_composer(new).unwrap();
        assert!(CANCEL.load(Ordering::Acquire));
        drop(job);
        for key in ["vendor-dir", "bin-dir"] {
            fs::write(
                project.join("composer.json"),
                serde_json::json!({"config":{(key):"../outside"}}).to_string(),
            )
            .unwrap();
            assert!(check_project(&project, Action::Install).is_err());
        }
        fs::write(project.join("composer.json"),r#"{"name":"devstackbox/fixture","description":"Test","license":"MIT","require":{"php":">=8.2"},"scripts":{"pre-command-run":"echo unexpected > ran.txt"}}"#).unwrap();
        assert!(check_project(&project, Action::Platform).is_err());
        assert!(execute(confirm, &runtime, None, Action::Version, &home)
            .unwrap()
            .contains("PHP 8.3."));
        execute(confirm, &runtime, Some(&project), Action::Validate, &home).unwrap();
        assert!(
            execute(|_| false, &runtime, Some(&project), Action::Install, &home)
                .unwrap_err()
                .contains("declined")
        );
        assert!(!project.join("composer.lock").exists());
        assert!(execute(
            |_| {
                fs::write(project.join("composer.json"), "{}").unwrap();
                true
            },
            &runtime,
            Some(&project),
            Action::Install,
            &home
        )
        .unwrap_err()
        .contains("changed"));
        fs::write(project.join("composer.json"),r#"{"name":"devstackbox/fixture","description":"Test","license":"MIT","repositories":[{"packagist.org":false}],"require":{"php":">=8.2"},"scripts":{"post-update-cmd":"echo unexpected > ran.txt"}}"#).unwrap();
        execute(
            |q| q.contains("create composer.lock"),
            &runtime,
            Some(&project),
            Action::Install,
            &home,
        )
        .unwrap();
        assert!(project.join("composer.lock").is_file());
        assert!(!project.join("ran.txt").exists());
        execute(confirm, &runtime, Some(&project), Action::Platform, &home).unwrap();
        execute(
            |q| q.contains("using composer.lock"),
            &runtime,
            Some(&project),
            Action::Install,
            &home,
        )
        .unwrap();
        let original = project_revision(&project).unwrap();
        fs::write(project.join("composer.json"), "{}").unwrap();
        assert_ne!(original, project_revision(&project).unwrap());
        assert!(!project.join("ran.txt").exists());
        assert!(project.join("composer.lock").is_file());
        assert!(serde_json::from_str::<Action>(r#""update""#).is_err());
        fs::remove_dir_all(root).unwrap();
    }
}

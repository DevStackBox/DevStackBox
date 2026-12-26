//! A client can propose one typed action. Only the local settings command executes it.
use super::*;
use crate::commands::{
    apache, composer, database_workspace, logs, mysql, php, projects, system, vhosts,
};
use tokio::sync::oneshot;

const ACTIONS: &[&str] = &[
    "start",
    "stop",
    "restart",
    "ports",
    "apache_config",
    "log_summary",
    "live_check",
    "project_php",
    "composer",
    "extensions",
    "extension_on",
    "extension_off",
    "download_php",
    "database_schema",
    "create_database",
    "backup_database",
    "php_limits",
    "apply_import_limits",
    "register_project",
    "project_https",
    "open_workflow",
];
const WORKFLOWS: &[&str] = &[
    "projects",
    "https",
    "php_ini",
    "database_users",
    "import",
    "export",
    "restore",
];

pub(super) fn schema() -> Value {
    json!({"name":"request_local_action","description":"Supply a unique request_id (32 lowercase hex digits) per intended action. Reuse it on retries. Never retry uncertain outcomes automatically. Requires Local MCP action permission and one-time approval in Settings within 60s. target: apache/mysql for start/stop/restart, apache/mysql/php for log_summary, shared project ID for live_check/project_php/composer, PHP branch (8.2-8.5) for extensions/extension_on/extension_off/download_php, database name for database_schema/create_database/backup_database. No target for ports/apache_config/php_limits/apply_import_limits. register_project target is a new .test hostname, local user selects a folder. project_https target is a shared project ID to enable HTTPS. value: branch or default for project_php, validate/platform/install for composer, extension name for extension_on/off. open_workflow target: projects, https, php_ini, database_users, import, export or restore. Opens a local form only, user must finish it.","inputSchema":{"type":"object","properties":{"request_id":{"type":"string","pattern":"^[0-9a-f]{32}$"},"action":{"type":"string","enum":ACTIONS},"target":{"type":"string","maxLength":128},"value":{"type":"string","maxLength":64}},"required":["action","request_id"],"additionalProperties":false}})
}
pub(super) fn matches_request(m: &Value) -> bool {
    m["jsonrpc"] == "2.0"
        && (m["id"].is_string() || m["id"].is_i64())
        && m["method"] == "tools/call"
        && m["params"]["name"] == "request_local_action"
}

#[derive(serde::Deserialize, serde::Serialize, Clone)]
#[serde(deny_unknown_fields)]
struct Proposal {
    request_id: String,
    action: String,
    #[serde(default)]
    target: String,
    #[serde(default)]
    value: String,
}
fn branch(s: &str) -> bool {
    matches!(s, "8.2" | "8.3" | "8.4" | "8.5")
}
impl Proposal {
    fn validate(&self, g: &Grant) -> Option<Value> {
        let (a, t, v) = (
            self.action.as_str(),
            self.target.as_str(),
            self.value.as_str(),
        );
        if self.request_id.len() != 32
            || !self
                .request_id
                .bytes()
                .all(|b| matches!(b,b'0'..=b'9'|b'a'..=b'f'))
            || !g.actions
            || t.len() > 128
            || v.len() > 64
            || !t
                .bytes()
                .chain(v.bytes())
                .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
        {
            return None;
        }
        let none = v.is_empty();
        let ok = match a {
            "start" | "stop" | "restart" => g.stack && matches!(t, "apache" | "mysql") && none,
            "ports" | "apache_config" => g.stack && t.is_empty() && none,
            "log_summary" => g.stack && matches!(t, "apache" | "mysql" | "php") && none,
            "php_limits" | "apply_import_limits" => g.runtimes && t.is_empty() && none,
            "register_project" => {
                g.stack
                    && none
                    && t.ends_with(".test")
                    && vhosts::normalize_domain(t).as_deref() == Ok(t)
            }
            "project_php" | "project_https" | "composer" | "live_check" => {
                let site = authorized_site(Some(g), t)?;
                if site.id == "localhost"
                    || !(match a {
                        "project_php" => g.runtimes && (branch(v) || v == "default"),
                        "composer" => {
                            g.runtimes && matches!(v, "validate" | "platform" | "install")
                        }
                        "project_https" => g.stack && none,
                        _ => none,
                    })
                {
                    return None;
                }
                return serde_json::to_value(site).ok();
            }
            "extensions" | "download_php" => g.runtimes && branch(t) && none,
            "extension_on" | "extension_off" => {
                g.runtimes
                    && branch(t)
                    && matches!(
                        v,
                        "curl"
                            | "gd"
                            | "intl"
                            | "mysqli"
                            | "pdo_mysql"
                            | "zip"
                            | "mbstring"
                            | "fileinfo"
                            | "exif"
                            | "openssl"
                            | "soap"
                            | "sodium"
                            | "sqlite3"
                            | "pdo_sqlite"
                    )
            }
            "database_schema" | "create_database" | "backup_database" => {
                none && !t.is_empty()
                    && t.len() <= 64
                    && t.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
                    && !matches!(
                        t.to_ascii_lowercase().as_str(),
                        "sys" | "mysql" | "information_schema" | "performance_schema"
                    )
            }
            "open_workflow" => none && WORKFLOWS.contains(&t),
            _ => false,
        };
        ok.then_some(Value::Null)
    }
}
// Only local approval can create a receipt. Never persist the invitation,
// arguments, result data or credentials. An unfinished receipt blocks replay.
fn receipts() -> std::path::PathBuf {
    crate::utils::paths::user_data_path().join("mcp-receipts-v1")
}

fn reserve(dir: &std::path::Path, p: &Proposal) -> io::Result<std::fs::File> {
    use std::io::Write;
    std::fs::create_dir_all(dir)?;
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(dir.join(&p.request_id))?;
    f.write_all(b"started\n")?;
    f.sync_all()?;
    Ok(f)
}

fn previous(dir: &std::path::Path, p: &Proposal) -> Option<&'static str> {
    use std::io::Read;
    let mut bytes = [0; 32];
    match std::fs::File::open(dir.join(&p.request_id)) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return None,
        Ok(mut f) => {
            let count = f.read(&mut bytes).unwrap_or(0);
            match &bytes[..count] {
                b"started\ncompleted\n" => return Some("Request ID already completed. No action repeated."),
                b"started\nfailed\n" => return Some("Request ID already failed. Check for partial changes before doing anything else."),
                _ => (),
            }
        }
        _ => (),
    }
    Some("Request ID in use or outcome unknown. Check DevStackBox. Do not retry automatically.")
}

pub(super) struct Pending {
    pub(super) preview: Value,
    deadline: Instant,
    proposal: Proposal,
    site: Value,
    answer: oneshot::Sender<Value>,
}

pub(super) async fn request(id: &str, msg: &Value, app: Option<&tauri::AppHandle>) -> Value {
    let response = |error: bool, data: Value| json!({"jsonrpc":"2.0","id":msg["id"],"result":{"isError":error,"content":[{"type":"text","text":data.to_string()}]}});
    let denied = || {
        response(true,json!("Unavailable, declined or expired. Check Local MCP permissions and review in Settings. Do not retry automatically."))
    };
    let Some(app) = app else { return denied() };
    let Ok(p) = serde_json::from_value::<Proposal>(msg["params"]["arguments"].clone()) else {
        return denied();
    };
    let Ok(token) = random_id() else {
        return denied();
    };
    let (tx, rx) = oneshot::channel();
    {
        let Ok(mut sessions) = SESSIONS.lock() else {
            return denied();
        };
        let Some(s) = sessions.get_mut(id) else {
            return denied();
        };
        let Some(site) = s.grant.as_ref().and_then(|g| p.validate(g)) else {
            return denied();
        };
        if let Some(reason) = previous(&receipts(), &p) {
            return response(true, json!(reason));
        }
        let preview = json!({"token":token,"action":p.action,"target":p.target,"value":p.value,"hostname":site["domain"],"folder":site["project_root"]});
        s.pending = Some(Pending {
            preview,
            proposal: p,
            site,
            deadline: Instant::now() + Duration::from_secs(60),
            answer: tx,
        });
    }
    let _ = app.emit("mcp-changed", ());
    // Expire only the approval window. An approved job can take longer.
    tokio::pin!(rx);
    let answer = tokio::select! {
    a=&mut rx=>a,
    _=tokio::time::sleep(Duration::from_secs(60))=>{
    if let Ok(mut sessions)=SESSIONS.lock(){if let Some(s)=sessions.get_mut(id){s.pending.take();}}
    let _=app.emit("mcp-changed",());
    rx.await
    }};
    match answer {
        Ok(data) => response(data["error"].is_string(), data),
        Err(_) => denied(),
    }
}

#[tauri::command]
pub async fn mcp_decide(
    app: tauri::AppHandle,
    id: String,
    token: String,
    approve: bool,
) -> Result<(), String> {
    if !super::RELEASE_ENABLED {
        return Err("Local MCP is not available in this release.".into());
    }
    let pending = {
        let mut sessions = SESSIONS.lock().map_err(|_| "Unavailable")?;
        let s = sessions.get_mut(&id).ok_or("Disconnected")?;
        let g = s.grant.as_ref().ok_or("Not authorized")?;
        let p = s
            .pending
            .as_ref()
            .filter(|p| p.preview["token"] == token)
            .ok_or("Request changed")?;
        if !approve {
            s.pending.take();
            return Ok(());
        }
        if Instant::now() >= p.deadline
            || p.answer.is_closed()
            || p.proposal.validate(g).as_ref() != Some(&p.site)
        {
            s.pending.take();
            return Err("Request expired or project changed.".into());
        }
        s.pending.take().ok_or("Request unavailable")?
    };
    let _ = app.emit("mcp-changed", ());
    use std::io::Write;
    let mut receipt = reserve(&receipts(), &pending.proposal)
        .map_err(|_| "Duplicate request or receipt storage unavailable. No action started.")?;
    let result = execute(&app, pending.proposal, pending.site).await;
    let status: &[u8] = if result.is_ok() {
        b"completed\n"
    } else {
        b"failed\n"
    };
    receipt
        .write_all(status)
        .and_then(|_| receipt.sync_all())
        .map_err(|_| "Could not record outcome. Check DevStackBox before continuing.")?;
    let reply = match &result {
        Ok(v) if v.to_string().len() < 24000 => v.clone(),
        Ok(_) => json!({"error":"Result too large. Review in DevStackBox."}),
        Err(_) => json!({"error":"Operation failed. Check DevStackBox before retrying."}),
    };
    let _ = pending.answer.send(reply);
    result.map(|_| ())
}
async fn execute(app: &tauri::AppHandle, p: Proposal, site: Value) -> Result<Value, String> {
    let Proposal {
        action,
        target: t,
        value: v,
        ..
    } = p;
    match action.as_str() {
        "start" | "stop" | "restart" => {
            if action != "start" {
                if t == "mysql" {
                    mysql::stop_mysql().await?;
                } else {
                    apache::stop_apache().await?;
                }
            }
            if action != "stop" {
                if t == "mysql" {
                    mysql::start_mysql().await?;
                } else {
                    apache::start_apache().await?;
                }
            }
            crate::tray::refresh_tray_status(app).await;
        }
        "php_limits" => {
            let ini = std::fs::read_to_string(crate::utils::paths::active_php_ini())
                .map_err(|_| "Cannot read php.ini")?;
            let mut limits = json!({});
            for key in [
                "upload_max_filesize",
                "post_max_size",
                "max_execution_time",
                "max_input_time",
                "memory_limit",
            ] {
                if let Some(value) = crate::utils::php_ini_import::read_ini_directive(&ini, key) {
                    if value.len() <= 12
                        && value
                            .bytes()
                            .all(|b| b.is_ascii_digit() || b"-KMGkmg".contains(&b))
                    {
                        limits[key] = json!(value);
                    }
                }
            }
            return Ok(limits);
        }
        "apply_import_limits" => {
            let _guard = crate::commands::mysql_import::MYSQL_DATA_LOCK.try_lock()?;
            crate::commands::config::backup_config("php".into()).await?;
            crate::commands::mysql_import::apply_php_recommended_import_limits().await?;
        }
        "register_project" => {
            let root = projects::choose_project_folder()
                .await?
                .ok_or("Cancelled")?;
            let web = projects::suggest_document_root(root.clone()).await?;
            let approved=rfd::AsyncMessageDialog::new().set_title("Register local website")
                .set_description(format!("Serve {web} as {t}? Only select a public web folder. This may update local hosts and Apache configuration."))
                .set_buttons(rfd::MessageButtons::YesNo).show().await;
            if approved != rfd::MessageDialogResult::Yes {
                return Err("Cancelled".into());
            }
            vhosts::add_vhost(t, web, Some(false), None, Some(root), None).await?;
        }
        "project_https" => {
            let site: vhosts::VhostEntry =
                serde_json::from_value(site).map_err(|_| "Project unavailable")?;
            vhosts::add_vhost(
                site.domain.clone(),
                site.doc_root,
                Some(true),
                Some(site.aliases),
                Some(site.project_root),
                Some(site.domain),
            )
            .await?;
        }
        "ports" => {
            use crate::utils::config_ports::*;
            let check = |port: u16| json!({"port":port,"loopback_bind_available":std::net::TcpListener::bind(("127.0.0.1",port)).is_ok()});
            return Ok(json!({"apache":check(apache_listen_port()),"mysql":check(mysql_port())}));
        }
        "apache_config" => {
            system::test_apache_config().await?;
        }
        "log_summary" => {
            let tail = logs::get_service_logs(t, None).await?.to_ascii_lowercase();
            return Ok(
                json!({"sample":"recent log keyword counts","error_count":tail.matches("error").count(),"warning":tail.matches("warn").count(),"fatal":tail.matches("fatal").count(),"denied":tail.matches("denied").count()}),
            );
        }
        "live_check" => {
            let d = projects::get_project_diagnostics(t).await?;
            return Ok(
                json!({"http_status":d.website_status,"trusted":d.https.trusted,"folder_warning":d.folder_message.is_some(),"configuration_warning_count":d.configuration_warnings.len()}),
            );
        }
        "project_php" => vhosts::set_project_php_version(t, (v != "default").then_some(v)).await?,
        "composer" => {
            let task = match v.as_str() {
                "validate" => composer::Action::Validate,
                "platform" => composer::Action::Platform,
                "install" => composer::Action::Install,
                _ => return Err("Unsupported Composer operation".into()),
            };
            composer::run_composer(random_id()?[..36].into(), Some(t), task).await?;
        }
        "extensions" => return Ok(json!(php::list_php_extensions(t).await?)),
        "extension_on" | "extension_off" => {
            php::toggle_php_extension(t, v, action == "extension_on").await?;
        }
        "download_php" => {
            php::download_php_version(app.clone(), t).await?;
        }
        "database_schema" => {
            let _guard = crate::commands::mysql_import::MYSQL_DATA_LOCK.try_lock()?;
            let mut info = database_workspace::database_details(t).await?;
            info.as_object_mut().ok_or("No schema")?.remove("access");
            return Ok(info);
        }
        "create_database" => {
            mysql::create_mysql_database(t).await?;
        }
        "backup_database" => {
            mysql::backup_mysql_database_named(t).await?;
        }
        "open_workflow" => {
            return Ok(
                json!({"status":"User must complete the requested workflow in DevStackBox. No changes made."}),
            )
        }
        _ => return Err("Unsupported action".into()),
    }
    Ok(json!({"status":"completed"}))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn duplicate_actions_remain_blocked_across_reopen() {
        use std::io::Write;
        let dir = std::env::temp_dir().join(random_id().unwrap());
        let p = Proposal {
            request_id: "a".repeat(32),
            action: "stop".into(),
            target: "mysql".into(),
            value: String::new(),
        };
        assert!(previous(&dir, &p).is_none());
        let mut f = reserve(&dir, &p).unwrap();
        assert!(reserve(&dir, &p).is_err());
        assert!(previous(&dir, &p).unwrap().contains("unknown"));
        f.write_all(b"completed\n").unwrap();
        drop(f);
        assert!(previous(&dir, &p).unwrap().contains("completed"));
        assert!(reserve(&dir, &p).is_err());
        std::fs::remove_file(dir.join(&p.request_id)).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn scoped_actions() {
        let mut g = Grant {
            actions: false,
            stack: true,
            runtimes: true,
            projects: BTreeMap::new(),
        };
        let allowed = |g: &Grant, a: &str, t: &str, v: &str| {
            Proposal {
                request_id: "a".repeat(32),
                action: a.into(),
                target: t.into(),
                value: v.into(),
            }
            .validate(g)
            .is_some()
        };
        assert!(!allowed(&g, "stop", "mysql", ""));
        g.actions = true;
        for invalid in ["", "../escape", &"A".repeat(32), &"a".repeat(33)] {
            let p = Proposal {
                request_id: invalid.into(),
                action: "stop".into(),
                target: "mysql".into(),
                value: String::new(),
            };
            assert!(p.validate(&g).is_none());
        }
        assert!(allowed(&g, "stop", "mysql", ""));
        assert!(allowed(&g, "database_schema", "shop", ""));
        assert!(!allowed(&g, "database_schema", "MySQL", ""));
        assert!(!allowed(&g, "create_database", "x; DROP", ""));
        assert!(!allowed(&g, "composer", "unknown", "install"));
        assert!(!allowed(&g, "download_php", "8.1", ""));
        assert!(!allowed(&g, "extension_on", "8.3", "ffi"));
        assert!(!allowed(&g, "stop", "mysql", "force"));
        g.stack = false;
        assert!(!allowed(&g, "stop", "mysql", ""));
        assert!(serde_json::from_value::<Proposal>(json!({"action":"ports","cmd":"x"})).is_err());
    }
}

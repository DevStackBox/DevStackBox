//! Attended, session-only MCP. No TCP listener, persistent grant or shell.
use serde_json::{json, Value};
use std::{
    collections::BTreeMap,
    io,
    os::windows::io::AsRawHandle,
    sync::{LazyLock, Mutex},
    time::{Duration, Instant},
};
use tauri::Emitter;
use tokio::{
    io::{AsyncBufReadExt, AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, BufReader},
    net::windows::named_pipe::ClientOptions,
    sync::watch,
};
#[cfg(test)]
use tokio::net::windows::named_pipe::ServerOptions;
pub mod actions;
const LIMIT: usize = 65536;

/// Local MCP is withheld from this release.
///
/// Stage F's durable replay protection and editor identity are still
/// unqualified (plan sections 11, 19 and 22), and the action surface reaches
/// database creation and certificate trust.  While this is false every command
/// below refuses, so no pipe is created, no invitation is issued and no grant
/// can exist.  To re-enable, set this to true AND set `MCP_RELEASE_ENABLED` in
/// `src/lib/release.ts` so the settings tab reappears.
pub const RELEASE_ENABLED: bool = false;

/// Uniform refusal so a disabled build never half-answers.
fn withheld<T>() -> Result<T, String> {
    Err("Local MCP is not available in this release.".into())
}
struct Session {
    expires: Instant,
    pid: Option<u32>,
    stop: watch::Sender<bool>,
    pending: Option<actions::Pending>,
    grant: Option<Grant>,
}
#[derive(Clone)]
struct Grant {
    actions: bool,
    stack: bool,
    runtimes: bool,
    projects: BTreeMap<String, String>,
}
static SESSIONS: LazyLock<Mutex<BTreeMap<String, Session>>> = LazyLock::new(Default::default);

fn random_id() -> Result<String, String> {
    use windows_sys::Win32::Security::Cryptography::*;
    let mut bytes = [0u8; 24];
    // SAFETY: caller-owned writable buffer of exactly the supplied length.
    if unsafe {
        BCryptGenRandom(
            std::ptr::null_mut(),
            bytes.as_mut_ptr(),
            24,
            BCRYPT_USE_SYSTEM_PREFERRED_RNG,
        )
    } != 0
    {
        return Err("Cannot create invitation".into());
    }
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}
fn pipe(id: &str) -> String {
    format!(r"\\.\pipe\DevStackBox-mcp-v1-{id}")
}
fn denied() -> io::Error {
    io::ErrorKind::PermissionDenied.into()
}

use crate::core::local_pipe::peer;
async fn frame<R: AsyncRead + Unpin>(input: &mut R) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    loop {
        match input.read_u8().await? {
            b'\n' => return Ok(bytes),
            b if bytes.len() < LIMIT => bytes.push(b),
            _ => return Err(io::ErrorKind::InvalidData.into()),
        }
    }
}
async fn send<W: AsyncWrite + Unpin>(out: &mut W, bytes: &[u8]) -> io::Result<()> {
    if bytes.len() > LIMIT {
        return Err(denied());
    }
    out.write_all(bytes).await?;
    out.write_all(b"\n").await?;
    out.flush().await
}
pub fn relay(id: Option<&String>) -> i32 {
    let Some(id) = id.filter(|s| s.len() == 48 && s.bytes().all(|b| b.is_ascii_hexdigit())) else {
        return 2;
    };
    let Ok(runtime) = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    else {
        return 1;
    };
    let result: io::Result<()> = runtime.block_on(async {
        let client = ClientOptions::new().open(pipe(id))?;
        peer(client.as_raw_handle(), false)?;
        let (read, mut write) = tokio::io::split(client);
        let mut input = BufReader::new(tokio::io::stdin());
        let mut output = tokio::io::stdout();
        let mut read = BufReader::new(read);
        tokio::select! {
            r=async{loop{send(&mut write,&frame(&mut input).await?).await?}}=>r,
            r=async{loop{send(&mut output,&frame(&mut read).await?).await?}}=>r
        }
    });
    runtime.shutdown_background();
    match result {
        Ok(()) => 0,
        Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => 0,
        _ => 1,
    }
}
fn projects() -> Result<Vec<crate::commands::vhosts::VhostEntry>, String> {
    if !crate::utils::paths::user_data_path()
        .join("config/vhosts.json")
        .is_file()
    {
        return Ok(vec![]);
    }
    crate::commands::vhosts::load_vhosts().map_err(|_| "Project list unavailable".into())
}
#[tauri::command]
pub fn mcp_state() -> Result<Value, String> {
    if !RELEASE_ENABLED {
        return withheld();
    }
    let sites = projects()?
        .into_iter()
        .map(|p| json!({"id":p.id,"domain":p.domain}))
        .collect::<Vec<_>>();
    let sessions = SESSIONS.lock().map_err(|_| "MCP unavailable")?;
    Ok(
        json!({"projects":sites,"sessions":sessions.iter().map(|(id,s)|json!({"id":id,"pid":s.pid,"approved":s.grant.is_some(),"actions":s.grant.as_ref().is_some_and(|g|g.actions),"pending":s.pending.as_ref().map(|p| &p.preview),"stack":s.grant.as_ref().is_some_and(|g|g.stack),"runtimes":s.grant.as_ref().is_some_and(|g|g.runtimes),"projects":s.grant.as_ref().map(|g|g.projects.values().collect::<Vec<_>>())})).collect::<Vec<_>>() }),
    )
}
pub(crate) fn has_sessions() -> bool {
    if !RELEASE_ENABLED {
        return false;
    }
    SESSIONS.lock().is_ok_and(|s| !s.is_empty())
}
#[tauri::command]
pub fn mcp_revoke(id: Option<String>) -> Result<(), String> {
    if !RELEASE_ENABLED {
        return withheld();
    }
    revoke_session(id)
}

fn revoke_session(id: Option<String>) -> Result<(), String> {
    let mut sessions = SESSIONS.lock().map_err(|_| "MCP unavailable")?;
    sessions.retain(|k, s| {
        if id.as_ref().is_none_or(|v| v == k) {
            let _ = s.stop.send(true);
            false
        } else {
            true
        }
    });
    Ok(())
}
#[tauri::command]
pub fn mcp_review(
    id: String,
    stack: bool,
    runtimes: bool,
    actions: Option<bool>,
    selected: BTreeMap<String, String>,
) -> Result<(), String> {
    if !RELEASE_ENABLED {
        return withheld();
    }
    review_session(id, stack, runtimes, actions, selected)
}

fn review_session(
    id: String,
    stack: bool,
    runtimes: bool,
    actions: Option<bool>,
    selected: BTreeMap<String, String>,
) -> Result<(), String> {
    if (!stack && !runtimes && selected.is_empty() && actions != Some(true)) || selected.len() > 50 {
        return Err("Select permissions for up to 50 projects".into());
    }
    let sites = projects()?;
    if selected
        .iter()
        .any(|(id, host)| !sites.iter().any(|s| &s.id == id && &s.domain == host))
    {
        return Err("Projects changed. Refresh and review again.".into());
    }
    let mut sessions = SESSIONS.lock().map_err(|_| "MCP unavailable")?;
    let s = sessions.get_mut(&id).ok_or("Connection closed")?;
    if s.grant.is_some() || s.pid.is_none() || Instant::now() >= s.expires {
        return Err("Request unavailable".into());
    }
    s.grant = Some(Grant {
        actions: actions.unwrap_or(false),
        stack,
        runtimes,
        projects: selected,
    });
    Ok(())
}
fn listener(id: &str) -> io::Result<tokio::net::windows::named_pipe::NamedPipeServer> {
    crate::core::local_pipe::listener(&pipe(id))
}
#[tauri::command]
pub async fn mcp_invite(app: tauri::AppHandle) -> Result<Value, String> {
    if !RELEASE_ENABLED {
        return withheld();
    }
    invite(Some(app))
}
fn invite(app: Option<tauri::AppHandle>) -> Result<Value, String> {
    let id = random_id()?;
    let path = std::env::current_exe().map_err(|_| "Application path unavailable")?;
    let config = json!({"mcpServers":{"devstackbox":{"command":path,"args":["--mcp-stdio",id]}}});
    let (stop, mut revoked) = watch::channel(false);
    let expires = Instant::now() + Duration::from_secs(120);
    let server = listener(&id).map_err(|_| "Cannot create local connection")?;
    {
        let mut sessions = SESSIONS.lock().map_err(|_| "MCP unavailable")?;
        if sessions.len() >= 4 {
            return Err("Disconnect an existing session first".into());
        }
        sessions.insert(
            id.clone(),
            Session {
                expires,
                pid: None,
                stop,
                pending: None,
                grant: None,
            },
        );
    }
    if let Some(a) = &app {
        crate::tray::sync_mcp(a);
    }
    tauri::async_runtime::spawn(async move {
        let revoked_copy = revoked.clone();
        let work = async {
            server.connect().await?;
            let pid = peer(server.as_raw_handle(), true)?;
            SESSIONS
                .lock()
                .map_err(|_| denied())?
                .get_mut(&id)
                .ok_or_else(denied)?
                .pid = Some(pid);
            if let Some(a) = &app {
                let _ = a.emit("mcp-changed", ());
            }
            let (read, mut write) = tokio::io::split(server);
            let mut input = BufReader::new(read);
            let mut phase = 0;
            let mut budget = 0;
            let mut window = Instant::now();
            loop {
                let request = frame(&mut input).await?;
                if window.elapsed() >= Duration::from_secs(1) {
                    window = Instant::now();
                    budget = 0
                }
                budget += 1;
                if budget > 64 {
                    return Err(denied());
                }
                let grant = SESSIONS
                    .lock()
                    .map_err(|_| denied())?
                    .get(&id)
                    .ok_or_else(denied)?
                    .grant
                    .clone();
                let msg: Value = serde_json::from_slice(&request).map_err(|_| denied())?;
                if phase == 2 && actions::matches_request(&msg) {
                    // One outstanding action per connection. Disconnect, cancellation or
                    // pipelined input invalidates an unanswered local confirmation.
                    let value = tokio::select! {
                        biased;
                        _ = AsyncBufReadExt::fill_buf(&mut input) => return Err(denied()),
                        result = actions::request(&id, &msg, app.as_ref()) => result,
                    };
                    if *revoked_copy.borrow() {return Err(denied());}
                    send(&mut write, &serde_json::to_vec(&value)?).await?;
                    continue;
                }
                if let Some(value) = reply(&mut phase, msg, grant.as_ref(), || {
                    app.as_ref()
                        .and_then(crate::tray::mcp_snapshot)
                        .or_else(|| {
                            if cfg!(test) {
                                Some(json!({"mock":true}))
                            } else {
                                None
                            }
                        })
                }) {
                    if *revoked_copy.borrow() {
                        return Err(denied());
                    }
                    send(&mut write, &serde_json::to_vec(&value)?).await?;
                }
            }
            #[allow(unreachable_code)]
            Ok::<(), io::Error>(())
        };
        let expiry = async {
            tokio::time::sleep_until(expires.into()).await;
            let approved = SESSIONS
                .lock()
                .ok()
                .is_some_and(|s| s.get(&id).is_some_and(|s| s.grant.is_some()));
            if approved {
                tokio::time::sleep(Duration::from_secs(3480)).await
            }
        };
        tokio::select! {biased; _=revoked.changed()=>(),_=expiry=>(),_=work=>()}
        let _ = mcp_revoke(Some(id));
        if let Some(a) = &app {
            crate::tray::sync_mcp(a);
        }
        if let Some(a) = &app {
            let _ = a.emit("mcp-changed", ());
        }
    });
    Ok(config)
}
/// Resolves an authorized project by opaque ID.
///
/// Returns the same "unavailable" outcome for a missing and an unauthorized
/// project so a client cannot probe which IDs exist.
fn authorized_site(
    grant: Option<&Grant>,
    project_id: &str,
) -> Option<crate::commands::vhosts::VhostEntry> {
    if project_id.is_empty() || project_id.len() > 128 {
        return None;
    }
    let grant = grant?;
    grant.projects.get(project_id)?;
    let site = projects()
        .ok()?
        .into_iter()
        .find(|s| s.id == project_id)?;
    (grant.projects.get(&site.id) == Some(&site.domain)).then_some(site)
}

/// Configuration-derived health. Performs no network request: a loopback GET
/// can execute project code, so a live check needs its own permission and is
/// not offered in this preview.
fn project_health(site: &crate::commands::vhosts::VhostEntry) -> Value {

    json!({
        "projectId": site.id,
        "hostname": site.domain,
        "enabled": site.enabled,
        "tls": if site.https { "configured" } else { "disabled" },
        "documentRoot": if std::path::Path::new(&site.doc_root).is_dir() { "present" } else { "missing" },
        "liveCheck": "notPermitted",
    })
}

/// Effective runtime for one authorized project, with no absolute paths.
fn environment_report(site: &crate::commands::vhosts::VhostEntry) -> Value {
    let pinned = site.php_version.clone();
    let runtime = crate::commands::php::local_runtime_inventory().into_iter()
        .find(|r| pinned.as_ref().map_or(r.active, |branch| branch == &r.branch));
    let config = crate::utils::paths::user_data_path().join("config");
    let ready = runtime.as_ref().is_some_and(|r| {
        let folder = if pinned.is_some() { config.join("php-runtimes").join(&r.branch) } else { config };
        r.eligible && folder.join("php.ini").is_file()
    });
    json!({
        "projectId": site.id,
        "hostname": site.domain,
        "effectivePhp": runtime.as_ref().map(|r| &r.branch),
        "installedVersion": runtime.as_ref().and_then(|r| r.installed_version.as_ref()),
        "pinned": pinned.is_some(),
        "iniScope": if pinned.is_some() { "branch" } else { "global" },
        "runtimeReady": ready,
        "composer": if crate::utils::paths::get_installation_path()
            .join("tools/composer/composer.phar")
            .is_file() { "bundled" } else { "unavailable" },
    })
}

fn reply(
    phase: &mut u8,
    msg: Value,
    grant: Option<&Grant>,
    snapshot: impl FnOnce() -> Option<Value>,
) -> Option<Value> {
    if msg["jsonrpc"] != "2.0" {
        return None;
    }
    let method = msg["method"].as_str()?;
    if method == "notifications/initialized" && *phase == 1 && msg.get("id").is_none() {
        *phase = 2;
        return None;
    }
    let id = msg.get("id")?;
    if !(id.is_string() || id.is_i64()) {
        return None;
    }
    let error = |code, message: &str| {
        Some(json!({"jsonrpc":"2.0","id":id,"error":{"code":code,"message":message}}))
    };
    let result = match method {
        "initialize" if *phase == 0 => {
            let version = match msg["params"]["protocolVersion"].as_str()? {
                v @ ("2024-11-05" | "2025-03-26" | "2025-06-18" | "2025-11-25") => v,
                _ => "2025-11-25",
            };
            *phase = 1;
            json!({"protocolVersion":version,"capabilities":{"tools":{}},"serverInfo":{"name":"devstackbox","version":env!("CARGO_PKG_VERSION")}})
        }
        "ping" => json!({}),
        _ if *phase != 2 => return error(-32600, "Initialize first"),
        "tools/list" => json!({"tools":[
            actions::schema(),
            {"name":"get_stack_status","description":"Read cached Apache and MySQL status with local permission.","inputSchema":{"type":"object","properties":{},"additionalProperties":false}},
            {"name":"list_projects","description":"List only projects shared for this session.","inputSchema":{"type":"object","properties":{},"additionalProperties":false}},
            {"name":"list_php_runtimes","description":"List locally installed PHP branches. Never contacts the release feed.","inputSchema":{"type":"object","properties":{},"additionalProperties":false}},
            {"name":"get_project_health","description":"Configuration health for one shared project. Performs no live request.","inputSchema":{"type":"object","properties":{"project_id":{"type":"string","minLength":1,"maxLength":128},"refresh":{"type":"boolean"}},"required":["project_id"],"additionalProperties":false}},
            {"name":"get_project_environment_report","description":"Effective PHP selection and Composer availability for one shared project.","inputSchema":{"type":"object","properties":{"project_id":{"type":"string","minLength":1,"maxLength":128}},"required":["project_id"],"additionalProperties":false}}
        ]}),
        "tools/call" => {
            let params = msg["params"].as_object()?;
            if params
                .keys()
                .any(|k| !matches!(k.as_str(), "name" | "arguments" | "_meta"))
            {
                return error(-32602, "Unexpected arguments");
            }
            let name = params.get("name")?.as_str()?;
            let empty = serde_json::Map::new();
            let args = match params.get("arguments") {
                Some(Value::Object(object)) => object,
                None | Some(Value::Null) => &empty,
                Some(_) => return error(-32602, "Unexpected arguments"),
            };
            // Closed argument set per tool, checked before any work happens.
            let allowed: &[&str] = match name {
                "get_project_health" => &["project_id", "refresh"],
                "get_project_environment_report" => &["project_id"],
                _ => &[],
            };
            if args.keys().any(|k| !allowed.contains(&k.as_str())) {
                return error(-32602, "Unexpected arguments");
            }
            let project_id = match args.get("project_id") {
                Some(Value::String(value)) => value.as_str(),
                None if allowed.is_empty() => "",
                _ => return error(-32602, "project_id must be a registered project"),
            };
            match args.get("refresh") {
                None => {}
                Some(Value::Bool(false)) => {}
                // A loopback GET can execute project code, so it needs its own
                // permission rather than riding on project.read.
                Some(Value::Bool(true)) => {
                    return error(-32602, "Live checks require a separate permission that is not granted in this preview.")
                }
                Some(_) => return error(-32602, "Unexpected arguments"),
            }
            let data = match (name, grant) {
                ("get_stack_status", Some(g)) if g.stack => snapshot(),
                ("list_projects", Some(g)) if !g.projects.is_empty() => {
                    projects().ok().map(|sites| {
                        let visible = sites
                            .into_iter()
                            .filter(|s| g.projects.get(&s.id) == Some(&s.domain))
                            .map(|s| json!({"id":s.id,"hostname":s.domain,"enabled":s.enabled}))
                            .collect::<Vec<_>>();
                        json!({"projects":visible})
                    })
                }
                ("list_php_runtimes", Some(g)) if g.runtimes => Some(
                    json!({"runtimes": crate::commands::php::local_runtime_inventory()}),
                ),
                ("get_project_health", _) => {
                    authorized_site(grant, project_id).as_ref().map(project_health)
                }
                ("get_project_environment_report", Some(g)) if g.runtimes => authorized_site(grant, project_id)
                    .as_ref()
                    .map(environment_report),
                ("list_projects" | "get_stack_status" | "list_php_runtimes" | "get_project_environment_report", _) => None,
                _ => return error(-32602, "Unknown tool"),
            };
            json!({"isError":data.is_none(),"content":[{"type":"text","text":data.map(|d|d.to_string()).unwrap_or_else(||"Unavailable. Review access in DevStackBox Settings.".into())}]})
        }
        _ => return error(-32601, "Unknown method"),
    };
    Some(json!({"jsonrpc":"2.0","id":id,"result":result}))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn permissions() {
        let mut phase = 0;
        let mut req = json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"get_stack_status"}});
        let grant = Grant {
            actions: false,
            stack: true,
            runtimes: false,
            projects: BTreeMap::new(),
        };
        assert!(reply(&mut phase, req.clone(), Some(&grant), || panic!())
            .unwrap()
            .get("error")
            .is_some());
        phase = 2;
        assert_eq!(
            reply(&mut phase, req.clone(), None, || panic!()).unwrap()["result"]["isError"],
            true
        );
        assert_eq!(
            reply(&mut phase, req.clone(), Some(&grant), || Some(
                json!({"apache":false})
            ))
            .unwrap()["result"]["isError"],
            false
        );
        req["params"]["arguments"] = json!({"path":"unexpected"});
        assert_eq!(
            reply(&mut phase, req.clone(), Some(&grant), || panic!()).unwrap()["error"]["code"],
            -32602
        );
        req["params"] = json!({"name":"stop_service"});
        assert_eq!(
            reply(&mut phase, req, Some(&grant), || panic!()).unwrap()["error"]["code"],
            -32602
        );
    }

    #[test]
    fn withheld_release_refuses_every_entry_point() {
        if RELEASE_ENABLED {
            // Flip this with src/lib/release.ts when Stage F is qualified.
            return;
        }
        assert!(mcp_state().is_err());
        assert!(mcp_revoke(None).is_err());
        assert!(mcp_review("x".into(), true, true, Some(true), BTreeMap::new()).is_err());
        // No session can exist, so nothing holds a pipe or a grant.
        assert!(!has_sessions());
    }

    #[test]
    fn read_tools_are_published_and_argument_checked() {
        let mut phase = 2;
        let grant = Grant {
            actions: false,
            stack: true,
            runtimes: false,
            projects: BTreeMap::new(),
        };
        let listed = reply(
            &mut phase,
            json!({"jsonrpc":"2.0","id":1,"method":"tools/list"}),
            Some(&grant),
            || panic!(),
        )
        .unwrap();
        let names: Vec<_> = listed["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["name"].as_str().unwrap().to_owned())
            .collect();
        for expected in [
            "get_stack_status",
            "list_projects",
            "list_php_runtimes",
            "get_project_health",
            "get_project_environment_report",
        ] {
            assert!(names.contains(&expected.to_string()), "{expected} missing");
        }
        // Writes are not published while Stage F safeguards are unqualified.
        for absent in ["set_project_php", "start_service", "stop_service"] {
            assert!(!names.contains(&absent.to_string()), "{absent} exposed");
        }

        let call = |args: Value, grant: Option<&Grant>| {
            let mut phase = 2;
            reply(
                &mut phase,
                json!({"jsonrpc":"2.0","id":2,"method":"tools/call",
                    "params":{"name":"get_project_health","arguments":args}}),
                grant,
                || panic!(),
            )
            .unwrap()
        };

        // A live check needs its own permission, never project.read alone.
        assert_eq!(
            call(json!({"project_id":"a","refresh":true}), Some(&grant))["error"]["code"],
            -32602
        );
        assert_eq!(
            call(json!({"project_id":"a","extra":1}), Some(&grant))["error"]["code"],
            -32602
        );
        assert_eq!(call(json!({}), Some(&grant))["error"]["code"], -32602);
        assert_eq!(
            call(json!({"project_id":42}), Some(&grant))["error"]["code"],
            -32602
        );
        // Unauthorized and unknown projects share one outcome, and an
        // unapproved session never reaches project data at all.
        assert_eq!(
            call(json!({"project_id":"missing"}), Some(&grant))["result"]["isError"],
            true
        );
        assert_eq!(call(json!({"project_id":"missing"}), None)["result"]["isError"], true);
        assert_eq!(
            call(json!({"project_id":"","refresh":false}), Some(&grant))["result"]["isError"],
            true
        );
        // Stack and project access do not imply permission to inventory runtimes.
        assert_eq!(reply(&mut 2,
            json!({"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"list_php_runtimes"}}),
            Some(&grant), || panic!()).unwrap()["result"]["isError"], true);
        let inventory = Grant { actions:false, stack: false, runtimes: true, projects: BTreeMap::new() };
        assert_eq!(reply(&mut 2,
            json!({"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"list_php_runtimes"}}),
            Some(&inventory), || panic!()).unwrap()["result"]["isError"], false);
        // An unapproved session cannot read the runtime inventory.
        let mut phase = 2;
        assert_eq!(
            reply(
                &mut phase,
                json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"list_php_runtimes"}}),
                None,
                || panic!(),
            )
            .unwrap()["result"]["isError"],
            true
        );
    }
    #[tokio::test]
    async fn frame_limits_and_peer() {
        assert!(frame(&mut &vec![1u8; LIMIT + 1][..]).await.is_err());
        let name = pipe(&random_id().unwrap());
        let server = ServerOptions::new()
            .first_pipe_instance(true)
            .reject_remote_clients(true)
            .create(&name)
            .unwrap();
        assert!(ServerOptions::new()
            .first_pipe_instance(true)
            .create(&name)
            .is_err());
        let client = ClientOptions::new().open(name).unwrap();
        server.connect().await.unwrap();
        assert_eq!(
            peer(client.as_raw_handle(), false).unwrap(),
            std::process::id()
        );
        assert_eq!(
            peer(server.as_raw_handle(), true).unwrap(),
            std::process::id()
        );
    }

    #[tokio::test]
    async fn two_session_isolation() {
        async fn connect() -> (
            String,
            BufReader<tokio::net::windows::named_pipe::NamedPipeClient>,
        ) {
            let config = invite(None).unwrap();
            let id = config["mcpServers"]["devstackbox"]["args"][1]
                .as_str()
                .unwrap()
                .to_owned();
            let mut c = BufReader::new(ClientOptions::new().open(pipe(&id)).unwrap());
            send(c.get_mut(),br#"{"jsonrpc":"2.0","method":"initialize","params":{"protocolVersion":"2025-06-18"},"id":1}"#).await.unwrap();
            let init = frame(&mut c).await.unwrap();
            assert_eq!(
                serde_json::from_slice::<Value>(&init).unwrap()["result"]["protocolVersion"],
                "2025-06-18"
            );
            send(
                c.get_mut(),
                br#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
            )
            .await
            .unwrap();
            (id, c)
        }
        async fn allowed(
            c: &mut BufReader<tokio::net::windows::named_pipe::NamedPipeClient>,
        ) -> bool {
            send(c.get_mut(),br#"{"jsonrpc":"2.0","method":"tools/call","params":{"name":"get_stack_status"},"id":2}"#).await.unwrap();
            serde_json::from_slice::<Value>(&frame(c).await.unwrap()).unwrap()["result"]["isError"]
                == false
        }
        tokio::time::timeout(Duration::from_secs(5), async {
            let (a, mut first) = connect().await;
            let (b, mut second) = connect().await;
            assert!(!allowed(&mut first).await);
            review_session(a.clone(), true, false, None, BTreeMap::new()).unwrap();
            assert!(review_session(a.clone(), true, false, None, BTreeMap::new()).is_err());
            assert!(allowed(&mut first).await);
            assert!(!allowed(&mut second).await);
            revoke_session(Some(a)).unwrap();
            assert!(frame(&mut first).await.is_err());
            SESSIONS.lock().unwrap().get_mut(&b).unwrap().expires = Instant::now();
            assert!(review_session(b.clone(), true, false, None, BTreeMap::new()).is_err());
            revoke_session(Some(b)).unwrap();
            assert!(frame(&mut second).await.is_err());
        })
        .await
        .unwrap();
    }

    #[test]
    fn relay_child() {
        if let Ok(id) = std::env::var("DSB_TEST_RELAY_ID") {
            std::process::exit(relay(Some(&id)));
        }
    }
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn stdio_round_trip() {
        use std::process::Stdio;
        use tokio::process::Command;
        tokio::time::timeout(Duration::from_secs(10),async{
            let config=invite(None).unwrap();
            let id=config["mcpServers"]["devstackbox"]["args"][1].as_str().unwrap().to_owned();
            let mut child=Command::new(std::env::current_exe().unwrap())
                .args(["--exact","mcp::tests::relay_child","--nocapture"])
                .env("DSB_TEST_RELAY_ID",&id).stdin(Stdio::piped()).stdout(Stdio::piped()).kill_on_drop(true).spawn().unwrap();
            let mut input=child.stdin.take().unwrap();
            let mut output=BufReader::new(child.stdout.take().unwrap());
            send(&mut input,br#"{"jsonrpc":"2.0","method":"initialize","params":{"protocolVersion":"2025-06-18"},"id":1}"#).await.unwrap();
            loop {
                let line=frame(&mut output).await.unwrap();
                // The Rust test runner writes a test label before entering relay_child.
                if let Some(offset)=line.iter().position(|b|*b==b'{'){
                    let response:Value=serde_json::from_slice(&line[offset..]).unwrap();
                    assert_eq!(response["result"]["serverInfo"]["name"],"devstackbox");
                    break
                }
            }
            send(&mut input,br#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#).await.unwrap();
            send(&mut input,br#"{"jsonrpc":"2.0","method":"tools/call","params":{"name":"list_projects"},"id":2}"#).await.unwrap();
            assert_eq!(serde_json::from_slice::<Value>(&frame(&mut output).await.unwrap()).unwrap()["result"]["isError"],true);
            revoke_session(Some(id)).unwrap();
            assert!(child.wait().await.unwrap().success());
        }).await.unwrap();
    }
}

#[cfg(debug_assertions)]
#[doc(hidden)]
pub fn qualification_invite() -> Result<Value,String> {
    invite(None)
}

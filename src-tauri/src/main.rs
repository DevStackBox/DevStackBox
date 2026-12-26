// Prevents additional console window on Windows in release, DO NOT REMOVE!!
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    let args: Vec<String> = std::env::args().collect();
    #[cfg(windows)]
    if args.get(1).map(String::as_str) == Some("--mcp-stdio") {
        // A stale client configuration must not reach the pipe code at all
        // while Local MCP is withheld from the release.
        std::process::exit(if devstackbox_lib::mcp::RELEASE_ENABLED {
            devstackbox_lib::mcp::relay(args.get(2))
        } else {
            1
        });
    }
    if args.get(1).map(String::as_str) == Some("--hosts-operation") {
        let result = if args.len() == 4 { devstackbox_lib::commands::vhosts::elevated_hosts_change(&args[3], &args[2]) } else { Err("Invalid arguments".into()) };
        std::process::exit(if result.is_ok() {0} else {1});
    }
    // Elevated hosts changes are a narrowly scoped child of the running owner.
    // Every independent app or service entry point must own both scopes.
    #[cfg(windows)]
    let ownership = if args.len() == 1 {
        devstackbox_lib::desktop_launch()
    } else {
        devstackbox_lib::acquire_desktop_owner().map(Some)
    };
    #[cfg(windows)]
    let _owner = match ownership {
        Ok(Some(owner)) => owner,
        Ok(None) => return,
        Err(message) => {
            eprintln!("{message}");
            if args.len() == 1 {
                rfd::MessageDialog::new()
                    .set_title("DevStackBox")
                    .set_description(message)
                    .set_level(rfd::MessageLevel::Warning)
                    .show();
            }
            std::process::exit(1);
        }
    };
    if args.iter().any(|a| a == "--setup-local-https") {
        let result = tauri::async_runtime::block_on(devstackbox_lib::commands::ssl::provision());
        if let Err(ref error) = result {
            let _ = std::fs::write(devstackbox_lib::utils::paths::user_config_dir().join("https-setup-error.txt"), error);
        }
        std::process::exit(if result.is_ok() {0} else {1});
    }
    if args.iter().any(|a| a == "--https-status") {
        let result = tauri::async_runtime::block_on(devstackbox_lib::commands::ssl::get_ssl_status());
        if let Ok(status) = result { println!("{}", serde_json::to_string_pretty(&status).unwrap()); }
        else { std::process::exit(1); }
        return;
    }
    if args.iter().any(|a| a == "--start-apache") {
        let result = tauri::async_runtime::block_on(devstackbox_lib::commands::apache::start_apache());
        std::process::exit(if result.is_ok() {0} else {1});
    }

    if std::env::args().any(|arg| arg == "--stop-services") {
        let result = devstackbox_lib::commands::shutdown::stop_for_maintenance();
        std::process::exit(if result.is_ok() { 0 } else { 1 });
    }
    devstackbox_lib::run()
}

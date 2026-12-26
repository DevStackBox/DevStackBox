// Utility modules for DevStackBox.
// Roadmap Phase 2: extracted from monolithic lib.rs.

pub mod app_settings;
pub mod apache_overrides;
pub mod config_ports;
pub mod config_version;
pub mod mysql_connection;
pub mod mysql_credentials;
pub mod mysql_sql;
pub mod paths;
pub mod phpmyadmin_config;
pub mod php_ini_import;
pub mod php_defaults;
pub mod process;

pub mod database_io;

pub mod database_lock;
#[path = "mysql_process.rs"]
pub mod contained_process;
pub use contained_process as mysql_process;

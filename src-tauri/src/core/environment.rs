//! Local selection only. Preparing an INI or downloading PHP is a separate operation.
use crate::commands::{php, vhosts::VhostEntry};
use crate::utils::paths::{active_php_dir, user_data_path};
use std::path::{Path, PathBuf};

#[derive(Debug)]
pub(crate) struct ProjectPhp {
    pub directory: PathBuf,
    pub ini: PathBuf,
}

impl ProjectPhp {
    pub fn resolve(site: &VhostEntry) -> Result<Self, String> {
        let config = user_data_path().join("config");
        let runtime = Self::select(
            site.php_version.as_deref(),
            &config,
            active_php_dir,
            php::project_runtime,
        )?;
        if site.php_version.is_some() && !runtime.ini.is_file() {
            return Err(
                "Project PHP configuration is missing. Reapply its version in Project details."
                    .into(),
            );
        }
        Ok(runtime)
    }

    fn select(
        pin: Option<&str>,
        config: &Path,
        default_dir: impl FnOnce() -> PathBuf,
        pinned: impl FnOnce(&str) -> Result<(PathBuf, PathBuf), String>,
    ) -> Result<Self, String> {
        let (directory, ini) = match pin {
            Some(branch) => pinned(branch)?,
            None => (default_dir(), config.join("php.ini")),
        };
        Ok(Self { directory, ini })
    }

    pub fn cli(&self) -> PathBuf {
        self.directory.join("php.exe")
    }
}

pub(crate) fn project_folder(site: &VhostEntry) -> Result<PathBuf, String> {
    let folder = Path::new(&site.project_root);
    if !folder.is_absolute() || !folder.is_dir() {
        return Err("Select an existing project folder in Website settings first.".into());
    }
    Ok(folder.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inherited_selection_never_inspects_a_pin() {
        let runtime = ProjectPhp::select(
            None,
            Path::new("config"),
            || "php/current".into(),
            |_| panic!("unexpected pin lookup"),
        )
        .unwrap();
        assert_eq!(runtime.cli(), Path::new("php/current/php.exe"));
        assert_eq!(runtime.ini, Path::new("config/php.ini"));
    }

    #[test]
    fn explicit_pin_keeps_its_own_ini_even_for_the_bundled_branch() {
        let runtime = ProjectPhp::select(
            Some("8.3"),
            Path::new("config"),
            || panic!("unexpected fallback"),
            |branch| {
                Ok((
                    Path::new("php").join(branch),
                    Path::new("config/php-runtimes")
                        .join(branch)
                        .join("php.ini"),
                ))
            },
        )
        .unwrap();
        assert_eq!(runtime.cli(), Path::new("php/8.3/php.exe"));
        assert_eq!(runtime.ini, Path::new("config/php-runtimes/8.3/php.ini"));
    }

    #[test]
    fn unavailable_or_expired_pin_never_inherits() {
        for reason in ["missing", "expired", "wrong branch"] {
            let result = ProjectPhp::select(
                Some("8.2"),
                Path::new("config"),
                || panic!("unexpected fallback"),
                |_| Err(reason.to_owned()),
            );
            assert_eq!(result.unwrap_err(), reason);
        }
    }

    #[test]
    fn external_project_uses_saved_root_even_when_website_disabled() {
        let root = std::env::temp_dir();
        let mut site: VhostEntry = serde_json::from_value(serde_json::json!({
            "domain": "example.test", "enabled": false, "doc_root": root.join("public")
        }))
        .unwrap();
        assert!(project_folder(&site).is_err());
        site.project_root = root.to_string_lossy().into_owned();
        assert_eq!(project_folder(&site).unwrap(), root);
    }
}

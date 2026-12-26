use serde_json::Value;
use std::{env, fs, path::PathBuf};

fn main() {
    // The installed app never reads an editable policy to authorize downloads.
    println!("cargo:rerun-if-changed=../config/runtime-policy.json");
    let src = fs::read_to_string("../config/runtime-policy.json").unwrap();
    let policy: Value = serde_json::from_str(&src).expect("Invalid runtime policy");
    assert_eq!(policy.as_object().unwrap().len(), 7);
    let candidates = policy["runtimeCandidates"].as_object().expect("Runtime candidates");
    assert_eq!(candidates.len(), 3);
    for key in ["apache", "mysql", "phpMyAdmin"] {
        let version = candidates[key].as_str().expect("Missing runtime version");
        assert_eq!(version.split('.').count(), if key == "mysql" { 4 } else { 3 });
        assert!(version.split('.').all(|n| n.parse::<u16>().is_ok()));
    }
    assert_eq!(policy["schemaVersion"], 1);
    assert_eq!(policy["platform"], "windows-x64");
    assert!(!policy["revision"].as_str().unwrap().is_empty());
    let default = policy["defaultPhpBranch"].as_str().unwrap();
    let mut branches = Vec::new();
    let mut rules = String::new();
    let mut support = String::new();
    for row in policy["phpBranches"].as_array().unwrap() {
        assert_eq!(row.as_object().unwrap().len(), 6);
        let branch = row["branch"].as_str().unwrap();
        let toolset = row["toolset"].as_str().unwrap();
        assert!(matches!(
            (branch, toolset),
            ("8.2" | "8.3", "vs16") | ("8.4" | "8.5", "vs17")
        ));
        assert!(!branches.contains(&branch));
        branches.push(branch);
        let minimum = row["securityMinimum"].as_str().unwrap();
        let candidate = row["candidate"].as_str().unwrap();
        let patch = |v: &str| {
            v.strip_prefix(&format!("{branch}."))
                .unwrap()
                .parse::<u32>()
                .unwrap()
        };
        assert!(patch(candidate) >= patch(minimum));
        let digest = row["sha256"].as_str().unwrap();
        assert!(digest.len() == 64 && digest.bytes().all(|b| b.is_ascii_hexdigit()));
        let through = row["securityThrough"].as_str().unwrap();
        let year = 2024 + branch[2..].parse::<u32>().unwrap();
        assert_eq!(through, format!("{year}-12-31"));
        rules.push_str(&format!(
            "{branch:?} => Some(({minimum:?},{toolset:?},{candidate:?},{digest:?})),"
        ));
        support.push_str(&format!("{branch:?} => Some({through:?}),"));
    }
    assert_eq!(branches, ["8.2", "8.3", "8.4", "8.5"]);
    assert_eq!(default, "8.3");
    // A retired branch is never offered, downloaded or assigned.  It is kept
    // only so the app can name it accurately instead of guessing a branch.
    let mut retired = String::new();
    let mut retired_list = Vec::new();
    for row in policy["retiredPhpBranches"].as_array().unwrap() {
        assert_eq!(row.as_object().unwrap().len(), 2);
        let branch = row["branch"].as_str().unwrap();
        let ended = row["securityEnded"].as_str().unwrap();
        assert!(!branches.contains(&branch));
        assert!(!retired_list.contains(&branch));
        let year = 2024 + branch[2..].parse::<u32>().unwrap();
        assert_eq!(ended, format!("{year}-12-31"));
        retired_list.push(branch);
        retired.push_str(&format!("{branch:?} => Some({ended:?}),"));
    }
    assert_eq!(retired_list, ["8.1"]);
    let code = format!(
        r#"
        const PHP_BRANCHES: &[&str] = &{branches:?};
        const BUNDLED_PHP_VERSION: &str = {default:?};
        fn php_policy(branch: &str) -> Option<(&'static str, &'static str, &'static str, &'static str)> {{
            match branch {{ {rules} _ => None }}
        }}
        /// Date a branch left upstream security support, for branches this
        /// build deliberately no longer offers.  Never an authorization
        /// input: only PHP_BRANCHES grants eligibility.
        fn php_retired(branch: &str) -> Option<&'static str> {{
            match branch {{ {retired} _ => None }}
        }}
        /// Last date an offered branch receives upstream security support.
        fn php_support_through(branch: &str) -> Option<&'static str> {{
            match branch {{ {support} _ => None }}
        }}
    "#
    );
    fs::write(
        PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("php_policy.rs"),
        code,
    )
    .unwrap();
    tauri_build::build()
}

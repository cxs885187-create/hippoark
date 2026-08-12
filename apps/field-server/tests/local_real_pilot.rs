use std::collections::HashMap;
use std::path::PathBuf;

use hippo_field_server::launcher::{LaunchConfigError, LaunchMode, ReleaseLaunchConfig};

#[test]
fn local_real_pilot_mode_is_accepted_from_env_values() {
    let config = ReleaseLaunchConfig::from_env_values(env_map([
        ("HIPPO_FIELD_MODE", "local-real-pilot"),
        ("HIPPO_FIELD_BIND", "127.0.0.1:3210"),
        ("HIPPO_FIELD_DATA_DIR", "C:\\HippoArk\\field-data-test"),
        ("HIPPO_RESEARCHER_ID", "researcher-a"),
        ("HIPPO_RESEARCHER_PASSWORD", "correct horse battery staple"),
    ]))
    .expect("local real pilot config");

    assert_eq!(config.mode, LaunchMode::LocalRealPilot);
    assert_eq!(config.data_dir, PathBuf::from("C:\\HippoArk\\field-data-test"));
    assert!(!config.uses_cloud_database);
}

#[test]
fn local_real_pilot_still_rejects_cloud_database_env() {
    let error = ReleaseLaunchConfig::from_env_values(env_map([
        ("HIPPO_FIELD_MODE", "local-real-pilot"),
        ("DATABASE_URL", "postgres://example.invalid/db"),
    ]))
    .expect_err("cloud database must be forbidden");

    assert_eq!(error, LaunchConfigError::CloudDatabaseForbidden);
}

#[test]
fn unsupported_mode_error_mentions_both_supported_modes() {
    let error = ReleaseLaunchConfig::from_env_values(env_map([("HIPPO_FIELD_MODE", "production")]))
        .expect_err("production mode is not supported by this local launcher");

    assert_eq!(error, LaunchConfigError::UnsupportedMode);
    assert!(error.to_string().contains("synthetic-demo"));
    assert!(error.to_string().contains("local-real-pilot"));
}

fn env_map<const N: usize>(
    values: [(&'static str, &'static str); N],
) -> impl Fn(&str) -> Option<String> {
    let map = values
        .into_iter()
        .map(|(key, value)| (key.to_string(), value.to_string()))
        .collect::<HashMap<_, _>>();
    move |key| map.get(key).cloned()
}

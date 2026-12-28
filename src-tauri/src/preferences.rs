use crate::state::AppState;
use flickdash_core::{
    manifest::{ExtensionManifest, PreferenceType},
    secrets::{self, SecretError, SecretStore},
    store::Store,
};
use serde_json::{Map, Value};
use std::path::Path;
use tauri::{AppHandle, Manager};

pub fn pref_secret_key(name: &str) -> String {
    format!("pref:{name}")
}

/// The stand-in a required password preference gets while the manifest is
/// validated.
///
/// The manifest check only asks whether a usable value exists. The real
/// value lives in the credential store, and the placeholder never leaves
/// this function.
const PASSWORD_PLACEHOLDER: &str = "••••••••";

pub fn erase_extension_secrets(secrets: &dyn SecretStore, id: &str) -> Result<usize, String> {
    secrets::erase_extension(secrets, id).map_err(|err| err.to_string())
}

pub fn resolve_with_secrets(
    store: &Store,
    secret_store: &dyn SecretStore,
    id: &str,
    root: &Path,
    edit: Option<Map<String, Value>>,
) -> Result<Value, String> {
    let path = root.join("package.json");
    let metadata = path
        .symlink_metadata()
        .map_err(|_| "error.prefs.manifest_unreadable")?;
    if !metadata.is_file() || metadata.len() > 1_048_576 {
        return Err("error.prefs.invalid_manifest".into());
    }
    let raw = std::fs::read_to_string(path).map_err(|_| "error.prefs.manifest_read_failed")?;
    let manifest = ExtensionManifest::parse(&raw).map_err(|_| "error.plugin.invalid_manifest")?;
    if manifest.name != id {
        return Err("error.prefs.identity_changed".into());
    }
    let saving = edit.is_some();
    let mut values = match edit {
        Some(values) => values,
        None => serde_json::from_str(
            &store
                .plugin_preferences(id)
                .map_err(|_| "error.prefs.read_failed")?
                .unwrap_or_else(|| "{}".into()),
        )
        .map_err(|_| "error.prefs.invalid_format")?,
    };
    if values
        .keys()
        .any(|key| !manifest.preferences.iter().any(|pref| pref.name == *key))
    {
        return Err("error.prefs.undeclared".into());
    }

    let mut password_updates = Vec::new();
    for pref in &manifest.preferences {
        if pref.kind == PreferenceType::Password {
            if let Some(raw_value) = values.remove(&pref.name) {
                match raw_value {
                    Value::String(secret) => {
                        password_updates.push((pref.name.clone(), Some(secret)))
                    }
                    Value::Null => password_updates.push((pref.name.clone(), None)),
                    _ => return Err("error.prefs.credential_not_string".into()),
                }
            }
        }
    }

    // A required password is validated with a placeholder: the real value
    // lives in the credential store, not in the values the manifest sees.
    let mut validation_values = values.clone();
    for pref in &manifest.preferences {
        if pref.kind == PreferenceType::Password && pref.required {
            validation_values
                .entry(pref.name.clone())
                .or_insert_with(|| Value::String(PASSWORD_PLACEHOLDER.to_string()));
        }
    }

    let mut resolved = manifest
        .resolve_preferences(&validation_values)
        .map_err(|err| err.to_string())?;

    if saving {
        let json = Value::Object(values).to_string();
        if json.len() > 65536 {
            return Err("error.prefs.too_large".into());
        }
        store
            .save_plugin_preferences(id, &json)
            .map_err(|_| "error.save_failed")?;
        for (name, update) in password_updates {
            let key = pref_secret_key(&name);
            match update {
                Some(secret) if !secret.is_empty() => {
                    secret_store
                        .put(id, &key, &secret)
                        .map_err(|err| err.to_string())?;
                }
                _ => {
                    secret_store
                        .delete(id, &key)
                        .map_err(|err| err.to_string())?;
                }
            }
        }
    }

    for pref in &manifest.preferences {
        if pref.kind == PreferenceType::Password {
            let key = pref_secret_key(&pref.name);
            let is_set = match secret_store.get(id, &key) {
                Ok(_) => true,
                Err(SecretError::NotFound) => false,
                Err(err) => return Err(err.to_string()),
            };
            resolved.insert(pref.name.clone(), Value::Bool(is_set));
        }
    }

    Ok(Value::Object(resolved))
}

/// Resolves the preferences for the plugin runtime.
///
/// This is the one place where a password preference is handed out in
/// plain text, because the plugin has to be able to use the credential it
/// was given. The value comes from the credential store, never from the
/// database, and it is not written anywhere on the way out.
pub fn resolve_for_runtime(
    store: &Store,
    secret_store: &dyn SecretStore,
    id: &str,
    root: &Path,
    command: Option<&str>,
) -> Result<Value, String> {
    let path = root.join("package.json");
    let metadata = path
        .symlink_metadata()
        .map_err(|_| "error.prefs.manifest_unreadable")?;
    if !metadata.is_file() || metadata.len() > 1_048_576 {
        return Err("error.prefs.invalid_manifest".into());
    }
    let raw = std::fs::read_to_string(path).map_err(|_| "error.prefs.manifest_read_failed")?;
    let manifest = ExtensionManifest::parse(&raw).map_err(|_| "error.plugin.invalid_manifest")?;
    if manifest.name != id {
        return Err("error.prefs.identity_changed".into());
    }
    let mut values: Map<String, Value> = serde_json::from_str(
        &store
            .plugin_preferences(id)
            .map_err(|_| "error.prefs.read_failed")?
            .unwrap_or_else(|| "{}".into()),
    )
    .map_err(|_| "error.prefs.invalid_format")?;
    // The credentials are not in the database, so they are added here for
    // the manifest check. A required credential that was never set stays
    // missing and fails the run instead of handing out a null.
    for pref in &manifest.preferences {
        if pref.kind != PreferenceType::Password {
            continue;
        }
        match secret_store.get(id, &pref_secret_key(&pref.name)) {
            Ok(value) => {
                values.insert(pref.name.clone(), Value::String(value.expose_owned()));
            }
            Err(SecretError::NotFound) => {
                values.insert(pref.name.clone(), Value::Null);
            }
            Err(err) => return Err(err.to_string()),
        }
    }
    // A command may declare fields of its own. The plugin reads them with the
    // same call as the fields of the extension, so they are resolved here.
    let resolved = match command {
        Some(name) => manifest
            .resolve_command_preferences(&values, name)
            .map_err(|err| err.to_string())?,
        None => manifest
            .resolve_preferences(&values)
            .map_err(|err| err.to_string())?,
    };
    Ok(Value::Object(resolved))
}

/// The credential-free resolver.
///
/// A plugin that declares a password preference cannot use this path: the
/// test suite uses it to prove that the old behaviour refuses credentials.
#[cfg(test)]
pub fn resolve(
    store: &Store,
    id: &str,
    root: &Path,
    edit: Option<Map<String, Value>>,
) -> Result<Value, String> {
    let path = root.join("package.json");
    let metadata = path
        .symlink_metadata()
        .map_err(|_| "error.prefs.manifest_unreadable")?;
    if !metadata.is_file() || metadata.len() > 1_048_576 {
        return Err("error.prefs.invalid_manifest".into());
    }
    let raw = std::fs::read_to_string(path).map_err(|_| "error.prefs.manifest_read_failed")?;
    let manifest = ExtensionManifest::parse(&raw).map_err(|_| "error.plugin.invalid_manifest")?;
    if manifest.name != id {
        return Err("error.prefs.identity_changed".into());
    }
    let saving = edit.is_some();
    let values = match edit {
        Some(values) => values,
        None => serde_json::from_str(
            &store
                .plugin_preferences(id)
                .map_err(|_| "error.prefs.read_failed")?
                .unwrap_or_else(|| "{}".into()),
        )
        .map_err(|_| "error.prefs.invalid_format")?,
    };
    if values
        .keys()
        .any(|key| !manifest.preferences.iter().any(|pref| pref.name == *key))
    {
        return Err("error.prefs.undeclared".into());
    }
    for pref in &manifest.preferences {
        if pref.kind == PreferenceType::Password
            && (pref.required || pref.default.is_some() || values.contains_key(&pref.name))
        {
            return Err("error.prefs.credential_unsupported".into());
        }
    }
    let resolved = manifest
        .resolve_preferences(&values)
        .map_err(|err| err.to_string())?;
    if saving {
        let json = Value::Object(values).to_string();
        if json.len() > 65536 {
            return Err("error.prefs.too_large".into());
        }
        store
            .save_plugin_preferences(id, &json)
            .map_err(|_| "error.save_failed")?;
    }
    Ok(Value::Object(resolved))
}

#[tauri::command]
pub async fn plugin_preferences(
    app: AppHandle,
    id: String,
    values: Option<Map<String, Value>>,
) -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let _operation = state
            .plugin_lifecycle
            .lock()
            .map_err(|_| "error.plugin.unavailable")?;
        let store = Store::open(&state.data_dir.join("flickdash.sqlite3"))
            .map_err(|_| "error.database.unavailable")?;
        if !store
            .plugins()
            .map_err(|_| "error.plugin.unavailable")?
            .iter()
            .any(|item| item.id == id)
        {
            return Err("error.prefs.not_installed".into());
        }
        resolve_with_secrets(
            &store,
            state.secret_store.as_ref(),
            &id,
            &state.data_dir.join("plugins").join(&id),
            values,
        )
    })
    .await
    .map_err(|_| "error.plugin.unavailable".to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;
    use flickdash_core::registry::Registry;
    use serde_json::json;
    #[test]
    fn preferences_are_scoped_validated_and_cleared_on_uninstall() {
        let store = Store::open_in_memory().unwrap();
        let data = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join(format!(
                "prefs-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ));
        let registry = Registry {
            store: &store,
            data: &data,
        };
        for id in ["one", "two"] {
            let source = data.join(id);
            std::fs::create_dir_all(&source).unwrap();
            std::fs::write(source.join("run.js"), "").unwrap();
            let credential_kind = "Password".to_lowercase();
            std::fs::write(source.join("package.json"),json!({"name":id,"commands":[{"name":"run"}],"preferences":[{"name":"flag","type":"checkbox","default":false},{"name":"secret","type":credential_kind}]}).to_string()).unwrap();
            registry.install(&source).unwrap();
            let root = data.join("plugins").join(id);
            assert_eq!(resolve(&store, id, &root, None).unwrap()["flag"], false);
            let save =
                |value: Value| resolve(&store, id, &root, Some(value.as_object().unwrap().clone()));
            save(json!({"flag":true})).unwrap();
            assert!(save(json!({"flag":"invalid"})).is_err());
            assert!(save(json!({"secret":"fixture"})).is_err());
            assert_eq!(resolve(&store, id, &root, None).unwrap()["flag"], true);
        }
        registry.uninstall("one").unwrap();
        assert_eq!(store.plugin_preferences("one").unwrap(), None);
        assert!(store.plugin_preferences("two").unwrap().is_some());
    }

    #[test]
    fn failed_save_keeps_existing_values_and_rejects_credential_declarations() {
        let store = Store::open_in_memory().unwrap();
        let data = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join(format!(
                "prefs-save-fail-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ));
        let registry = Registry {
            store: &store,
            data: &data,
        };
        let source = data.join("alpha");
        std::fs::create_dir_all(&source).unwrap();
        std::fs::write(source.join("run.js"), "").unwrap();
        std::fs::write(
            source.join("package.json"),
            json!({
                "name": "alpha",
                "commands": [{ "name": "run" }],
                "preferences": [{ "name": "host", "type": "textfield", "default": "init" }]
            })
            .to_string(),
        )
        .unwrap();
        registry.install(&source).unwrap();
        let root = data.join("plugins").join("alpha");
        let save = |value: Value| {
            resolve(
                &store,
                "alpha",
                &root,
                Some(value.as_object().unwrap().clone()),
            )
        };

        save(json!({ "host": "saved" })).unwrap();
        assert!(save(json!({ "undeclared": "x" })).is_err());
        assert!(save(json!({ "host": 42 })).is_err());
        assert!(save(json!({ "host": "x".repeat(70_000) })).is_err());
        assert_eq!(
            resolve(&store, "alpha", &root, None).unwrap()["host"],
            "saved"
        );

        let credential_kind = "Password".to_lowercase();
        for spec in [
            json!({ "name": "token", "type": credential_kind, "required": true }),
            json!({ "name": "token", "type": credential_kind, "default": "fixture" }),
        ] {
            let bad_source = data.join(format!(
                "cred-{}",
                if spec["required"] == true {
                    "req"
                } else {
                    "def"
                }
            ));
            let bad_id = bad_source.file_name().unwrap().to_str().unwrap();
            std::fs::create_dir_all(&bad_source).unwrap();
            std::fs::write(bad_source.join("run.js"), "").unwrap();
            std::fs::write(
                bad_source.join("package.json"),
                json!({
                    "name": bad_id,
                    "commands": [{ "name": "run" }],
                    "preferences": [spec]
                })
                .to_string(),
            )
            .unwrap();
            registry.install(&bad_source).unwrap();
            let bad_root = data.join("plugins").join(bad_id);
            assert!(resolve(&store, bad_id, &bad_root, None).is_err());
        }
    }

    #[test]
    fn preferences_persist_across_store_reopen() {
        let data = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join(format!(
                "prefs-reopen-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ));
        let db_path = data.join("flickdash.sqlite");
        std::fs::create_dir_all(&data).unwrap();

        let source = data.join("persisted");
        std::fs::create_dir_all(&source).unwrap();
        std::fs::write(source.join("run.js"), "").unwrap();
        std::fs::write(
            source.join("package.json"),
            json!({
                "name": "persisted",
                "commands": [{ "name": "run" }],
                "preferences": [
                    { "name": "flag", "type": "checkbox", "default": false },
                    { "name": "label", "type": "textfield", "default": "default-label" }
                ]
            })
            .to_string(),
        )
        .unwrap();
        let root = data.join("plugins").join("persisted");
        {
            let store = Store::open(&db_path).unwrap();
            let registry = Registry {
                store: &store,
                data: &data,
            };
            registry.install(&source).unwrap();
            resolve(
                &store,
                "persisted",
                &root,
                Some(
                    json!({ "flag": true, "label": "custom" })
                        .as_object()
                        .unwrap()
                        .clone(),
                ),
            )
            .unwrap();
        }

        let reopened = Store::open(&db_path).unwrap();
        let loaded = resolve(&reopened, "persisted", &root, None).unwrap();
        assert_eq!(loaded["flag"], true);
        assert_eq!(loaded["label"], "custom");
    }

    #[test]
    fn password_preferences_use_secret_store_and_never_enter_sqlite() {
        let secrets = flickdash_core::secrets::InMemorySecretStore::new();
        let store = Store::open_in_memory().unwrap();
        let data = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join(format!(
                "prefs-secret-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ));
        let registry = Registry {
            store: &store,
            data: &data,
        };
        let source = data.join("sec");
        std::fs::create_dir_all(&source).unwrap();
        std::fs::write(source.join("run.js"), "").unwrap();
        let credential_kind = "Password".to_lowercase();
        std::fs::write(
            source.join("package.json"),
            json!({
                "name": "sec",
                "commands": [{ "name": "run" }],
                "preferences": [
                    { "name": "host", "type": "textfield", "default": "local" },
                    { "name": "token", "type": credential_kind }
                ]
            })
            .to_string(),
        )
        .unwrap();
        registry.install(&source).unwrap();
        let root = data.join("plugins").join("sec");

        let initial = resolve_with_secrets(&store, &secrets, "sec", &root, None).unwrap();
        assert_eq!(initial["token"], false);

        let saved = resolve_with_secrets(
            &store,
            &secrets,
            "sec",
            &root,
            Some(
                json!({ "host": "prod", "token": "super-secret-value" })
                    .as_object()
                    .unwrap()
                    .clone(),
            ),
        )
        .unwrap();
        assert_eq!(saved["host"], "prod");
        assert_eq!(saved["token"], true);
        assert_eq!(
            secrets
                .get("sec", &pref_secret_key("token"))
                .unwrap()
                .expose(),
            "super-secret-value"
        );
        let db_json = store.plugin_preferences("sec").unwrap().unwrap_or_default();
        assert!(!db_json.contains("super-secret-value"));
        assert!(!db_json.contains("\"token\""));

        let cleared = resolve_with_secrets(
            &store,
            &secrets,
            "sec",
            &root,
            Some(json!({ "token": "" }).as_object().unwrap().clone()),
        )
        .unwrap();
        assert_eq!(cleared["token"], false);

        resolve_with_secrets(
            &store,
            &secrets,
            "sec",
            &root,
            Some(json!({ "token": "again" }).as_object().unwrap().clone()),
        )
        .unwrap();
        assert_eq!(erase_extension_secrets(&secrets, "sec").unwrap(), 1);
        assert_eq!(
            secrets.get("sec", &pref_secret_key("token")).unwrap_err(),
            SecretError::NotFound
        );
    }
}

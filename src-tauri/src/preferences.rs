use crate::state::AppState;
use flickdash_core::{
    manifest::{ExtensionManifest, PreferenceType},
    store::Store,
};
use serde_json::{Map, Value};
use std::path::Path;
use tauri::State;

pub fn resolve(
    store: &Store,
    id: &str,
    root: &Path,
    edit: Option<Map<String, Value>>,
) -> Result<Value, String> {
    let path = root.join("package.json");
    let metadata = path.symlink_metadata().map_err(|_| "无法读取插件清单")?;
    if !metadata.is_file() || metadata.len() > 1_048_576 {
        return Err("无效清单".into());
    }
    let raw = std::fs::read_to_string(path).map_err(|_| "无法读取清单")?;
    let manifest = ExtensionManifest::parse(&raw).map_err(|_| "无效插件清单")?;
    if manifest.name != id {
        return Err("插件标识已变更".into());
    }
    let saving = edit.is_some();
    let values = match edit {
        Some(values) => values,
        None => serde_json::from_str(
            &store
                .plugin_preferences(id)
                .map_err(|_| "无法读取偏好")?
                .unwrap_or_else(|| "{}".into()),
        )
        .map_err(|_| "偏好格式错误")?,
    };
    if values
        .keys()
        .any(|key| !manifest.preferences.iter().any(|pref| pref.name == *key))
    {
        return Err("包含未声明的偏好".into());
    }
    for pref in &manifest.preferences {
        if pref.kind == PreferenceType::Password
            && (pref.required || pref.default.is_some() || values.contains_key(&pref.name))
        {
            return Err("尚不支持密码偏好，请勿输入凭证".into());
        }
    }
    let resolved = manifest
        .resolve_preferences(&values)
        .map_err(|err| err.to_string())?;
    if saving {
        let json = Value::Object(values).to_string();
        if json.len() > 65536 {
            return Err("偏好过长".into());
        }
        store
            .save_plugin_preferences(id, &json)
            .map_err(|_| "保存失败")?;
    }
    Ok(Value::Object(resolved))
}

#[tauri::command]
pub fn plugin_preferences(
    state: State<'_, AppState>,
    id: String,
    values: Option<Map<String, Value>>,
) -> Result<Value, String> {
    let store = state.store.lock().map_err(|_| "数据库不可用")?;
    if !store
        .plugins()
        .map_err(|_| "插件不可用")?
        .iter()
        .any(|item| item.id == id)
    {
        return Err("未安装".into());
    }
    resolve(
        &store,
        &id,
        &state.data_dir.join("plugins").join(&id),
        values,
    )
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
}

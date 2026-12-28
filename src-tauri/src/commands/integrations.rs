#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppleShortcutItemDto {
    pub name: String,
    pub folder: Option<String>,
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PowerToysStatusDto {
    pub supported: bool,
    pub installed: bool,
    pub install_dir: Option<String>,
    pub has_settings_cli: bool,
    pub has_light_switch_cli: bool,
    pub has_awake_cli: bool,
    pub download_url: String,
}

#[tauri::command]
pub fn apple_shortcuts_available() -> bool {
    flickdash_platform::apple_shortcuts::is_available()
}

#[tauri::command]
pub async fn apple_shortcuts_list() -> Result<Vec<AppleShortcutItemDto>, String> {
    let items =
        tauri::async_runtime::spawn_blocking(flickdash_platform::apple_shortcuts::list_shortcuts)
            .await
            .map_err(|_| "error.apple_shortcuts.list_failed".to_string())?
            .map_err(|err| match err {
                flickdash_platform::PlatformError::Unsupported(_) => {
                    "error.apple_shortcuts.unsupported".to_string()
                }
                _ => format!("error.apple_shortcuts.list_failed: {err}"),
            })?;
    Ok(items
        .into_iter()
        .map(|item| AppleShortcutItemDto {
            name: item.name,
            folder: item.folder,
        })
        .collect())
}

#[tauri::command]
pub async fn apple_shortcuts_run(name: String) -> Result<(), String> {
    if !flickdash_platform::apple_shortcuts::is_valid_name(&name) {
        return Err("error.apple_shortcuts.invalid_name".to_string());
    }
    tauri::async_runtime::spawn_blocking(move || {
        flickdash_platform::apple_shortcuts::run_shortcut(&name)
    })
    .await
    .map_err(|_| "error.apple_shortcuts.run_failed".to_string())?
    .map_err(|err| match err {
        flickdash_platform::PlatformError::Unsupported(_) => {
            "error.apple_shortcuts.unsupported".to_string()
        }
        _ => format!("error.apple_shortcuts.run_failed: {err}"),
    })
}

#[tauri::command]
pub async fn apple_shortcuts_view(name: String) -> Result<(), String> {
    if !flickdash_platform::apple_shortcuts::is_valid_name(&name) {
        return Err("error.apple_shortcuts.invalid_name".to_string());
    }
    tauri::async_runtime::spawn_blocking(move || {
        flickdash_platform::apple_shortcuts::view_shortcut(&name)
    })
    .await
    .map_err(|_| "error.apple_shortcuts.view_failed".to_string())?
    .map_err(|err| match err {
        flickdash_platform::PlatformError::Unsupported(_) => {
            "error.apple_shortcuts.unsupported".to_string()
        }
        _ => format!("error.apple_shortcuts.view_failed: {err}"),
    })
}

#[tauri::command]
pub fn powertoys_status() -> PowerToysStatusDto {
    let status = flickdash_platform::powertoys::detect();
    PowerToysStatusDto {
        supported: status.supported,
        installed: status.installed,
        install_dir: status.install_dir,
        has_settings_cli: status.has_settings_cli,
        has_light_switch_cli: status.has_light_switch_cli,
        has_awake_cli: status.has_awake_cli,
        download_url: status.download_url,
    }
}

#[tauri::command]
pub async fn powertoys_modules() -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(flickdash_platform::powertoys::list_modules_json)
        .await
        .map_err(|_| "error.powertoys.modules_failed".to_string())?
        .map_err(|err| match err {
            flickdash_platform::PlatformError::Unsupported(_) => {
                "error.powertoys.not_installed".to_string()
            }
            _ => format!("error.powertoys.modules_failed: {err}"),
        })
}

#[tauri::command]
pub async fn powertoys_set_module_enabled(module_id: String, enabled: bool) -> Result<(), String> {
    if !flickdash_platform::powertoys::is_safe_module_id(&module_id) {
        return Err("error.powertoys.invalid_module_id".to_string());
    }
    tauri::async_runtime::spawn_blocking(move || {
        flickdash_platform::powertoys::set_module_enabled(&module_id, enabled)
    })
    .await
    .map_err(|_| "error.powertoys.action_failed".to_string())?
    .map_err(|err| match err {
        flickdash_platform::PlatformError::Unsupported(_) => {
            "error.powertoys.not_installed".to_string()
        }
        _ => format!("error.powertoys.action_failed: {err}"),
    })
}

#[tauri::command]
pub async fn powertoys_light_switch_status() -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(flickdash_platform::powertoys::light_switch_status_json)
        .await
        .map_err(|_| "error.powertoys.light_switch_failed".to_string())?
        .map_err(|err| match err {
            flickdash_platform::PlatformError::Unsupported(_) => {
                "error.powertoys.not_installed".to_string()
            }
            _ => format!("error.powertoys.light_switch_failed: {err}"),
        })
}

#[tauri::command]
pub async fn powertoys_light_switch_toggle() -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(flickdash_platform::powertoys::light_switch_toggle)
        .await
        .map_err(|_| "error.powertoys.light_switch_failed".to_string())?
        .map_err(|err| match err {
            flickdash_platform::PlatformError::Unsupported(_) => {
                "error.powertoys.not_installed".to_string()
            }
            _ => format!("error.powertoys.light_switch_failed: {err}"),
        })
}

#[tauri::command]
pub async fn powertoys_light_switch_set_mode(mode: String) -> Result<(), String> {
    if !flickdash_platform::powertoys::is_safe_light_switch_mode(&mode) {
        return Err("error.powertoys.invalid_mode".to_string());
    }
    tauri::async_runtime::spawn_blocking(move || {
        flickdash_platform::powertoys::light_switch_set_mode(&mode)
    })
    .await
    .map_err(|_| "error.powertoys.light_switch_failed".to_string())?
    .map_err(|err| match err {
        flickdash_platform::PlatformError::Unsupported(_) => {
            "error.powertoys.not_installed".to_string()
        }
        _ => format!("error.powertoys.light_switch_failed: {err}"),
    })
}

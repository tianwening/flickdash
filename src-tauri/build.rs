use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

const PICKER_KEYS: [&str; 13] = [
    "colorPicker.hud.cancel",
    "colorPicker.hud.copied",
    "colorPicker.hud.copy",
    "colorPicker.hud.copying",
    "colorPicker.hud.cycleFormat",
    "colorPicker.hud.format",
    "colorPicker.hud.freeze",
    "colorPicker.hud.frozen",
    "colorPicker.hud.leftClick",
    "colorPicker.hud.movePixel",
    "colorPicker.hud.recent",
    "colorPicker.hud.rightClick",
    "colorPicker.hud.unfreeze",
];

fn native_overlay_catalog() {
    let locales = PathBuf::from("../src/locales");
    let mut catalog = BTreeMap::new();
    println!("cargo:rerun-if-changed={}", locales.display());
    let Ok(entries) = fs::read_dir(&locales) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|value| value.to_str()) != Some("json") {
            continue;
        }
        let Some(code) = path.file_stem().and_then(|value| value.to_str()) else {
            continue;
        };
        println!("cargo:rerun-if-changed={}", path.display());
        let Ok(source) = fs::read_to_string(&path) else {
            continue;
        };
        let Ok(dictionary) = serde_json::from_str::<serde_json::Value>(&source) else {
            continue;
        };
        let values = PICKER_KEYS.map(|key| {
            dictionary
                .get(key)
                .and_then(serde_json::Value::as_str)
                .unwrap_or_default()
                .to_string()
        });
        catalog.insert(code.to_string(), values);
    }

    let mut output = String::from(
        "// Generated from src/locales by build.rs. Do not edit.\n\
         static NATIVE_CATALOG: &[(&str, [&str; 13])] = &[\n",
    );
    for (code, values) in catalog {
        output.push_str(&format!("    ({code:?}, [\n"));
        for value in values {
            output.push_str(&format!("        {value:?},\n"));
        }
        output.push_str("    ]),\n");
    }
    output.push_str("];\n");
    let target = PathBuf::from(std::env::var_os("OUT_DIR").expect("OUT_DIR"))
        .join("native_overlay_strings.rs");
    fs::write(target, output).expect("write native overlay string catalog");
}

fn main() {
    native_overlay_catalog();
    tauri_build::build()
}

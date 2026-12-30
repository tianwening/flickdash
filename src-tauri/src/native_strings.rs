//! Localised text for native surfaces that have no WebView.
//!
//! The dictionaries in `src/locales` remain the only source. `build.rs`
//! compiles the small native subset from every JSON file, so adding a locale
//! does not require another Rust string table.

use crate::color_picker_protocol::NativeStrings;

include!(concat!(env!("OUT_DIR"), "/native_overlay_strings.rs"));

fn normalize_tag(tag: &str) -> String {
    let normalized = tag.trim().replace('_', "-");
    let mut parts = normalized.split('-').filter(|part| !part.is_empty());
    let Some(language) = parts.next() else {
        return String::new();
    };
    let language = language.to_ascii_lowercase();
    match parts.next() {
        Some(region) if region.len() == 2 => format!("{language}-{}", region.to_ascii_uppercase()),
        Some(rest) => format!("{language}-{rest}"),
        None => language,
    }
}

fn catalog_for(preference: &str) -> Option<&'static [&'static str; 13]> {
    let system = flickdash_platform::locale::system_locale();
    let requested = if preference == "system" || preference.trim().is_empty() {
        system.as_str()
    } else {
        preference
    };
    let tag = normalize_tag(requested);
    if let Some((_, values)) = NATIVE_CATALOG
        .iter()
        .find(|(code, _)| code.eq_ignore_ascii_case(&tag))
    {
        return Some(values);
    }
    let language = tag.split('-').next().unwrap_or("");
    if !language.is_empty() {
        if let Some((_, values)) = NATIVE_CATALOG.iter().find(|(code, _)| {
            code.split('-')
                .next()
                .is_some_and(|candidate| candidate.eq_ignore_ascii_case(language))
        }) {
            return Some(values);
        }
    }
    NATIVE_CATALOG
        .iter()
        .find(|(code, _)| code.eq_ignore_ascii_case("zh-CN"))
        .map(|(_, values)| values)
}

pub fn localized(preference: &str) -> NativeStrings {
    let values = catalog_for(preference).copied().unwrap_or([
        "取消",
        "已复制",
        "复制",
        "正在复制…",
        "切换格式",
        "格式",
        "冻结画面",
        "已冻结",
        "左键",
        "移动 1 px",
        "最近颜色",
        "右键",
        "恢复实时",
    ]);
    NativeStrings {
        cancel: values[0].to_string(),
        copied: values[1].to_string(),
        copy: values[2].to_string(),
        copying: values[3].to_string(),
        cycle_format: values[4].to_string(),
        format: values[5].to_string(),
        freeze: values[6].to_string(),
        frozen: values[7].to_string(),
        left_click: values[8].to_string(),
        move_pixel: values[9].to_string(),
        recent: values[10].to_string(),
        right_click: values[11].to_string(),
        unfreeze: values[12].to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_supported_native_dictionaries_are_complete() {
        for locale in ["zh-CN", "en-US"] {
            let strings = localized(locale);
            for value in [
                strings.copy,
                strings.cancel,
                strings.copied,
                strings.copying,
                strings.left_click,
                strings.right_click,
                strings.cycle_format,
                strings.format,
                strings.move_pixel,
                strings.freeze,
                strings.unfreeze,
                strings.frozen,
                strings.recent,
            ] {
                assert!(
                    !value.trim().is_empty(),
                    "{locale} has an empty native string"
                );
            }
        }
    }
}

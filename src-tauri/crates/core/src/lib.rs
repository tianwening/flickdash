pub mod bookmarks;
pub mod calculator;
pub mod capabilities;
pub mod clipboard;
pub mod color_picker;
pub mod command_hotkey;
pub mod content_index;
pub mod document_preview;
pub mod files;
pub mod fuzzy;
pub mod history;
pub mod host;
pub mod index;
pub mod link;
pub mod manifest;
pub mod model;
pub mod notes;
pub mod oauth;
pub mod open_target;
pub mod permissions;
pub mod protocol;
pub mod rank;
pub mod raycast_import;
pub mod recovery;
pub mod registry;
pub mod secrets;
pub mod settings;
pub mod snippet;
pub mod storage;
pub mod store;
pub mod store_registry;
pub mod tree;
pub mod window_layout;
pub mod workspace;

#[cfg(test)]
fn fixture_dir() -> tempfile::TempDir {
    let target = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target");
    tempfile::Builder::new()
        .disable_cleanup(true)
        .tempdir_in(target)
        .unwrap()
}

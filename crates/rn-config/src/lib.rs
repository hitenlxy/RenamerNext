//! The application's own files: preferences, presets and CSV tables.

mod csv_map;
mod preset;
mod recipes;
mod settings;

pub use csv_map::{CsvError, CsvMapping, CsvRecord, write_csv};
pub use preset::{
    Preset, PresetError, list_presets, read_collection, read_preset, retire_preset, save_as_new,
    save_preset, write_collection, write_preset,
};
pub use recipes::{Recipe, RecipeBook, built_in, own_id};
pub use settings::{Language, Mode, Settings, Theme, data_dir};

use std::io::{self, Write};
use std::path::Path;

/// Replaces one of our own files so that a crash leaves the old or new version.
/// Never used on the user's files that are being renamed.
pub(crate) fn write_atomically(path: &Path, content: &[u8]) -> io::Result<()> {
    let mut temporary = path.as_os_str().to_owned();
    temporary.push(format!(".{}.tmp", std::process::id()));
    let temporary = std::path::PathBuf::from(temporary);
    let mut file = std::fs::File::create(&temporary)?;
    file.write_all(content)?;
    file.sync_all()?;
    drop(file);
    std::fs::rename(&temporary, path)
}

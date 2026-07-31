use std::{
    fmt, fs,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result, bail};
use inquire::{InquireError, Select};

use crate::path_utils;

#[derive(Debug)]
struct PickOption {
    path: PathBuf,
    label: String,
    is_dir: bool,
}

impl fmt::Display for PickOption {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.label)
    }
}

pub fn choose(root: &Path, all: bool, files_only: bool) -> Result<Option<PathBuf>> {
    let root = path_utils::existing_path(root)?;
    if !root.is_dir() {
        bail!("picker root is not a directory: {}", root.display());
    }

    let mut options = Vec::new();
    for entry in fs::read_dir(&root)
        .with_context(|| format!("could not read directory: {}", root.display()))?
    {
        let entry =
            entry.with_context(|| format!("could not read an entry in {}", root.display()))?;
        let path = entry.path();
        let file_name = entry.file_name();
        if path_utils::is_nul_device_name(&file_name) {
            continue;
        }
        let file_type = entry
            .file_type()
            .with_context(|| format!("could not read file type: {}", path.display()))?;
        let name = file_name.to_string_lossy().into_owned();

        if !all && is_hidden(&name, &path) {
            continue;
        }
        if files_only && file_type.is_dir() {
            continue;
        }

        let is_dir = file_type.is_dir();
        let label = if is_dir {
            format!("[dir]  {name}/")
        } else if file_type.is_symlink() {
            format!("[link] {name}")
        } else {
            format!("[file] {name}")
        };
        options.push(PickOption {
            path,
            label,
            is_dir,
        });
    }

    options.sort_by(|left, right| {
        right
            .is_dir
            .cmp(&left.is_dir)
            .then_with(|| left.label.to_lowercase().cmp(&right.label.to_lowercase()))
    });

    if options.is_empty() {
        bail!("no matching entries in {}", root.display());
    }

    let message = format!("Pick from {}", root.display());
    match Select::new(&message, options)
        .with_page_size(15)
        .with_help_message("type to filter, ↑↓ to move, enter to select, esc to cancel")
        .prompt()
    {
        Ok(choice) => Ok(Some(choice.path)),
        Err(InquireError::OperationCanceled | InquireError::OperationInterrupted) => Ok(None),
        Err(error) => Err(error).context("picker failed"),
    }
}

pub fn target_or_choose(
    target: Option<PathBuf>,
    root: Option<PathBuf>,
    all: bool,
    files_only: bool,
) -> Result<Option<PathBuf>> {
    match target {
        Some(path) => Ok(Some(path)),
        None => choose(
            root.as_deref().unwrap_or_else(|| Path::new(".")),
            all,
            files_only,
        ),
    }
}

fn is_hidden(name: &str, path: &Path) -> bool {
    if name.starts_with('.') {
        return true;
    }

    is_hidden_platform(path)
}

#[cfg(windows)]
fn is_hidden_platform(path: &Path) -> bool {
    use std::os::windows::fs::MetadataExt;

    const FILE_ATTRIBUTE_HIDDEN: u32 = 0x2;
    fs::symlink_metadata(path)
        .map(|metadata| metadata.file_attributes() & FILE_ATTRIBUTE_HIDDEN != 0)
        .unwrap_or(false)
}

#[cfg(not(windows))]
fn is_hidden_platform(_path: &Path) -> bool {
    false
}

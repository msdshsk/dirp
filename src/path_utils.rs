use std::{
    ffi::OsStr,
    path::{Component, Path, PathBuf},
};

use anyhow::{Context, Result, bail};

use crate::cli::PathFormat;

pub fn existing_path(path: &Path) -> Result<PathBuf> {
    if !path.exists() {
        bail!("path does not exist: {}", path.display());
    }
    lexical_absolute(path)
}

pub fn lexical_absolute(path: &Path) -> Result<PathBuf> {
    let absolute = std::path::absolute(path)
        .with_context(|| format!("could not make path absolute: {}", path.display()))?;
    Ok(normalize_lexically(&absolute))
}

pub fn format_path(path: &Path, format: PathFormat, real: bool) -> Result<PathBuf> {
    let absolute = if real {
        dunce::canonicalize(path)
            .with_context(|| format!("could not resolve path: {}", path.display()))?
    } else {
        lexical_absolute(path)?
    };

    match format {
        PathFormat::Absolute => Ok(absolute),
        PathFormat::Relative => {
            let current = std::env::current_dir().context("could not read current directory")?;
            let relative = pathdiff::diff_paths(&absolute, current).unwrap_or(absolute);
            if relative.as_os_str().is_empty() {
                Ok(PathBuf::from("."))
            } else {
                Ok(relative)
            }
        }
    }
}

/// Returns true for names that Windows resolves to the NUL device.
///
/// Such entries can be created on a Windows-mounted filesystem from another
/// operating system, but Windows metadata APIs fail when they are addressed.
/// Filter them by name before making any filesystem call.
pub fn is_nul_device_name(name: &OsStr) -> bool {
    let name = name.to_string_lossy();
    let name = name.trim_end_matches([' ', '.']);
    let device_stem = name.split(['.', ':']).next().unwrap_or_default().trim_end();
    device_stem.eq_ignore_ascii_case("nul")
}

fn normalize_lexically(path: &Path) -> PathBuf {
    let mut normalized = PathBuf::new();

    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                if matches!(
                    normalized.components().next_back(),
                    Some(Component::Normal(_))
                ) {
                    normalized.pop();
                }
            }
            Component::Prefix(_) | Component::RootDir | Component::Normal(_) => {
                normalized.push(component.as_os_str());
            }
        }
    }

    normalized
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lexical_absolute_removes_dot_segments() {
        let result = lexical_absolute(Path::new("./src/../Cargo.toml")).unwrap();
        assert!(result.is_absolute());
        assert!(result.ends_with("Cargo.toml"));
        assert!(!result.to_string_lossy().contains(".."));
    }

    #[test]
    fn relative_format_is_relative_to_current_directory() {
        let result = format_path(Path::new("src/main.rs"), PathFormat::Relative, false).unwrap();
        assert_eq!(result, PathBuf::from("src").join("main.rs"));
    }

    #[test]
    fn current_directory_formats_as_dot() {
        let result = format_path(Path::new("."), PathFormat::Relative, false).unwrap();
        assert_eq!(result, PathBuf::from("."));
    }

    #[test]
    fn recognizes_windows_nul_device_names() {
        for name in ["nul", "NUL", "nul.txt", "NuL.log", "nul.", "nul:"] {
            assert!(is_nul_device_name(OsStr::new(name)), "{name}");
        }
    }

    #[test]
    fn does_not_hide_names_that_only_contain_nul() {
        for name in ["null", "annual.txt", "nulled", ".nul", "menu.lst"] {
            assert!(!is_nul_device_name(OsStr::new(name)), "{name}");
        }
    }
}

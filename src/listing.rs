use std::{
    env, fs,
    io::{self, IsTerminal},
    path::Path,
    time::{Duration, SystemTime},
};

use anyhow::{Context, Result};
use chrono::{DateTime, Local};
use humansize::{BINARY, format_size};
use terminal_size::{Width, terminal_size};
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

use crate::path_utils;

#[derive(Clone, Copy, Debug, Default)]
pub struct ListOptions {
    pub hide_hidden: bool,
    pub exact_time: bool,
}

#[derive(Debug)]
struct Entry {
    name: String,
    metadata: fs::Metadata,
    kind: EntryKind,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum EntryKind {
    Directory,
    File,
    Symlink,
    Other,
}

#[derive(Clone, Copy, Debug)]
enum Layout {
    Full { name_width: usize },
    Medium { name_width: usize },
    Compact { name_width: usize },
}

pub fn list(path: &Path, options: ListOptions) -> Result<()> {
    let path = path_utils::existing_path(path)?;
    let entries = collect_entries(&path, options.hide_hidden)?;
    let total_size: u64 = entries
        .iter()
        .filter(|entry| entry.kind == EntryKind::File)
        .map(|entry| entry.metadata.len())
        .sum();
    let directory_count = entries
        .iter()
        .filter(|entry| entry.kind == EntryKind::Directory)
        .count();

    println!("dirp  {}", path.display());
    println!(
        "{} item{} · {} director{} · {}",
        entries.len(),
        plural(entries.len()),
        directory_count,
        if directory_count == 1 { "y" } else { "ies" },
        format_size(total_size, BINARY)
    );

    if entries.is_empty() {
        return Ok(());
    }

    println!();
    render_entries(&entries, options.exact_time);
    Ok(())
}

fn collect_entries(path: &Path, hide_hidden: bool) -> Result<Vec<Entry>> {
    let metadata = fs::symlink_metadata(path)
        .with_context(|| format!("could not read metadata: {}", path.display()))?;
    if !metadata.is_dir() {
        let name = path
            .file_name()
            .unwrap_or(path.as_os_str())
            .to_string_lossy()
            .into_owned();
        return Ok(vec![entry_from_parts(name, metadata)]);
    }

    let mut entries = Vec::new();
    for item in fs::read_dir(path)
        .with_context(|| format!("could not read directory: {}", path.display()))?
    {
        let item =
            item.with_context(|| format!("could not read an entry in {}", path.display()))?;
        let entry_path = item.path();
        let file_name = item.file_name();
        if path_utils::is_nul_device_name(&file_name) {
            continue;
        }
        let name = file_name.to_string_lossy().into_owned();
        let metadata = fs::symlink_metadata(&entry_path)
            .with_context(|| format!("could not read metadata: {}", entry_path.display()))?;

        if hide_hidden && is_hidden(&name, &metadata) {
            continue;
        }
        entries.push(entry_from_parts(name, metadata));
    }

    entries.sort_by(|left, right| {
        sort_rank(left.kind)
            .cmp(&sort_rank(right.kind))
            .then_with(|| left.name.to_lowercase().cmp(&right.name.to_lowercase()))
            .then_with(|| left.name.cmp(&right.name))
    });
    Ok(entries)
}

fn entry_from_parts(name: String, metadata: fs::Metadata) -> Entry {
    let file_type = metadata.file_type();
    let kind = if file_type.is_symlink() {
        EntryKind::Symlink
    } else if file_type.is_dir() {
        EntryKind::Directory
    } else if file_type.is_file() {
        EntryKind::File
    } else {
        EntryKind::Other
    };
    Entry {
        name,
        metadata,
        kind,
    }
}

fn render_entries(entries: &[Entry], exact_time: bool) {
    let width = terminal_size()
        .map(|(Width(width), _)| width as usize)
        .or_else(|| env::var("COLUMNS").ok()?.parse().ok())
        .unwrap_or(100);
    let layout = if width >= 92 {
        Layout::Full {
            name_width: width.saturating_sub(50).max(20),
        }
    } else if width >= 58 {
        Layout::Medium {
            name_width: width.saturating_sub(32).max(16),
        }
    } else {
        Layout::Compact {
            name_width: width.saturating_sub(15).max(12),
        }
    };
    let color = io::stdout().is_terminal() && env::var_os("NO_COLOR").is_none();

    match layout {
        Layout::Full { name_width } => println!(
            "{}  {}  {}  {}  ACCESS",
            pad_right("T", 1),
            pad_right("NAME", name_width),
            pad_left("SIZE", 10),
            pad_right("MODIFIED", 16)
        ),
        Layout::Medium { name_width } => println!(
            "{}  {}  {}  MODIFIED",
            pad_right("T", 1),
            pad_right("NAME", name_width),
            pad_left("SIZE", 10)
        ),
        Layout::Compact { name_width } => println!(
            "{}  {}  SIZE",
            pad_right("T", 1),
            pad_right("NAME", name_width)
        ),
    }

    for entry in entries {
        render_entry(entry, layout, exact_time, color);
    }
}

fn render_entry(entry: &Entry, layout: Layout, exact_time: bool, color: bool) {
    let marker = match entry.kind {
        EntryKind::Directory => "d",
        EntryKind::File => "-",
        EntryKind::Symlink => "l",
        EntryKind::Other => "?",
    };
    let suffix = match entry.kind {
        EntryKind::Directory => "/",
        EntryKind::Symlink => "@",
        EntryKind::File | EntryKind::Other => "",
    };
    let display_name = format!("{}{suffix}", entry.name);
    let size = if entry.kind == EntryKind::File {
        format_size(entry.metadata.len(), BINARY)
    } else {
        "—".to_owned()
    };
    let modified = entry
        .metadata
        .modified()
        .map(|time| format_time(time, exact_time))
        .unwrap_or_else(|_| "unknown".to_owned());
    let access = format_access(entry);

    match layout {
        Layout::Full { name_width } => {
            let name = pad_right(&fit(&display_name, name_width), name_width);
            println!(
                "{}  {}  {}  {}  {}",
                marker,
                paint_name(&name, entry.kind, color),
                pad_left(&size, 10),
                pad_right(&modified, 16),
                access
            );
        }
        Layout::Medium { name_width } => {
            let name = pad_right(&fit(&display_name, name_width), name_width);
            println!(
                "{}  {}  {}  {}",
                marker,
                paint_name(&name, entry.kind, color),
                pad_left(&size, 10),
                modified
            );
        }
        Layout::Compact { name_width } => {
            let name = pad_right(&fit(&display_name, name_width), name_width);
            println!(
                "{}  {}  {}",
                marker,
                paint_name(&name, entry.kind, color),
                pad_left(&size, 10)
            );
        }
    }
}

fn paint_name(name: &str, kind: EntryKind, enabled: bool) -> String {
    if !enabled {
        return name.to_owned();
    }
    let code = match kind {
        EntryKind::Directory => "1;34",
        EntryKind::Symlink => "36",
        EntryKind::File | EntryKind::Other => return name.to_owned(),
    };
    format!("\x1b[{code}m{name}\x1b[0m")
}

fn format_time(time: SystemTime, exact: bool) -> String {
    if exact {
        let local: DateTime<Local> = time.into();
        return local.format("%Y-%m-%d %H:%M").to_string();
    }

    match SystemTime::now().duration_since(time) {
        Ok(age) => relative_age(age),
        Err(error) => format!("in {}", relative_duration(error.duration())),
    }
}

fn relative_age(age: Duration) -> String {
    if age.as_secs() < 5 {
        "just now".to_owned()
    } else {
        format!("{} ago", relative_duration(age))
    }
}

fn relative_duration(duration: Duration) -> String {
    let seconds = duration.as_secs();
    if seconds < 60 {
        format!("{seconds}s")
    } else if seconds < 60 * 60 {
        format!("{}m", seconds / 60)
    } else if seconds < 60 * 60 * 24 {
        format!("{}h", seconds / (60 * 60))
    } else if seconds < 60 * 60 * 24 * 30 {
        format!("{}d", seconds / (60 * 60 * 24))
    } else if seconds < 60 * 60 * 24 * 365 {
        format!("{}mo", seconds / (60 * 60 * 24 * 30))
    } else {
        format!("{}y", seconds / (60 * 60 * 24 * 365))
    }
}

#[cfg(unix)]
fn format_access(entry: &Entry) -> String {
    use std::os::unix::fs::MetadataExt;

    let mode = entry.metadata.mode();
    let mut symbolic = String::with_capacity(9);
    for (index, bit) in [
        0o400, 0o200, 0o100, 0o040, 0o020, 0o010, 0o004, 0o002, 0o001,
    ]
    .into_iter()
    .enumerate()
    {
        let letter = match index % 3 {
            0 => 'r',
            1 => 'w',
            _ => 'x',
        };
        symbolic.push(if mode & bit != 0 { letter } else { '-' });
    }
    format!("{symbolic} {:04o}", mode & 0o7777)
}

#[cfg(windows)]
fn format_access(entry: &Entry) -> String {
    use std::os::windows::fs::MetadataExt;

    const FILE_ATTRIBUTE_HIDDEN: u32 = 0x2;
    const FILE_ATTRIBUTE_SYSTEM: u32 = 0x4;
    const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;

    let attributes = entry.metadata.file_attributes();
    let mut labels = vec![if entry.metadata.permissions().readonly() {
        "read-only"
    } else {
        "read/write"
    }];
    if attributes & FILE_ATTRIBUTE_HIDDEN != 0 {
        labels.push("hidden");
    }
    if attributes & FILE_ATTRIBUTE_SYSTEM != 0 {
        labels.push("system");
    }
    if attributes & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
        labels.push("reparse");
    }
    labels.join(",")
}

#[cfg(not(any(unix, windows)))]
fn format_access(entry: &Entry) -> String {
    if entry.metadata.permissions().readonly() {
        "read-only".to_owned()
    } else {
        "read/write".to_owned()
    }
}

fn is_hidden(name: &str, metadata: &fs::Metadata) -> bool {
    if name.starts_with('.') {
        return true;
    }
    is_hidden_platform(metadata)
}

#[cfg(windows)]
fn is_hidden_platform(metadata: &fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;

    const FILE_ATTRIBUTE_HIDDEN: u32 = 0x2;
    metadata.file_attributes() & FILE_ATTRIBUTE_HIDDEN != 0
}

#[cfg(not(windows))]
fn is_hidden_platform(_metadata: &fs::Metadata) -> bool {
    false
}

fn sort_rank(kind: EntryKind) -> u8 {
    match kind {
        EntryKind::Directory => 0,
        EntryKind::Symlink => 1,
        EntryKind::File => 2,
        EntryKind::Other => 3,
    }
}

fn fit(value: &str, width: usize) -> String {
    if UnicodeWidthStr::width(value) <= width {
        return value.to_owned();
    }
    if width == 0 {
        return String::new();
    }

    let target = width.saturating_sub(1);
    let mut result = String::new();
    let mut used = 0;
    for character in value.chars() {
        let character_width = character.width().unwrap_or(0);
        if used + character_width > target {
            break;
        }
        result.push(character);
        used += character_width;
    }
    result.push('…');
    result
}

fn pad_right(value: &str, width: usize) -> String {
    let padding = width.saturating_sub(UnicodeWidthStr::width(value));
    format!("{value}{}", " ".repeat(padding))
}

fn pad_left(value: &str, width: usize) -> String {
    let padding = width.saturating_sub(UnicodeWidthStr::width(value));
    format!("{}{value}", " ".repeat(padding))
}

fn plural(count: usize) -> &'static str {
    if count == 1 { "" } else { "s" }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn truncates_using_display_width() {
        assert_eq!(fit("abcdef", 4), "abc…");
        assert!(UnicodeWidthStr::width(fit("日本語.txt", 6).as_str()) <= 6);
    }

    #[test]
    fn formats_relative_time_units() {
        assert_eq!(relative_age(Duration::from_secs(30)), "30s ago");
        assert_eq!(relative_age(Duration::from_secs(60 * 90)), "1h ago");
        assert_eq!(
            relative_age(Duration::from_secs(60 * 60 * 24 * 3)),
            "3d ago"
        );
    }

    #[test]
    fn collects_directories_before_files_and_hides_dotfiles() {
        let directory = tempfile::tempdir().unwrap();
        fs::write(directory.path().join("z.txt"), "z").unwrap();
        fs::create_dir(directory.path().join("alpha")).unwrap();
        fs::write(directory.path().join(".hidden"), "hidden").unwrap();

        let entries = collect_entries(directory.path(), true).unwrap();
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].name, "alpha");
        assert_eq!(entries[1].name, "z.txt");
    }

    #[test]
    fn default_collection_includes_dotfiles() {
        let directory = tempfile::tempdir().unwrap();
        fs::write(directory.path().join("visible"), "visible").unwrap();
        fs::write(directory.path().join(".env"), "secret").unwrap();

        let entries = collect_entries(directory.path(), false).unwrap();
        assert!(entries.iter().any(|entry| entry.name == ".env"));
        assert!(entries.iter().any(|entry| entry.name == "visible"));
    }
}

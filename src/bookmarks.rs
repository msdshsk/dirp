use std::{
    env, fmt, fs,
    io::Write,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result, anyhow, bail};
use inquire::{InquireError, Select};
use serde::{Deserialize, Serialize};

use crate::{
    bookmark_editor,
    cli::{MarkArgs, PickDestination},
    path_utils,
};

const STORE_VERSION: u32 = 1;

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Bookmark {
    pub name: String,
    pub path: PathBuf,
}

#[derive(Clone, Debug)]
pub struct BookmarkStore {
    file_path: PathBuf,
    bookmarks: Vec<Bookmark>,
}

#[derive(Debug, Serialize, Deserialize)]
struct StoredBookmarks {
    #[serde(default = "store_version")]
    version: u32,
    #[serde(default)]
    bookmarks: Vec<Bookmark>,
}

#[derive(Debug)]
struct BookmarkChoice {
    bookmark: Bookmark,
}

impl fmt::Display for BookmarkChoice {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "{:<20}  {}",
            self.bookmark.name,
            self.bookmark.path.display()
        )
    }
}

pub fn run(args: MarkArgs) -> Result<()> {
    let mut store = BookmarkStore::load()?;

    if args.edit {
        return bookmark_editor::edit(&mut store);
    }

    if let Some(path) = args.path {
        let path = path_utils::existing_path(&path)?;
        if !path.is_dir() {
            bail!("bookmarks must point to directories: {}", path.display());
        }
        let name = args.name.unwrap_or_else(|| default_name(&path));
        validate_name(&name)?;
        store.add(name.clone(), path.clone())?;
        store.save()?;
        eprintln!("✓ marked  {name}  {}", path.display());
        return Ok(());
    }

    let Some(bookmark) = choose(&store)? else {
        return Ok(());
    };
    write_destination(&bookmark.path, args.to)
}

impl BookmarkStore {
    pub fn load() -> Result<Self> {
        Self::load_from(config_file()?)
    }

    fn load_from(file_path: PathBuf) -> Result<Self> {
        let backup_path = backup_path(&file_path);
        let source = if file_path.exists() {
            Some(&file_path)
        } else if backup_path.exists() {
            Some(&backup_path)
        } else {
            None
        };

        let bookmarks = match source {
            Some(source) => {
                let bytes = fs::read(source)
                    .with_context(|| format!("could not read bookmarks: {}", source.display()))?;
                let stored: StoredBookmarks = serde_json::from_slice(&bytes)
                    .with_context(|| format!("invalid bookmark file: {}", source.display()))?;
                if stored.version != STORE_VERSION {
                    bail!(
                        "unsupported bookmark file version {} in {}",
                        stored.version,
                        source.display()
                    );
                }
                stored.bookmarks
            }
            None => Vec::new(),
        };

        Ok(Self {
            file_path,
            bookmarks,
        })
    }

    #[cfg(test)]
    pub(crate) fn load_from_for_test(file_path: PathBuf) -> Self {
        Self {
            file_path,
            bookmarks: Vec::new(),
        }
    }

    pub fn save(&self) -> Result<()> {
        let parent = self
            .file_path
            .parent()
            .ok_or_else(|| anyhow!("bookmark file has no parent directory"))?;
        fs::create_dir_all(parent).with_context(|| {
            format!("could not create bookmark directory: {}", parent.display())
        })?;

        let stored = StoredBookmarks {
            version: STORE_VERSION,
            bookmarks: self.bookmarks.clone(),
        };
        let mut bytes = serde_json::to_vec_pretty(&stored).context("could not encode bookmarks")?;
        bytes.push(b'\n');

        let temporary = self
            .file_path
            .with_extension(format!("json.{}.tmp", std::process::id()));
        let mut file = fs::File::create(&temporary)
            .with_context(|| format!("could not create {}", temporary.display()))?;
        file.write_all(&bytes)
            .with_context(|| format!("could not write {}", temporary.display()))?;
        file.sync_all()
            .with_context(|| format!("could not flush {}", temporary.display()))?;

        replace_with_backup(&temporary, &self.file_path)
    }

    pub fn bookmarks(&self) -> &[Bookmark] {
        &self.bookmarks
    }

    pub fn add(&mut self, name: String, path: PathBuf) -> Result<()> {
        validate_name(&name)?;
        if let Some(existing) = self.find_name(&name) {
            if existing.path == path {
                bail!("bookmark already exists: {name}");
            }
            bail!(
                "bookmark name already exists: {name} -> {}",
                existing.path.display()
            );
        }
        self.bookmarks.push(Bookmark { name, path });
        self.sort();
        Ok(())
    }

    pub fn rename(&mut self, index: usize, name: String) -> Result<()> {
        validate_name(&name)?;
        if self
            .bookmarks
            .iter()
            .enumerate()
            .any(|(other, bookmark)| other != index && bookmark.name.eq_ignore_ascii_case(&name))
        {
            bail!("bookmark name already exists: {name}");
        }
        let bookmark = self
            .bookmarks
            .get_mut(index)
            .ok_or_else(|| anyhow!("bookmark selection is out of range"))?;
        bookmark.name = name;
        self.sort();
        Ok(())
    }

    pub fn update_path(&mut self, index: usize, path: PathBuf) -> Result<()> {
        if !path.is_dir() {
            bail!("bookmark path is not a directory: {}", path.display());
        }
        let bookmark = self
            .bookmarks
            .get_mut(index)
            .ok_or_else(|| anyhow!("bookmark selection is out of range"))?;
        bookmark.path = path;
        Ok(())
    }

    pub fn remove(&mut self, index: usize) -> Result<Bookmark> {
        if index >= self.bookmarks.len() {
            bail!("bookmark selection is out of range");
        }
        Ok(self.bookmarks.remove(index))
    }

    pub fn file_path(&self) -> &Path {
        &self.file_path
    }

    fn find_name(&self, name: &str) -> Option<&Bookmark> {
        self.bookmarks
            .iter()
            .find(|bookmark| bookmark.name.eq_ignore_ascii_case(name))
    }

    fn sort(&mut self) {
        self.bookmarks.sort_by(|left, right| {
            left.name
                .to_lowercase()
                .cmp(&right.name.to_lowercase())
                .then_with(|| left.name.cmp(&right.name))
        });
    }
}

fn choose(store: &BookmarkStore) -> Result<Option<Bookmark>> {
    let missing = store
        .bookmarks()
        .iter()
        .filter(|bookmark| !bookmark.path.is_dir())
        .count();
    let options: Vec<BookmarkChoice> = store
        .bookmarks()
        .iter()
        .filter(|bookmark| bookmark.path.is_dir())
        .cloned()
        .map(|bookmark| BookmarkChoice { bookmark })
        .collect();

    if options.is_empty() {
        if missing > 0 {
            bail!("all bookmarks are missing; repair them with `dirp mark --edit`");
        }
        bail!("no bookmarks yet; add one with `dirp mark .`");
    }
    if missing > 0 {
        eprintln!("note: {missing} missing bookmark(s) hidden; use `dirp mark --edit`");
    }

    match Select::new("Jump to bookmark", options)
        .with_page_size(15)
        .with_help_message("type to filter, ↑↓ to move, enter to jump, esc to cancel")
        .prompt()
    {
        Ok(choice) => Ok(Some(choice.bookmark)),
        Err(InquireError::OperationCanceled | InquireError::OperationInterrupted) => Ok(None),
        Err(error) => Err(error).context("bookmark picker failed"),
    }
}

fn write_destination(path: &Path, destination: PickDestination) -> Result<()> {
    match destination {
        PickDestination::Stdout => {
            println!("{}", path.display());
            Ok(())
        }
        PickDestination::Clipboard => {
            let mut clipboard =
                arboard::Clipboard::new().context("clipboard is unavailable; try --to stdout")?;
            clipboard
                .set_text(path.to_string_lossy().into_owned())
                .context("could not write to clipboard; try --to stdout")?;
            eprintln!("✓ copied  {}", path.display());
            Ok(())
        }
    }
}

pub fn default_name(path: &Path) -> String {
    path.file_name()
        .filter(|name| !name.is_empty())
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| {
            let root = path.to_string_lossy();
            let trimmed = root.trim_matches(['/', '\\']);
            if trimmed.is_empty() {
                "root".to_owned()
            } else {
                trimmed.trim_end_matches(':').to_owned()
            }
        })
}

pub fn validate_name(name: &str) -> Result<()> {
    if name.trim().is_empty() {
        bail!("bookmark name cannot be empty");
    }
    if name.chars().any(char::is_control) {
        bail!("bookmark name cannot contain control characters");
    }
    Ok(())
}

fn config_file() -> Result<PathBuf> {
    if let Some(directory) = env::var_os("DIRP_CONFIG_DIR") {
        return Ok(PathBuf::from(directory).join("marks.json"));
    }

    #[cfg(windows)]
    let base = env::var_os("APPDATA")
        .map(PathBuf::from)
        .or_else(|| env::var_os("USERPROFILE").map(|home| PathBuf::from(home).join(".config")));

    #[cfg(not(windows))]
    let base = env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")));

    base.map(|base| base.join("dirp").join("marks.json"))
        .ok_or_else(|| anyhow!("could not determine config directory; set DIRP_CONFIG_DIR"))
}

fn replace_with_backup(temporary: &Path, destination: &Path) -> Result<()> {
    let backup = backup_path(destination);
    if backup.exists() {
        fs::remove_file(&backup)
            .with_context(|| format!("could not remove old backup: {}", backup.display()))?;
    }
    let had_destination = destination.exists();
    if had_destination {
        fs::rename(destination, &backup).with_context(|| {
            format!("could not back up bookmark file: {}", destination.display())
        })?;
    }

    if let Err(error) = fs::rename(temporary, destination) {
        if had_destination {
            let _ = fs::rename(&backup, destination);
        }
        return Err(error).with_context(|| format!("could not replace {}", destination.display()));
    }
    if had_destination {
        fs::remove_file(&backup)
            .with_context(|| format!("could not remove backup: {}", backup.display()))?;
    }
    Ok(())
}

fn backup_path(path: &Path) -> PathBuf {
    path.with_extension("json.bak")
}

const fn store_version() -> u32 {
    STORE_VERSION
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store(path: &Path) -> BookmarkStore {
        BookmarkStore {
            file_path: path.join("marks.json"),
            bookmarks: Vec::new(),
        }
    }

    #[test]
    fn saves_and_loads_unicode_bookmarks() {
        let directory = tempfile::tempdir().unwrap();
        let mut store = store(directory.path());
        store
            .add("プロジェクト".to_owned(), directory.path().to_owned())
            .unwrap();
        store.save().unwrap();

        let loaded = BookmarkStore::load_from(store.file_path.clone()).unwrap();
        assert_eq!(loaded.bookmarks(), store.bookmarks());
    }

    #[test]
    fn bookmark_names_are_case_insensitively_unique() {
        let directory = tempfile::tempdir().unwrap();
        let mut store = store(directory.path());
        store
            .add("Scripts".to_owned(), directory.path().to_owned())
            .unwrap();
        assert!(
            store
                .add("scripts".to_owned(), PathBuf::from("elsewhere"))
                .is_err()
        );
    }

    #[test]
    fn default_name_uses_directory_basename() {
        assert_eq!(default_name(Path::new("work/project")), "project");
    }
}

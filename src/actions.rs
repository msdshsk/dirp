use std::{
    env, fs,
    io::{self, IsTerminal, Read, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

use anyhow::{Context, Result, anyhow, bail};

use crate::{
    cli::{PagerMode, PickArgs, PickDestination, TargetArgs, ViewArgs},
    listing::{self, ListOptions},
    path_utils, picker,
};

pub fn view(args: ViewArgs) -> Result<()> {
    let all = args.target.all;
    let Some(path) = resolve_target(args.target, true)? else {
        return Ok(());
    };
    let path = path_utils::existing_path(&path)?;

    if path.is_dir() {
        return listing::list(
            &path,
            ListOptions {
                hide_hidden: !all,
                exact_time: false,
            },
        );
    }

    ensure_probably_text(&path)?;
    let use_pager = match args.pager {
        PagerMode::Always => true,
        PagerMode::Never => false,
        PagerMode::Auto => io::stdout().is_terminal(),
    };

    if use_pager && run_pager(&path, args.pager == PagerMode::Always)? {
        return Ok(());
    }

    stream_file(&path)
}

pub fn edit(args: TargetArgs) -> Result<()> {
    let interactive = args.target.is_none();
    let Some(path) = resolve_target(args, true)? else {
        return Ok(());
    };
    let path = if interactive {
        path_utils::existing_path(&path)?
    } else {
        path_utils::lexical_absolute(&path)?
    };
    if path.is_dir() {
        bail!("cannot edit a directory: {}", path.display());
    }
    if !path.exists() {
        let Some(parent) = path.parent() else {
            bail!("cannot determine parent directory for {}", path.display());
        };
        if !parent.is_dir() {
            bail!("parent directory does not exist: {}", parent.display());
        }
    }

    let editor = env::var("VISUAL")
        .or_else(|_| env::var("EDITOR"))
        .unwrap_or_else(|_| default_editor().to_owned());
    let parts = shell_words::split(&editor)
        .with_context(|| format!("could not parse editor command: {editor}"))?;
    let (program, editor_args) = parts
        .split_first()
        .ok_or_else(|| anyhow!("editor command is empty"))?;
    let status = Command::new(program)
        .args(editor_args)
        .arg(&path)
        .status()
        .with_context(|| format!("could not start editor: {program}"))?;
    if !status.success() {
        bail!("editor exited with {status}");
    }
    Ok(())
}

pub fn open_path(args: TargetArgs) -> Result<()> {
    let Some(path) = resolve_target(args, false)? else {
        return Ok(());
    };
    let path = path_utils::existing_path(&path)?;
    open::that_detached(&path).with_context(|| format!("could not open {}", path.display()))
}

pub fn pick(args: PickArgs) -> Result<()> {
    let Some(path) = resolve_target(args.target, false)? else {
        return Ok(());
    };
    let path = path_utils::existing_path(&path)?;
    let formatted = path_utils::format_path(&path, args.format, args.real)?;
    let text = formatted.to_string_lossy().into_owned();

    match args.to {
        PickDestination::Stdout => {
            println!("{text}");
            Ok(())
        }
        PickDestination::Clipboard => {
            let mut clipboard =
                arboard::Clipboard::new().context("clipboard is unavailable; try --to stdout")?;
            clipboard
                .set_text(text)
                .context("could not write to clipboard; try --to stdout")?;
            eprintln!("✓ copied  {}", formatted.display());
            Ok(())
        }
    }
}

fn resolve_target(args: TargetArgs, files_only: bool) -> Result<Option<PathBuf>> {
    picker::target_or_choose(args.target, args.in_dir, args.all, files_only)
}

fn ensure_probably_text(path: &Path) -> Result<()> {
    let mut file =
        fs::File::open(path).with_context(|| format!("could not open {}", path.display()))?;
    let mut sample = [0_u8; 8192];
    let count = file
        .read(&mut sample)
        .with_context(|| format!("could not read {}", path.display()))?;
    if sample[..count].contains(&0) {
        bail!("file appears to be binary: {}", path.display());
    }
    Ok(())
}

fn stream_file(path: &Path) -> Result<()> {
    let mut file =
        fs::File::open(path).with_context(|| format!("could not open {}", path.display()))?;
    let mut stdout = io::stdout().lock();
    io::copy(&mut file, &mut stdout)
        .with_context(|| format!("could not display {}", path.display()))?;
    stdout.flush().context("could not flush stdout")
}

fn run_pager(path: &Path, required: bool) -> Result<bool> {
    let (program, arguments) = pager_command()?;
    let status = Command::new(&program)
        .args(&arguments)
        .arg(path)
        .stdin(Stdio::inherit())
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit())
        .status();

    match status {
        Ok(status) if status.success() => Ok(true),
        Ok(status) if required => Err(anyhow!("pager exited with {status}")),
        Ok(_) => Ok(false),
        Err(error) if error.kind() == io::ErrorKind::NotFound && !required => Ok(false),
        Err(error) => Err(error).with_context(|| format!("could not start pager: {program}")),
    }
}

fn pager_command() -> Result<(String, Vec<String>)> {
    if let Ok(specification) = env::var("PAGER") {
        let mut parts = shell_words::split(&specification)
            .with_context(|| format!("could not parse PAGER: {specification}"))?;
        if parts.is_empty() {
            bail!("PAGER is empty");
        }
        let program = parts.remove(0);
        return Ok((program, parts));
    }

    #[cfg(windows)]
    {
        Ok(("more.com".to_owned(), Vec::new()))
    }
    #[cfg(not(windows))]
    {
        Ok(("less".to_owned(), vec!["-RFX".to_owned()]))
    }
}

#[cfg(windows)]
fn default_editor() -> &'static str {
    "notepad.exe"
}

#[cfg(not(windows))]
fn default_editor() -> &'static str {
    "vi"
}

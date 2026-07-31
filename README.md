# dirp

`dirp` is a transient directory inspector and action launcher. It is intended
for the space between a plain `ls`/`dir` listing and a persistent terminal file
manager.

If you forget any of the commands, open the built-in interactive manual:

```console
dirp help
dirp help pick
dirp help --plain
```

The default command prints an adaptive directory summary and immediately
returns to the shell:

```console
dirp
dirp ./src
dirp -h
dirp -h --exact-time
```

The default listing includes dot-prefixed entries and operating-system hidden
entries. Use `-h` or `--hide` for a quieter listing. Since `-h` means hide,
the short command reference is available as `dirp --help`.

Entries that resolve to the Windows `NUL` device (for example `nul` or
`NUL.txt`) are skipped before metadata is read. This prevents stray device-name
files from breaking a complete listing on Windows.

Actions accept a known path directly. When the path is omitted, `dirp` opens a
small fuzzy picker for the current directory:

```console
dirp view README.md
dirp view
dirp edit
dirp open Cargo.toml
```

`pick` sends an absolute path to the clipboard:

```console
dirp pick .
dirp pick README.md
dirp pick
```

Use `--in` to pick from another directory, and `--to stdout` for shell
composition:

```console
dirp pick --in src
dirp pick README.md --to stdout
dirp pick README.md --format relative --to stdout
```

By default, path spelling is preserved. Add `--real` when symbolic links and
junctions should be resolved.

## Directory bookmarks

Add directories to the bookmark store:

```console
dirp mark .
dirp mark D:\scripts --name project
```

With shell integration installed, a bare `dirp mark` opens an inline fuzzy
picker and changes the working directory of the current PowerShell or Bash
session. Bookmark management is kept in a separate full-screen TUI:

```console
dirp mark
dirp mark --edit
```

The editor supports adding the current directory, renaming bookmarks, changing
paths, deletion, copying, and opening a directory. Missing paths remain visible
in the editor but are omitted from the jump picker.

Bookmark files are stored separately per environment:

- Windows: `%APPDATA%\dirp\marks.json`
- Linux/WSL: `$XDG_CONFIG_HOME/dirp/marks.json` or `~/.config/dirp/marks.json`

Set `DIRP_CONFIG_DIR` to override the containing directory.

## Environment

- `VISUAL`, then `EDITOR`, controls `dirp edit`.
- `PAGER` controls `dirp view`.
- `NO_COLOR` disables colored directory names.

Without those variables, `dirp` uses `notepad.exe`/`more.com` on Windows and
`vi`/`less` on Unix-like systems.

## Installation on Windows and WSL

From PowerShell, run:

```powershell
.\install.ps1
```

The installer uses Cargo to build and install the current source in both
environments:

- Windows: `%CARGO_HOME%\bin\dirp.exe` (normally `%USERPROFILE%\.cargo\bin`)
- Default WSL distribution: `$CARGO_HOME/bin/dirp` (normally
  `$HOME/.cargo/bin/dirp`)

Both Windows and the default WSL distribution must already have `cargo`
installed. The script uses `wsl.exe` without a distribution name, so the
current default distribution is selected.

To install only one side:

```powershell
.\install.ps1 -SkipWsl
.\install.ps1 -SkipWindows
```

Install the shell wrapper that lets `dirp mark` change the current shell's
working directory:

```powershell
.\install.ps1 -ShellIntegration
```

This adds a managed block to the current user's PowerShell all-hosts profile
and the default WSL user's `~/.bashrc`. Existing files are backed up with a
`.dirp-backup` suffix before the block is added or updated. Restart the shell
after installation.

Run the installer again after changing the source; Cargo replaces the previous
binary.

## Development

```console
cargo test
cargo run -- .
cargo run -- pick Cargo.toml --to stdout
```

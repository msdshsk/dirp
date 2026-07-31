use std::path::PathBuf;

use clap::{Args, Parser, Subcommand, ValueEnum};

#[derive(Debug, Parser)]
#[command(
    name = "dirp",
    version,
    about = "Inspect a directory, then move directly to the next action",
    disable_help_subcommand = true,
    disable_help_flag = true
)]
pub struct Cli {
    /// Directory or file to inspect
    #[arg(value_name = "PATH", default_value = ".")]
    pub path: PathBuf,

    /// Hide dot-prefixed and operating-system hidden entries
    #[arg(short = 'h', long)]
    pub hide: bool,

    /// Print the short command reference
    #[arg(long = "help", action = clap::ArgAction::Help)]
    pub help: Option<bool>,

    /// Show exact local timestamps instead of relative times
    #[arg(long)]
    pub exact_time: bool,

    #[command(subcommand)]
    pub command: Option<Command>,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Select a file and view it with a pager
    View(ViewArgs),

    /// Select a file and open it in $VISUAL or $EDITOR
    Edit(TargetArgs),

    /// Select a path and open it with the operating system
    Open(TargetArgs),

    /// Select a path and send its name to the clipboard or stdout
    Pick(PickArgs),

    /// Bookmark a directory or jump to a bookmarked directory
    Mark(MarkArgs),

    /// Open the detailed, interactive manual
    Help(HelpArgs),

    /// Print shell integration code
    #[command(hide = true)]
    ShellInit(ShellInitArgs),
}

#[derive(Debug, Args)]
pub struct TargetArgs {
    /// Use this path directly instead of showing the picker
    #[arg(value_name = "PATH")]
    pub target: Option<PathBuf>,

    /// Pick an entry from this directory
    #[arg(long = "in", value_name = "DIR", conflicts_with = "target")]
    pub in_dir: Option<PathBuf>,

    /// Include hidden entries in the picker
    #[arg(short, long)]
    pub all: bool,
}

#[derive(Debug, Args)]
pub struct ViewArgs {
    #[command(flatten)]
    pub target: TargetArgs,

    /// Control whether a pager is used
    #[arg(long, value_enum, default_value_t = PagerMode::Auto)]
    pub pager: PagerMode,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, ValueEnum)]
pub enum PagerMode {
    #[default]
    Auto,
    Always,
    Never,
}

#[derive(Debug, Args)]
pub struct PickArgs {
    #[command(flatten)]
    pub target: TargetArgs,

    /// Destination for the selected path
    #[arg(long, value_enum, default_value_t = PickDestination::Clipboard)]
    pub to: PickDestination,

    /// Representation of the selected path
    #[arg(long, value_enum, default_value_t = PathFormat::Absolute)]
    pub format: PathFormat,

    /// Resolve symbolic links and junctions
    #[arg(long)]
    pub real: bool,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, ValueEnum)]
pub enum PickDestination {
    #[default]
    Clipboard,
    Stdout,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, ValueEnum)]
pub enum PathFormat {
    #[default]
    Absolute,
    Relative,
}

#[derive(Debug, Args)]
pub struct MarkArgs {
    /// Directory to bookmark; omit it to choose a destination
    #[arg(value_name = "PATH", conflicts_with = "edit")]
    pub path: Option<PathBuf>,

    /// Name for a new bookmark
    #[arg(long, value_name = "NAME", requires = "path")]
    pub name: Option<String>,

    /// Open the bookmark management TUI
    #[arg(long, conflicts_with_all = ["path", "name", "to"])]
    pub edit: bool,

    /// Destination for the selected bookmark path
    #[arg(long, value_enum, default_value_t = PickDestination::Stdout, conflicts_with = "path")]
    pub to: PickDestination,
}

#[derive(Debug, Args)]
pub struct ShellInitArgs {
    #[arg(value_enum)]
    pub shell: Shell,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, ValueEnum)]
pub enum Shell {
    Powershell,
    Bash,
}

#[derive(Debug, Args)]
pub struct HelpArgs {
    /// Open the manual at this topic
    #[arg(value_enum)]
    pub topic: Option<HelpTopic>,

    /// Print text without opening the TUI
    #[arg(long)]
    pub plain: bool,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, ValueEnum)]
pub enum HelpTopic {
    #[default]
    Quick,

    #[value(alias = "ls")]
    Listing,

    #[value(alias = "picker")]
    Choosing,

    #[value(alias = "bookmark")]
    Marks,

    Actions,

    #[value(alias = "clipboard")]
    Pick,

    Recipes,

    #[value(alias = "env")]
    Environment,

    Troubleshooting,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_default_listing() {
        let cli = Cli::try_parse_from(["dirp"]).unwrap();
        assert_eq!(cli.path, PathBuf::from("."));
        assert!(!cli.hide);
        assert!(cli.command.is_none());
    }

    #[test]
    fn short_h_hides_entries_instead_of_showing_help() {
        let cli = Cli::try_parse_from(["dirp", "-h"]).unwrap();
        assert!(cli.hide);
        assert!(cli.command.is_none());
    }

    #[test]
    fn long_help_still_displays_help() {
        let error = Cli::try_parse_from(["dirp", "--help"]).unwrap_err();
        assert_eq!(error.kind(), clap::error::ErrorKind::DisplayHelp);
    }

    #[test]
    fn parses_direct_pick() {
        let cli =
            Cli::try_parse_from(["dirp", "pick", "README.md", "--to", "stdout", "--real"]).unwrap();

        let Some(Command::Pick(args)) = cli.command else {
            panic!("expected pick command");
        };
        assert_eq!(args.target.target, Some(PathBuf::from("README.md")));
        assert_eq!(args.to, PickDestination::Stdout);
        assert!(args.real);
    }

    #[test]
    fn rejects_target_and_picker_root_together() {
        assert!(Cli::try_parse_from(["dirp", "pick", ".", "--in", "src"]).is_err());
    }

    #[test]
    fn parses_custom_help_topic() {
        let cli = Cli::try_parse_from(["dirp", "help", "clipboard"]).unwrap();

        let Some(Command::Help(args)) = cli.command else {
            panic!("expected help command");
        };
        assert_eq!(args.topic, Some(HelpTopic::Pick));
        assert!(!args.plain);
    }

    #[test]
    fn parses_mark_add_and_edit_modes() {
        let cli = Cli::try_parse_from(["dirp", "mark", ".", "--name", "workspace"]).unwrap();
        let Some(Command::Mark(args)) = cli.command else {
            panic!("expected mark command");
        };
        assert_eq!(args.path, Some(PathBuf::from(".")));
        assert_eq!(args.name.as_deref(), Some("workspace"));

        let cli = Cli::try_parse_from(["dirp", "mark", "--edit"]).unwrap();
        let Some(Command::Mark(args)) = cli.command else {
            panic!("expected mark command");
        };
        assert!(args.edit);
    }

    #[test]
    fn mark_edit_rejects_add_arguments() {
        assert!(Cli::try_parse_from(["dirp", "mark", ".", "--edit"]).is_err());
    }
}

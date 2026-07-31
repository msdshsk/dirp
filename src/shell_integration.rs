use crate::cli::Shell;

const POWERSHELL: &str = r#"# dirp mark needs a shell function because an executable cannot change
# the working directory of its parent shell.
function global:dirp {
    if ($args.Count -eq 1 -and $args[0] -eq 'mark') {
        $destination = & dirp.exe mark --to stdout
        $dirpExitCode = $LASTEXITCODE

        if ($dirpExitCode -eq 0 -and -not [string]::IsNullOrWhiteSpace($destination)) {
            Set-Location -LiteralPath $destination
        }
        return
    }

    & dirp.exe @args
}"#;

const BASH: &str = r#"# dirp mark needs a shell function because an executable cannot change
# the working directory of its parent shell.
dirp() {
    if [[ $# -eq 1 && "$1" == "mark" ]]; then
        local destination
        destination="$(command dirp mark --to stdout)" || return $?
        if [[ -n "$destination" ]]; then
            builtin cd -- "$destination"
        fi
        return
    fi

    command dirp "$@"
}"#;

pub fn print(shell: Shell) -> anyhow::Result<()> {
    println!("{}", source(shell));
    Ok(())
}

pub fn source(shell: Shell) -> &'static str {
    match shell {
        Shell::Powershell => POWERSHELL,
        Shell::Bash => BASH,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wrappers_only_intercept_bare_mark() {
        for source in [POWERSHELL, BASH] {
            assert!(source.contains("mark"));
            assert!(source.contains("--to stdout"));
        }
        assert!(POWERSHELL.contains("dirp.exe @args"));
        assert!(BASH.contains("command dirp \"$@\""));
    }
}

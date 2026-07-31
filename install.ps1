<#
.SYNOPSIS
Builds and installs dirp on Windows and the default WSL distribution.

.DESCRIPTION
Runs `cargo install --path` twice:

1. On Windows, installing dirp into Cargo's Windows bin directory.
2. Through wsl.exe, installing dirp into Cargo's bin directory in the
   default WSL distribution.

The script is safe to run again after changing the source. `--force` replaces
the previously installed dirp binary.

.PARAMETER SkipWindows
Skips the Windows installation.

.PARAMETER SkipWsl
Skips the WSL installation.

.PARAMETER ShellIntegration
Installs the `dirp` shell function that lets `dirp mark` change the working
directory of the parent PowerShell or Bash process. Existing profile files are
backed up before their managed dirp block is added or updated.

.EXAMPLE
.\install.ps1

.EXAMPLE
.\install.ps1 -SkipWsl

.EXAMPLE
.\install.ps1 -SkipWindows

.EXAMPLE
.\install.ps1 -ShellIntegration
#>

[CmdletBinding()]
param(
    [switch]$SkipWindows,
    [switch]$SkipWsl,
    [switch]$ShellIntegration
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

$projectRoot = $PSScriptRoot
$manifestPath = Join-Path -Path $projectRoot -ChildPath 'Cargo.toml'

function Write-Step {
    param([Parameter(Mandatory)][string]$Message)

    Write-Host ''
    Write-Host "==> $Message" -ForegroundColor Cyan
}

function Invoke-CheckedCommand {
    param(
        [Parameter(Mandatory)][string]$Command,
        [Parameter(Mandatory)][string[]]$ArgumentList,
        [Parameter(Mandatory)][string]$FailureMessage
    )

    & $Command @ArgumentList
    $exitCode = $LASTEXITCODE
    if ($exitCode -ne 0) {
        throw "$FailureMessage (exit code: $exitCode)"
    }
}

function Get-WindowsCargoRoot {
    if ($env:CARGO_INSTALL_ROOT) {
        return $env:CARGO_INSTALL_ROOT
    }
    if ($env:CARGO_HOME) {
        return $env:CARGO_HOME
    }
    return Join-Path -Path $env:USERPROFILE -ChildPath '.cargo'
}

function Test-DirectoryInPath {
    param([Parameter(Mandatory)][string]$Directory)

    $expected = [System.IO.Path]::GetFullPath($Directory).TrimEnd('\')
    foreach ($entry in $env:PATH -split ';') {
        if ([string]::IsNullOrWhiteSpace($entry)) {
            continue
        }
        try {
            $candidate = [System.IO.Path]::GetFullPath(
                [Environment]::ExpandEnvironmentVariables($entry)
            ).TrimEnd('\')
            if ($candidate -ieq $expected) {
                return $true
            }
        }
        catch {
            # Ignore malformed PATH entries; Cargo will still install normally.
        }
    }
    return $false
}

function Set-DirpPowerShellIntegration {
    param(
        [Parameter(Mandatory)][string]$ProfilePath,
        [Parameter(Mandatory)][string]$IntegrationSource
    )

    $startMarker = '# >>> dirp shell integration >>>'
    $endMarker = '# <<< dirp shell integration <<<'
    $newline = [Environment]::NewLine
    $existing = if (Test-Path -LiteralPath $ProfilePath -PathType Leaf) {
        [System.IO.File]::ReadAllText($ProfilePath)
    }
    else {
        ''
    }

    $pattern = '(?ms)^' + [regex]::Escape($startMarker) +
        '.*?^' + [regex]::Escape($endMarker) + '\s*'
    $withoutOldBlock = [regex]::Replace($existing, $pattern, '').TrimEnd()
    $managedBlock = $startMarker + $newline +
        $IntegrationSource.TrimEnd() + $newline + $endMarker
    $updated = if ([string]::IsNullOrWhiteSpace($withoutOldBlock)) {
        $managedBlock + $newline
    }
    else {
        $withoutOldBlock + $newline + $newline + $managedBlock + $newline
    }

    if ($updated -ceq $existing) {
        Write-Host "shell integration already current: $ProfilePath"
        return
    }

    $profileDirectory = Split-Path -Parent $ProfilePath
    if (-not (Test-Path -LiteralPath $profileDirectory -PathType Container)) {
        New-Item -ItemType Directory -Path $profileDirectory -Force | Out-Null
    }
    if (Test-Path -LiteralPath $ProfilePath -PathType Leaf) {
        Copy-Item -LiteralPath $ProfilePath -Destination "$ProfilePath.dirp-backup" -Force
    }
    [System.IO.File]::WriteAllText(
        $ProfilePath,
        $updated,
        [System.Text.UTF8Encoding]::new($false)
    )
    Write-Host "shell integration: $ProfilePath" -ForegroundColor Green
}

if (-not (Test-Path -LiteralPath $manifestPath -PathType Leaf)) {
    throw "Cargo.toml was not found next to install.ps1: $manifestPath"
}

if ($SkipWindows -and $SkipWsl) {
    throw 'Both -SkipWindows and -SkipWsl were specified; there is nothing to install.'
}

Write-Host 'dirp installer' -ForegroundColor Green
Write-Host "source: $projectRoot"

if (-not $SkipWindows) {
    Write-Step 'Installing the Windows binary'

    $cargo = Get-Command -Name 'cargo' -CommandType Application -ErrorAction SilentlyContinue |
        Select-Object -First 1
    if (-not $cargo) {
        throw 'cargo was not found on Windows. Install Rust with rustup, then run this script again.'
    }

    Invoke-CheckedCommand `
        -Command $cargo.Source `
        -ArgumentList @(
            'install',
            '--path', $projectRoot,
            '--locked',
            '--force'
        ) `
        -FailureMessage 'Windows cargo install failed'

    $windowsCargoRoot = Get-WindowsCargoRoot
    $windowsBinDirectory = Join-Path -Path $windowsCargoRoot -ChildPath 'bin'
    $windowsBinary = Join-Path -Path $windowsBinDirectory -ChildPath 'dirp.exe'

    if (-not (Test-Path -LiteralPath $windowsBinary -PathType Leaf)) {
        throw "cargo completed, but the Windows binary was not found: $windowsBinary"
    }

    Invoke-CheckedCommand `
        -Command $windowsBinary `
        -ArgumentList @('--version') `
        -FailureMessage 'The installed Windows binary could not be started'

    Write-Host "installed: $windowsBinary" -ForegroundColor Green
    if (-not (Test-DirectoryInPath -Directory $windowsBinDirectory)) {
        Write-Warning "$windowsBinDirectory is not in PATH for this process."
    }

    if ($ShellIntegration) {
        $integrationOutput = & $windowsBinary shell-init powershell
        $integrationExitCode = $LASTEXITCODE
        if ($integrationExitCode -ne 0) {
            throw "Could not generate PowerShell integration (exit code: $integrationExitCode)"
        }
        Set-DirpPowerShellIntegration `
            -ProfilePath $PROFILE.CurrentUserAllHosts `
            -IntegrationSource ($integrationOutput -join [Environment]::NewLine)
    }
}

if (-not $SkipWsl) {
    Write-Step 'Installing the Linux binary in the default WSL distribution'

    $wsl = Get-Command -Name 'wsl.exe' -CommandType Application -ErrorAction SilentlyContinue |
        Select-Object -First 1
    if (-not $wsl) {
        throw 'wsl.exe was not found. Use -SkipWsl or enable WSL, then run this script again.'
    }

    $wslPathOutput = & $wsl.Source -e wslpath -a -u $projectRoot
    $wslPathExitCode = $LASTEXITCODE
    if ($wslPathExitCode -ne 0) {
        throw "Could not translate the project path for WSL (exit code: $wslPathExitCode)"
    }
    $wslProjectRoot = ($wslPathOutput -join "`n").Trim()
    if ([string]::IsNullOrWhiteSpace($wslProjectRoot)) {
        throw 'wslpath returned an empty project path.'
    }

    $wslInstallScript = @'
set -euo pipefail

project_root="$1"
install_shell_integration="${2:-0}"

if [[ -f "$HOME/.cargo/env" ]]; then
    # rustup normally loads this from the interactive shell profile. The
    # installer runs a non-interactive shell, so load it explicitly.
    source "$HOME/.cargo/env"
fi

if ! command -v cargo >/dev/null 2>&1; then
    printf '%s\n' \
        'dirp installer: cargo was not found in the default WSL distribution.' \
        'Install Rust with rustup inside WSL, then run install.ps1 again.' >&2
    exit 127
fi

target_dir="${DIRP_WSL_TARGET_DIR:-$HOME/.cache/dirp/target}"
mkdir -p "$target_dir"

CARGO_TARGET_DIR="$target_dir" \
    cargo install --path "$project_root" --locked --force

install_root="${CARGO_INSTALL_ROOT:-${CARGO_HOME:-$HOME/.cargo}}"
installed_binary="$install_root/bin/dirp"

if [[ ! -x "$installed_binary" ]]; then
    printf 'dirp installer: cargo completed, but %s was not found.\n' \
        "$installed_binary" >&2
    exit 1
fi

"$installed_binary" --version
printf 'installed: %s\n' "$installed_binary"

if ! command -v dirp >/dev/null 2>&1; then
    printf 'warning: %s/bin is not currently in PATH inside WSL.\n' \
        "$install_root" >&2
fi

if [[ "$install_shell_integration" == "1" ]]; then
    profile="$HOME/.bashrc"
    start_marker='# >>> dirp shell integration >>>'
    end_marker='# <<< dirp shell integration <<<'
    temporary_profile="$(mktemp "${TMPDIR:-/tmp}/dirp-bashrc.XXXXXX")"

    if [[ -f "$profile" ]]; then
        cp "$profile" "$profile.dirp-backup"
        awk -v start="$start_marker" -v end="$end_marker" '
            $0 == start { skipping = 1; next }
            $0 == end { skipping = 0; next }
            !skipping && $0 ~ /^[[:space:]]*$/ {
                pending_blank_lines = pending_blank_lines $0 ORS
                next
            }
            !skipping {
                printf "%s", pending_blank_lines
                pending_blank_lines = ""
                print
            }
        ' "$profile" > "$temporary_profile"
    else
        : > "$temporary_profile"
    fi

    if [[ -s "$temporary_profile" ]]; then
        printf '\n\n' >> "$temporary_profile"
    fi
    {
        printf '%s\n' "$start_marker"
        "$installed_binary" shell-init bash
        printf '%s\n' "$end_marker"
    } >> "$temporary_profile"
    mv "$temporary_profile" "$profile"
    printf 'shell integration: %s\n' "$profile"
fi
# Keep a comment as the final line. Windows PowerShell may append CRLF to the
# last pipeline item; a trailing comment keeps that CR away from Bash syntax.
'@

    $shellIntegrationArgument = if ($ShellIntegration) { '1' } else { '0' }
    $wslInstallScript | & $wsl.Source -e bash -s -- $wslProjectRoot $shellIntegrationArgument
    $wslInstallExitCode = $LASTEXITCODE
    if ($wslInstallExitCode -ne 0) {
        throw "WSL cargo install failed (exit code: $wslInstallExitCode)"
    }
}

Write-Step 'Installation complete'
if (-not $SkipWindows) {
    Write-Host 'Windows: dirp help'
}
if (-not $SkipWsl) {
    Write-Host 'WSL:     dirp help'
}
if ($ShellIntegration) {
    Write-Host 'Restart PowerShell/WSL, then use: dirp mark' -ForegroundColor Yellow
}

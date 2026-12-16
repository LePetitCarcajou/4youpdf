# Smoke test of a release build of the window: its title and the version in
# the properties of its executable, the two things a development build cannot
# show (palier v0.5.1, closing session).
#
#     powershell -NoProfile -File tools/release_smoke.ps1 [-Build] [-Exe <path>]
#
# -Build builds the interface (tools/build_ui.py) and the release executable
# (cargo build --release -p fyp-app) first; without it, the executable of
# target/release is checked as it is. Checked:
#   - the window is titled "4YouPDF", without the " — DEV" of a debug build;
#   - the file version and the product version of the executable are the
#     version of the workspace (tools/check_version.py), which tauri-build
#     writes there.
# No other 4YouPDF may run. Windows only. Exit status 1 when a check fails.

param(
    [switch]$Build,
    [string]$Exe = ""
)

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
if ($Exe -eq "") {
    $Exe = Join-Path $root "target\release\fyp-app.exe"
}

if ($Build) {
    Push-Location $root
    try {
        python tools/build_ui.py
        if ($LASTEXITCODE -ne 0) { throw "tools/build_ui.py failed" }
        cargo build --release -p fyp-app
        if ($LASTEXITCODE -ne 0) { throw "cargo build --release -p fyp-app failed" }
    } finally {
        Pop-Location
    }
}

if (-not (Test-Path $Exe)) {
    Write-Output "no executable at $Exe (run with -Build)"
    exit 1
}

$results = @()
function Check([string]$name, [bool]$ok, [string]$detail = "") {
    $mark = if ($ok) { "ok  " } else { "FAIL" }
    $line = "$mark $name"
    if ($detail -ne "") { $line += "  ($detail)" }
    Write-Output $line
    $script:results += $ok
}

Push-Location $root
try {
    $workspace = (python tools/check_version.py).Trim()
} finally {
    Pop-Location
}
if ($LASTEXITCODE -ne 0) {
    Write-Output "tools/check_version.py failed: $workspace"
    exit 1
}

$info = (Get-Item $Exe).VersionInfo
# The four-part form Windows gives (0.5.1.0) is accepted for the three
# parts of the workspace.
function SameVersion([string]$shown) {
    return $shown -eq $workspace -or $shown -eq "$workspace.0"
}
Check "file version is the workspace's $workspace" (SameVersion $info.FileVersion) $info.FileVersion
Check "product version is the workspace's $workspace" (SameVersion $info.ProductVersion) $info.ProductVersion

$process = Start-Process -FilePath $Exe -PassThru
try {
    $title = ""
    $deadline = (Get-Date).AddSeconds(30)
    while ((Get-Date) -lt $deadline) {
        $process.Refresh()
        if ($process.HasExited) { break }
        if ($process.MainWindowHandle -ne [IntPtr]::Zero -and $process.MainWindowTitle -ne "") {
            $title = $process.MainWindowTitle
            break
        }
        Start-Sleep -Milliseconds 200
    }
    Check "the window opens" ($title -ne "") $title
    Check "it is titled 4YouPDF, without DEV" ($title -ceq "4YouPDF") $title
} finally {
    if (-not $process.HasExited) {
        Stop-Process -Id $process.Id -Force
    }
}

$passed = @($results | Where-Object { $_ }).Count
Write-Output ""
Write-Output "$passed/$($results.Count) checks passed"
if ($passed -ne $results.Count) { exit 1 }
exit 0

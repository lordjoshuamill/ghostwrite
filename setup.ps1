# Ghostwrite setup (placeholder name).
# 1. Installs Ollama if it is missing (through winget, which shows its own terms).
# 2. Downloads the AI model.
# 3. Copies ghostwrite.exe to your user folder, optionally starts it with Windows, and runs it.
# Run with -Uninstall to remove Ghostwrite (Ollama and the model are left alone).

param(
    [switch]$Uninstall,
    [string]$Model = "qwen2.5:1.5b"
)

$ErrorActionPreference = "Stop"
$InstallDir = Join-Path $env:LOCALAPPDATA "Ghostwrite"
$ExePath = Join-Path $InstallDir "ghostwrite.exe"
$StartupLink = Join-Path ([Environment]::GetFolderPath("Startup")) "Ghostwrite.lnk"

function Say($msg) { Write-Host "  $msg" }
function Step($msg) { Write-Host ""; Write-Host "== $msg" -ForegroundColor Cyan }

if ($Uninstall) {
    Step "Removing Ghostwrite"
    Get-Process ghostwrite -ErrorAction SilentlyContinue | Stop-Process -Force
    if (Test-Path $StartupLink) { Remove-Item $StartupLink -Force }
    Remove-ItemProperty -Path "HKCU:\Software\Microsoft\Windows\CurrentVersion\Run" -Name "Ghostwrite" -ErrorAction SilentlyContinue
    Say "Removed from startup."
    if (Test-Path $InstallDir) { Remove-Item $InstallDir -Recurse -Force; Say "Removed $InstallDir" }
    Say "Settings in $env:APPDATA\Ghostwrite were kept. Delete that folder too if you want."
    Say "Done."
    exit 0
}

# --- Find the exe that came with this script --------------------------------
$here = Split-Path -Parent $MyInvocation.MyCommand.Path
$source = @(
    (Join-Path $here "ghostwrite.exe"),
    (Join-Path $here "bin\ghostwrite.exe")
) | Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $source) {
    Write-Host "ghostwrite.exe was not found next to this script (or in a bin folder)." -ForegroundColor Red
    exit 1
}

# --- Ollama --------------------------------------------------------------------
Step "Checking Ollama"
function Find-Ollama {
    $cmd = Get-Command ollama -ErrorAction SilentlyContinue
    if ($cmd) { return $cmd.Source }
    $guess = Join-Path $env:LOCALAPPDATA "Programs\Ollama\ollama.exe"
    if (Test-Path $guess) { return $guess }
    return $null
}
$ollama = Find-Ollama
if (-not $ollama) {
    if (Get-Command winget -ErrorAction SilentlyContinue) {
        Say "Ollama is not installed. Installing it with winget..."
        Say "winget may ask you to accept its source and package terms."
        winget install --id Ollama.Ollama -e
        $ollama = Find-Ollama
    }
    if (-not $ollama) {
        Say "Please install Ollama from https://ollama.com/download, then run this setup again."
        Start-Process "https://ollama.com/download"
        exit 1
    }
}
Say "Found Ollama at $ollama"

function Test-Ollama {
    try {
        Invoke-RestMethod -Uri "http://127.0.0.1:11434/api/version" -TimeoutSec 2 | Out-Null
        return $true
    } catch { return $false }
}
if (-not (Test-Ollama)) {
    Say "Starting the Ollama server..."
    $app = Join-Path (Split-Path $ollama) "ollama app.exe"
    if (Test-Path $app) { Start-Process $app } else { Start-Process $ollama -ArgumentList "serve" -WindowStyle Hidden }
    for ($i = 0; $i -lt 30 -and -not (Test-Ollama); $i++) { Start-Sleep -Seconds 1 }
}
if (-not (Test-Ollama)) {
    Write-Host "Ollama did not start. Open the Ollama app from the Start menu and run this setup again." -ForegroundColor Red
    exit 1
}

# --- Model ---------------------------------------------------------------------
Step "Downloading the model $Model (about 1 GB the first time)"
& $ollama pull $Model
if ($LASTEXITCODE -ne 0) {
    Write-Host "The model download failed. Check your internet connection and run setup again." -ForegroundColor Red
    exit 1
}

# --- Ghostwrite ----------------------------------------------------------------
Step "Installing Ghostwrite"
# Close the old copy and wait for Windows to let go of its file before replacing it.
Get-Process ghostwrite -ErrorAction SilentlyContinue | Stop-Process -Force
Get-Process ghostwrite -ErrorAction SilentlyContinue | Wait-Process -Timeout 10 -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force -Path $InstallDir | Out-Null
$copied = $false
for ($i = 0; $i -lt 10 -and -not $copied; $i++) {
    try {
        Copy-Item $source $ExePath -Force -ErrorAction Stop
        $copied = $true
    } catch {
        Start-Sleep -Seconds 1
        Get-Process ghostwrite -ErrorAction SilentlyContinue | Stop-Process -Force
    }
}
if (-not $copied) {
    Write-Host "Ghostwrite is still running, so it can't be replaced." -ForegroundColor Red
    Write-Host "Right-click its tray icon and choose Quit (or end ghostwrite.exe in Task Manager), then run setup again." -ForegroundColor Red
    exit 1
}
Say "Copied to $ExePath"

# Point the settings at the chosen model (keeps any other settings you changed).
$cfgDir = Join-Path $env:APPDATA "Ghostwrite"
$cfgPath = Join-Path $cfgDir "config.json"
New-Item -ItemType Directory -Force -Path $cfgDir | Out-Null
if (Test-Path $cfgPath) {
    $cfg = Get-Content $cfgPath -Raw | ConvertFrom-Json
    $cfg.model = $Model
} else {
    $cfg = [pscustomobject]@{ model = $Model }
}
$cfg | ConvertTo-Json -Depth 5 | Set-Content -Path $cfgPath -Encoding UTF8

$answer = Read-Host "  Start Ghostwrite automatically when you sign in to Windows? (Y/n)"
$runKey = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Run"
# Older versions of this setup used a Startup-folder shortcut; the app now uses the Run key.
if (Test-Path $StartupLink) { Remove-Item $StartupLink -Force }
if ($answer -eq "" -or $answer -match "^[Yy]") {
    Set-ItemProperty -Path $runKey -Name "Ghostwrite" -Value "`"$ExePath`""
    Say "Added to startup. You can change this later in Ghostwrite > General."
}

Step "Starting Ghostwrite"
Start-Process $ExePath
Say "The Ghostwrite window opens the first time. Later, click its tray icon (^ near the clock) to open it."
Say "Try it: open Notepad, type a sentence and pause. Tab takes the next word,"
Say "the key above Tab takes the whole suggestion, Esc hides it."
Say "To remove it later, run: setup.cmd uninstall"

<#
  Installs Kabegami, checks that it runs and changes the wallpaper, then uninstalls it and checks
  that nothing is left behind.

  For the CI only: it changes the wallpaper and the settings of the computer it runs on.
#>
param([Parameter(Mandatory)] [string] $Installer)

$ErrorActionPreference = "Stop"
if (-not $env:CI) { throw "Only for the CI: this would replace the Kabegami of this computer." }

$app = Join-Path $env:LOCALAPPDATA "Kabegami\kabegami.exe"
$data = Join-Path $env:APPDATA "Kabegami"
$photos = Join-Path $env:RUNNER_TEMP "Photos"
$run = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Run"

function Assert($ok, $what) {
  if (-not $ok) {
    Get-ChildItem "$data\logs" -ErrorAction SilentlyContinue | ForEach-Object { Write-Host "--- $($_.Name)"; Get-Content $_.FullName }
    throw "FAILED: $what"
  }
  Write-Host "ok: $what"
}

function Wait-For($seconds, [scriptblock] $test) {
  for ($i = 0; $i -lt $seconds; $i++) {
    if (& $test) { return $true }
    Start-Sleep 1
  }
  return $false
}

function Read-Log {
  Get-ChildItem "$data\logs\kabegami.*.log" -ErrorAction SilentlyContinue | ForEach-Object {
    # Kabegami is writing to it.
    $stream = [IO.File]::Open($_.FullName, "Open", "Read", "ReadWrite")
    $reader = [IO.StreamReader]::new($stream)
    try { $reader.ReadToEnd() } finally { $reader.Dispose() }
  }
}

Write-Host "Windows $([Environment]::OSVersion.Version)"

# A collection of the user's own pictures, and no download.
Add-Type -AssemblyName System.Drawing
New-Item -ItemType Directory -Force $photos, $data | Out-Null
foreach ($colour in "SteelBlue", "Coral", "SeaGreen") {
  $bitmap = [Drawing.Bitmap]::new(1920, 1080)
  $graphics = [Drawing.Graphics]::FromImage($bitmap)
  $graphics.Clear([Drawing.Color]::FromName($colour))
  $bitmap.Save("$photos\$colour.png")
  $graphics.Dispose(); $bitmap.Dispose()
}
@{ local_folders = @($photos); downloads = @{ mode = "manual" }; check_updates = $false } |
  ConvertTo-Json | Set-Content "$data\settings.json" -Encoding utf8NoBOM

$setup = Start-Process $Installer -ArgumentList "/S" -Wait -PassThru
Assert ($setup.ExitCode -eq 0) "the installer ends well"
Assert (Test-Path $app) "the app is installed"

$process = Start-Process $app -ArgumentList "--hidden" -PassThru
Assert (Wait-For 60 { (Read-Log) -match "Wallpaper: local" }) "the wallpaper changes"
Start-Sleep 5
Assert (-not $process.HasExited) "the app keeps running"
Assert ((Get-ItemProperty $run).Kabegami -like "*Local\Kabegami\kabegami.exe*--hidden*") "it starts with Windows"
$log = Read-Log
Assert ($log -notmatch " ERROR ") "no error in the log"
Write-Host ($log -join "`n")

Stop-Process $process -Force
$process.WaitForExit()
$uninstaller = Join-Path (Split-Path $app) "uninstall.exe"
Start-Process $uninstaller -ArgumentList "/S" -Wait
# The uninstaller copies itself elsewhere and goes on from there.
Assert (Wait-For 30 { -not (Test-Path $app) }) "the app is uninstalled"
Assert (Wait-For 10 { -not (Get-ItemProperty $run).PSObject.Properties["Kabegami"] }) "it does not start with Windows any more"
Assert (Test-Path "$data\settings.json") "the settings stay, unless asked otherwise"
Assert ((Get-ChildItem $photos).Count -eq 3) "the user's own pictures stay"

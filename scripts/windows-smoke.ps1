# Checks a Windows release the way a user meets it: install, start with a part,
# look at the window, uninstall. CI runs this on every build, because nobody on
# the project uses Shim on Windows day to day.
#
#   scripts/windows-smoke.ps1 -Out out -Demo demo.3mf -Screenshot shim.png
param([string]$Out = "out", [string]$Demo = "demo.3mf", [string]$Screenshot = "shim-windows.png")
$ErrorActionPreference = "Stop"

function Check($ok, $what) {
  if (-not $ok) { throw "FAILED: $what" }
  Write-Host "ok: $what"
}

# Imports only DLLs that every Windows has (no Visual C++ Redistributable).
function CheckImports($exe) {
  $vs = & "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe" -latest -products * -property installationPath
  $dumpbin = Get-ChildItem "$vs\VC\Tools\MSVC\*\bin\Hostx64\x64\dumpbin.exe" | Select-Object -Last 1
  $deps = & $dumpbin.FullName /nologo /dependents $exe | Select-String '^\s+(\S+\.dll)\s*$' | ForEach-Object { $_.Matches[0].Groups[1].Value }
  Write-Host "imports: $($deps -join ', ')"
  Check ($deps.Count -gt 0) "read the program's imports"
  Check (-not ($deps -match '^(msvcp|vcruntime|concrt)')) "needs no Visual C++ Redistributable"
}

# Starts Shim with a part and waits for the title the interface sets once it has
# loaded the document: webview, IPC and file reading all have to work for that.
function CheckStarts($exe, $shot) {
  $p = Start-Process $exe -ArgumentList "`"$Demo`"" -PassThru
  $title = ""
  foreach ($i in 1..60) {
    Start-Sleep 1
    $p.Refresh()
    if ($p.HasExited) { throw "FAILED: Shim quit on start with code $($p.ExitCode)" }
    $title = $p.MainWindowTitle
    if ($title -like "demo*Shim") { break }
  }
  Check ($title -like "demo*Shim") "opens a part (window title '$title')"
  Start-Sleep 6
  if ($shot) {
    Add-Type -AssemblyName System.Windows.Forms, System.Drawing
    $b = [System.Windows.Forms.SystemInformation]::VirtualScreen
    $bmp = New-Object System.Drawing.Bitmap $b.Width, $b.Height
    [System.Drawing.Graphics]::FromImage($bmp).CopyFromScreen($b.Location, [System.Drawing.Point]::Empty, $b.Size)
    $bmp.Save($shot)
  }
  $p.Refresh()
  Check (-not $p.HasExited) "still running"
  Stop-Process -Id $p.Id -Force
  $p.WaitForExit()
}

$Demo = (Resolve-Path $Demo).Path
$Screenshot = Join-Path (Get-Location) $Screenshot

$portable = Join-Path $env:RUNNER_TEMP "shim portable"
Expand-Archive (Get-Item "$Out\shim-*-windows-x86_64.zip").FullName $portable
$exe = (Get-ChildItem $portable -Recurse -Filter shim.exe).FullName
CheckImports $exe
$help = & $exe --help | Out-String
Check ($help -match "Usage: shim") "--help prints"
CheckStarts $exe $null

$setup = Get-Item "$Out\*-setup.exe"
Start-Process $setup.FullName -ArgumentList "/S" -Wait
$dir = "$env:LOCALAPPDATA\Shim"
$key = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Shim"
Check (Test-Path "$dir\shim.exe") "installs without admin into $dir"
$entry = Get-ItemProperty $key
Write-Host "installed apps entry: $($entry.DisplayName) $($entry.DisplayVersion), $($entry.InstallLocation)"
Check ($entry.InstallLocation.Trim('"') -eq $dir) "is in the installed apps list"
CheckStarts "$dir\shim.exe" $Screenshot

# As if a self-update had moved an old copy aside.
Set-Content "$dir\shim.exe.old-1" "old"
Start-Process "$dir\uninstall.exe" -ArgumentList "/S" -Wait
foreach ($i in 1..30) { if (-not (Test-Path $dir)) { break }; Start-Sleep 1 }
Check (-not (Test-Path $dir)) "uninstalls cleanly"

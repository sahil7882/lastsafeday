# Installs the desktop app, starts it, removes it, and checks what is left.
# On a computer that you use, add -Folder with an empty folder. Your own data then stays out of it.
param([Parameter(Mandatory)][string]$Setup, [string]$Folder)
$ErrorActionPreference = 'Stop'

$data = "$env:LOCALAPPDATA\lastsafeday"
$chosen = "$data\folders.json"
$usual = -not $Folder
if ($usual) {
    if (Test-Path $data) { throw "$data exists already. Use -Folder" }
    $Folder = $data
}
$program = "$Folder\lastsafeday-desktop.exe"
$link = "$([Environment]::GetFolderPath('Programs'))\lastsafeday.lnk"
$entry = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\lastsafeday'
if ((Test-Path $link) -or (Test-Path $entry)) { throw 'lastsafeday is installed already' }

function Confirm-That([bool]$fact, [string]$text) {
    if (-not $fact) { throw "Not true: $text" }
    "ok: $text"
}
function Wait-For([scriptblock]$fact) {
    for ($i = 0; $i -lt 150; $i++) { if (& $fact) { return $true }; Start-Sleep -Milliseconds 200 }
    $false
}
function Install-App {
    # Only the last argument may be /D, and it has no quotes, even with spaces.
    $options = if ($usual) { '/S' } else { "/S /D=$Folder" }
    $p = Start-Process $Setup -ArgumentList $options -Wait -PassThru
    Confirm-That ($p.ExitCode -eq 0) 'the installer ended well, without administrator rights'
}
function Uninstall-App([string]$options) {
    Start-Process "$Folder\uninstall.exe" -ArgumentList $options -Wait
    # It goes on as a copy of itself, because it can't delete itself.
    Confirm-That (Wait-For { -not ((Test-Path "$Folder\uninstall.exe") -or (Test-Path $entry) -or (Test-Path $link)) }) 'it is removed'
    Confirm-That (-not (Test-Path $program)) 'the program is gone'
}

$documents = Join-Path ([IO.Path]::GetTempPath()) "lastsafeday-installer-$PID"
$null = New-Item -ItemType Directory "$documents\lastsafeday"
Set-Content "$documents\contract.txt" 'Made up.'
Set-Content "$documents\lastsafeday\answers.json" '[]'

Install-App
Confirm-That (Test-Path $program) 'the program is there'
Confirm-That ((Get-Item "$Folder\THIRD-PARTY-LICENSES.txt").Length -gt 10000) 'the licences are there'
Confirm-That (Test-Path $link) 'it is in the Start menu'
if ($usual) { ConvertTo-Json @($documents) | Set-Content $chosen }

$app = Start-Process $program -PassThru
$shown = Wait-For { $app.Refresh(); $app.HasExited -or $app.MainWindowTitle }
Confirm-That ($shown -and $app.MainWindowTitle -eq 'lastsafeday') 'the window opens'
Start-Sleep 2
$null = $app.CloseMainWindow()
Confirm-That ($app.WaitForExit(15000)) 'the window closes'

Uninstall-App '/S'
if ($usual) {
    Confirm-That (Test-Path $chosen) 'the chosen folders are remembered'
    Install-App
    Uninstall-App '/S /DELETEAPPDATA'
    Confirm-That (Wait-For { -not (Test-Path $data) }) 'the chosen folders are forgotten, if the user wants that'
} else {
    # A later installation would use the folder of this test again.
    $memory = 'HKCU:\Software\Sahil\lastsafeday'
    Confirm-That ((Get-Item $memory).GetValue('') -eq $Folder) 'only the folder of this test is remembered'
    Remove-Item $memory
}
Confirm-That ((Test-Path "$documents\contract.txt") -and (Test-Path "$documents\lastsafeday\answers.json")) 'documents and answers are still there'
Remove-Item -Recurse $documents

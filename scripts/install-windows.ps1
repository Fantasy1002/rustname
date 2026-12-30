param(
    [switch]$EnableAutostart,
    [switch]$EnableExplorer
)

$exe = (Resolve-Path "$PSScriptRoot\..\target\release\rustname.exe").Path
if (-not (Test-Path $exe)) {
    throw "Build rustname first with 'cargo build --release -p rustname-app'"
}

if ($EnableAutostart) {
    $runKey = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Run"
    New-Item -Path $runKey -Force | Out-Null
    Set-ItemProperty -Path $runKey -Name "rustname" -Value "`"$exe`""
}

if ($EnableExplorer) {
    $command = "`"$exe`" --rename `"%1`""
    $base = "HKCU:\Software\Classes\*\shell\rustname"
    New-Item -Path $base -Force | Out-Null
    Set-ItemProperty -Path $base -Name "(Default)" -Value "Mit rustname umbenennen"
    New-Item -Path "$base\command" -Force | Out-Null
    Set-ItemProperty -Path "$base\command" -Name "(Default)" -Value $command
}

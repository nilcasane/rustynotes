# Requires an interactive Windows desktop. This briefly shows a test window.
param([string]$Executable = 'target\release\rustynotes.exe')
$ErrorActionPreference = 'Stop'
$exe = (Resolve-Path -LiteralPath $Executable).Path
$oldHome = $env:RUSTYNOTES_HOME
$profilePath = Join-Path $env:TEMP ("rustynotes-smoke-" + [guid]::NewGuid().ToString('N'))
$env:RUSTYNOTES_HOME = $profilePath
function Invoke-NotesCli([string]$Command) {
    $child = Start-Process -FilePath $exe -ArgumentList $Command -WindowStyle Hidden -PassThru
    if (!$child.WaitForExit(5000) -or $child.ExitCode -ne 0) { throw "Failed to forward $Command" }
}
function Wait-NotesState([scriptblock]$Test) {
    $clock = [Diagnostics.Stopwatch]::StartNew()
    while (!( & $Test )) {
        if ($app.HasExited -or $clock.ElapsedMilliseconds -gt 10000) { throw "Timed out waiting for $Test" }
        Start-Sleep -Milliseconds 10
    }
}
$app = $null
try {
    New-Item -ItemType Directory -Path $profilePath | Out-Null
    Set-Content -LiteralPath (Join-Path $profilePath 'settings.toml') -Value 'hotkey = ""' -Encoding ascii
    $first = Join-Path $profilePath 'Notes\Capture.txt'
    $second = Join-Path $profilePath 'Notes\Capture 2.txt'
    $external = Join-Path $profilePath 'External sample.custom'
    [IO.File]::WriteAllText($external, "**plain text**`r`n", [Text.Encoding]::Unicode)
    $original = (Get-FileHash -LiteralPath $external).Hash
    $session = Join-Path $profilePath 'session.toml'
    $clock = [Diagnostics.Stopwatch]::StartNew()
    $app = Start-Process -FilePath $exe -ArgumentList '--create Capture' -PassThru -WindowStyle Hidden
    Wait-NotesState { Test-Path -LiteralPath $first }
    Write-Output "Process launch to first TXT file, including PowerShell and file detection, took $($clock.ElapsedMilliseconds) ms"
    Invoke-NotesCli '--create Capture'
    Wait-NotesState { Test-Path -LiteralPath $second }
    Invoke-NotesCli '--open Capture'
    Wait-NotesState { (Get-Content -LiteralPath $session -Raw) -match 'last_note = "Capture\.txt"' }
    Invoke-NotesCli '--search Capt'
    Wait-NotesState { $app.Refresh(); $app.MainWindowHandle -ne 0 }
    Invoke-NotesCli '--toggle'
    Wait-NotesState { $app.Refresh(); $app.MainWindowHandle -eq 0 }
    Invoke-NotesCli '--toggle'
    Wait-NotesState { $app.Refresh(); $app.MainWindowHandle -ne 0 }
    Invoke-NotesCli ('"' + $external + '"')
    Wait-NotesState { $app.Refresh(); $app.MainWindowTitle.Contains('External sample.custom') }
    if ((Get-FileHash -LiteralPath $external).Hash -ne $original) { throw 'Opening changed external data' }
    if ([IO.Directory]::GetFiles((Join-Path $profilePath 'Notes')).Length -ne 2) { throw 'Unexpected note created' }
    $start = $app.TotalProcessorTime
    Start-Sleep -Seconds 3
    $app.Refresh()
    Write-Output "Working set $($app.WorkingSet64) bytes, CPU over 3 s $(($app.TotalProcessorTime - $start).TotalMilliseconds) ms"
    Invoke-NotesCli "--prepare-restart $($app.Id)"
    if (!$app.WaitForExit(5000) -or $app.ExitCode -ne 0) { throw 'Restart did not close the old process' }
    $checkpoint = Join-Path $profilePath 'restart.toml'
    if (!(Test-Path -LiteralPath $checkpoint)) { throw 'Missing restart checkpoint' }
    $app = Start-Process -FilePath $exe -PassThru -WindowStyle Hidden
    Wait-NotesState { !(Test-Path -LiteralPath $checkpoint) }
    Invoke-NotesCli '--toggle'
    $app.Refresh()
    if ($app.MainWindowHandle -eq 0) { Invoke-NotesCli '--toggle' }
    Wait-NotesState { $app.Refresh(); $app.MainWindowTitle.Contains('External sample.custom') }
    if ((Get-FileHash -LiteralPath $external).Hash -ne $original) { throw 'Restart modified the external file' }
    Invoke-NotesCli '--quit'
    if (!$app.WaitForExit(5000) -or $app.ExitCode -ne 0) { throw 'Application did not close cleanly' }
    Write-Output 'Smoke test passed'
} finally {
    if ($app -and !$app.HasExited) { Invoke-NotesCli '--quit'; [void]$app.WaitForExit(5000) }
    $env:RUSTYNOTES_HOME = $oldHome
    # Leave only unexpected files for diagnosis if the application produced any.
    foreach ($name in 'Notes\Capture.txt','Notes\Capture 2.txt','External sample.custom','session.toml','settings.toml','Notes','') {
        $path = Join-Path $profilePath $name
        if (Test-Path -LiteralPath $path) {
            if (Test-Path -LiteralPath $path -PathType Leaf) { [IO.File]::Delete($path) }
            elseif (![IO.Directory]::GetFileSystemEntries($path).Length) { [IO.Directory]::Delete($path) }
        }
    }
}

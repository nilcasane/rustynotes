# Requires an interactive Windows desktop. This briefly shows a test window.
param([string]$Executable = 'target\release\rustynotes.exe')
$ErrorActionPreference = 'Stop'
$exe = (Resolve-Path -LiteralPath $Executable).Path
$oldHome = $env:RUSTYNOTES_HOME
$oldHost = $env:RUSTYFILES_CONFIG_DIR
$profilePath = Join-Path $env:TEMP ("rustynotes-smoke-" + [guid]::NewGuid().ToString('N'))
$env:RUSTYNOTES_HOME = $profilePath
$env:RUSTYFILES_CONFIG_DIR = Join-Path $profilePath 'test-host'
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
    $first = Join-Path $profilePath 'Notes\Capture.md'
    $second = Join-Path $profilePath 'Notes\Capture 2.md'
    $session = Join-Path $profilePath 'session.toml'
    $clock = [Diagnostics.Stopwatch]::StartNew()
    $app = Start-Process -FilePath $exe -ArgumentList '--create Capture' -PassThru -WindowStyle Hidden
    Wait-NotesState { Test-Path -LiteralPath $first }
    Write-Output "Process launch to first Markdown file, including PowerShell and file detection, took $($clock.ElapsedMilliseconds) ms"
    Invoke-NotesCli '--create Capture'
    Wait-NotesState { Test-Path -LiteralPath $second }
    Invoke-NotesCli '--open Capture'
    Wait-NotesState { (Get-Content -LiteralPath $session -Raw) -match 'last_note = "Capture"' }
    Invoke-NotesCli '--search Capt'
    Wait-NotesState { $app.Refresh(); $app.MainWindowHandle -ne 0 }
    Invoke-NotesCli '--toggle'
    Wait-NotesState { $app.Refresh(); $app.MainWindowHandle -eq 0 }
    Invoke-NotesCli '--toggle'
    Wait-NotesState { $app.Refresh(); $app.MainWindowHandle -ne 0 }
    $start = $app.TotalProcessorTime
    Start-Sleep -Seconds 3
    $app.Refresh()
    Write-Output "Working set $($app.WorkingSet64) bytes, CPU over 3 s $(($app.TotalProcessorTime - $start).TotalMilliseconds) ms"
    Invoke-NotesCli '--quit'
    if (!$app.WaitForExit(5000) -or $app.ExitCode -ne 0) { throw 'Application did not close cleanly' }
    Write-Output 'Smoke test passed'
} finally {
    if ($app -and !$app.HasExited) { Invoke-NotesCli '--quit'; [void]$app.WaitForExit(5000) }
    $env:RUSTYNOTES_HOME = $oldHome
    $env:RUSTYFILES_CONFIG_DIR = $oldHost
    # Leave only unexpected files for diagnosis if the application produced any.
    foreach ($name in 'Notes\Capture.md','Notes\Capture 2.md','session.toml','settings.toml','Notes','') {
        $path = Join-Path $profilePath $name
        if (Test-Path -LiteralPath $path) {
            if (Test-Path -LiteralPath $path -PathType Leaf) { [IO.File]::Delete($path) }
            elseif (![IO.Directory]::GetFileSystemEntries($path).Length) { [IO.Directory]::Delete($path) }
        }
    }
}

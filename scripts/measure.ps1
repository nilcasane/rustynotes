#requires -Version 7.0
# Run on an interactive Windows desktop. Never use the installed profile.
param(
    [string]$Executable = 'target\release\rustynotes.exe',
    [ValidateRange(0,10000)][int]$Notes = 1000,
    [ValidateRange(1,10)][int]$Runs = 3,
    [switch]$Tray,
    [ValidateRange(1,16)][int]$Documents = 1,
    [ValidateRange(0,4096)][int]$DocumentKiB = 0,
    [switch]$DeepTray,
    [switch]$TrayOnly
)
$ErrorActionPreference = 'Stop'
if ($TrayOnly -and $DeepTray) { throw 'Choose either tray-only sampling or the editor lifecycle.' }
if ($DeepTray -or $TrayOnly) { $Tray = $true }
$file = Get-Item -LiteralPath $Executable
$previous = $env:RUSTYNOTES_HOME
$look = $env:RUSTYFILES_LOOK
$parent = [IO.Path]::GetFullPath([IO.Path]::GetTempPath())
$name = 'rustynotes-measure-' + [guid]::NewGuid().ToString('N')
$profileDir = Join-Path $parent $name
$app = $null
$cold = $null
$resume = $null
function Invoke-MeasureCommand([string]$Argument) {
    $command = Start-Process -FilePath $file.FullName -ArgumentList $Argument -PassThru -WindowStyle Hidden
    if (!$command.WaitForExit(10000) -or $command.ExitCode -ne 0) { throw "Failed to forward $Argument" }
}
function Wait-MeasureWindow([bool]$Visible) {
    $limit = [Diagnostics.Stopwatch]::StartNew()
    do {
        $window = [Diagnostics.Process]::GetProcessById($app.Id)
        try {
            if ($limit.ElapsedMilliseconds -gt 60000) { throw "Editor window timed out. Title=$($window.MainWindowTitle) HWND=$($window.MainWindowHandle)" }
            if ($Visible -and $window.MainWindowTitle.StartsWith('Benchmark')) { return }
            if (!$Visible -and $window.MainWindowHandle -eq 0) { return }
        } finally { $window.Dispose() }
        Start-Sleep -Milliseconds 10
    } while ($true)
}
function Get-TraySuccessor([Diagnostics.Process]$Previous) {
    if (!$Previous.WaitForExit(15000)) { throw 'Editor did not hibernate' }
    $next = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($Previous.Id)" |
        Where-Object { $_.ExecutablePath -eq $file.FullName -and $_.CommandLine -match '--resident' })
    if ($next.Count -ne 1) { throw 'Expected a single tray successor' }
    $process = Get-Process -Id $next[0].ProcessId
    $null = $process.Handle
    $process
}
function Measure-IdleWindow {
    # Give deferred renderer cleanup time to finish before the idle CPU sample.
    Start-Sleep -Milliseconds 1800
    $app.Refresh()
    $cpu = $app.TotalProcessorTime
    Start-Sleep -Seconds 3
    $app.Refresh()
    $result = [ordered]@{
        WorkingSetMiB = [math]::Round($app.WorkingSet64 / 1MB, 2)
        PrivateMiB = [math]::Round($app.PrivateMemorySize64 / 1MB, 2)
        CpuMsOver3s = ($app.TotalProcessorTime - $cpu).TotalMilliseconds
    }
    if ($Tray) {
        $result.Handles = $app.HandleCount
        $result.Threads = $app.Threads.Count
        $proc = Get-CimInstance -ClassName Win32_PerfFormattedData_PerfProc_Process -Filter "IDProcess=$($app.Id)" -ErrorAction Stop
        if ($proc) {
            $result.PrivateWorkingSetKiB = $proc.WorkingSetPrivate / 1KB
            $result.PrivateWorkingSetMiB = [math]::Round($proc.WorkingSetPrivate / 1MB, 2)
        }
        try {
            $memory = @(Get-CimInstance -ClassName Win32_PerfFormattedData_GPUPerformanceCounters_GPUProcessMemory -Filter "Name LIKE 'pid_$($app.Id)[_]%'" -ErrorAction Stop)
            $result.GpuAdapters = $memory.Count
            $result.DedicatedMiB = [math]::Round(($memory | Measure-Object DedicatedUsage -Sum).Sum / 1MB, 2)
            $result.SharedMiB = [math]::Round(($memory | Measure-Object SharedUsage -Sum).Sum / 1MB, 2)
        } catch { Write-Warning "GPU counters unavailable: $_" }
    }
    $result
}
try {
    $null = New-Item -ItemType Directory -Path $profileDir
    $env:RUSTYNOTES_HOME = $profileDir
    $env:RUSTYFILES_LOOK = Join-Path $profileDir 'look.json'
    Set-Content -LiteralPath $env:RUSTYFILES_LOOK -Value '{"theme":"dark","material":"solid"}'
    Set-Content -LiteralPath (Join-Path $profileDir 'settings.toml') -Value 'hotkey_enabled = false','hotkey = ""','language = "en"'
    if ($TrayOnly) {
        # Sample the same process over time, including shell activity after startup.
        $app = Start-Process -FilePath $file.FullName -ArgumentList '--resident' -PassThru -WindowStyle Hidden
        for ($i = 1; $i -le $Runs; $i++) {
            $sample = Measure-IdleWindow
            if ($app.HasExited -or $app.MainWindowHandle -ne 0) { throw 'Tray did not stay hidden' }
            if ($null -eq $sample.PrivateWorkingSetKiB) { throw 'Private working set unavailable' }
            [ordered]@{ Sample = $i; PID = $app.Id; Tray = $sample } | ConvertTo-Json -Compress
        }
        Invoke-MeasureCommand '--quit'
        if (!$app.WaitForExit(10000) -or $app.ExitCode -ne 0) { throw 'Unclean exit' }
        return
    }
    $library = New-Item -ItemType Directory -Path (Join-Path $profileDir 'Notes')
    $line = "Example project: documentation and review. " + ('x' * 84) + "`r`n"
    $sample = $line * 256
    for ($i = 0; $i -lt $Notes; $i++) {
        [IO.File]::WriteAllText((Join-Path $library.FullName "$i.txt"), $sample)
    }
    Set-Content -LiteralPath (Join-Path $library.FullName 'Benchmark.txt') -Value 'Ready'
    $open = '--open Benchmark.txt'
    if ($Documents -gt 1) {
        $paths = for ($index = 1; $index -lt $Documents; $index++) {
            $path = Join-Path $profileDir "File $index.txt"
            $content = if ($DocumentKiB) {
                ($line * [Math]::Ceiling($DocumentKiB * 1024 / $line.Length)).Substring(0, $DocumentKiB * 1024)
            } else { "Small document $index" }
            [IO.File]::WriteAllText($path, $content)
            '"{0}"' -f $path
        }
        $open = (@($paths) + ('"{0}"' -f (Join-Path $library.FullName 'Benchmark.txt'))) -join ' '
    }
    for ($i = 1; $i -le $Runs; $i++) {
        Set-Content -LiteralPath (Join-Path $profileDir 'session.toml') -Value 'last_note = "Benchmark.txt"','sidebar = true'
        $clock = [Diagnostics.Stopwatch]::StartNew()
        if ($Tray) {
            $app = Start-Process -FilePath $file.FullName -ArgumentList '--resident' -PassThru -WindowStyle Normal
            $cold = Measure-IdleWindow
            $clock.Restart()
            Invoke-MeasureCommand $open
        } else {
            $app = Start-Process -FilePath $file.FullName -ArgumentList $open -PassThru -WindowStyle Normal
        }
        Wait-MeasureWindow $true
        $elapsed = $clock.ElapsedMilliseconds
        $visible = Measure-IdleWindow
        Invoke-MeasureCommand '--toggle'
        Wait-MeasureWindow $false
        # A standby handoff can now finish during the 3 s CPU sample.
        # Resolve the successor first. Old builds keep the original process.
        if ($DeepTray -or $app.WaitForExit(4000)) { $app = Get-TraySuccessor $app }
        $hidden = Measure-IdleWindow
        if ($Tray) {
            $clock.Restart()
            Invoke-MeasureCommand '--toggle'
            Wait-MeasureWindow $true
            $resume = $clock.ElapsedMilliseconds
        }
        Invoke-MeasureCommand '--quit'
        if (!$app.WaitForExit(10000) -or $app.ExitCode -ne 0) { throw 'Unclean exit' }
        [ordered]@{
            Version = $file.VersionInfo.ProductVersion
            ExeBytes = $file.Length
            Run = $i
            BackgroundNotes = $Notes
            OpenDocuments = $Documents
            ExternalDocumentBytes = if ($Documents -gt 1) { $content.Length } else { 0 }
            DeepTray = [bool]$DeepTray
            BytesPerNote = $sample.Length
            LaunchToTitleMs = $elapsed
            ColdTray = $cold
            ResumeToTitleMs = $resume
            Visible = $visible
            Hidden = $hidden
        } | ConvertTo-Json -Compress
    }
} finally {
    if ($app -and !$app.HasExited) { Invoke-MeasureCommand '--quit'; [void]$app.WaitForExit(10000) }
    $env:RUSTYNOTES_HOME = $previous
    $env:RUSTYFILES_LOOK = $look
    $resolved = (Resolve-Path -LiteralPath $profileDir).Path
    if ($resolved -eq [IO.Path]::Combine($parent,$name) -and (!$app -or $app.HasExited)) {
        Remove-Item -LiteralPath $resolved -Recurse -Force
    }
}

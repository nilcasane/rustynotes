# Local Windows development only. Build first, then hand the running profile to the new executable.
[CmdletBinding()]
param()
$ErrorActionPreference = 'Stop'
Push-Location (Split-Path $PSScriptRoot -Parent)
try {
    $target = Join-Path $PWD 'target'
    $stage = Join-Path $target 'staged'
    $candidate = Join-Path $stage 'release\rustynotes.exe'
    $destination = Join-Path $target 'release\rustynotes.exe'
    $previous = Join-Path $stage 'previous-build.bak'
    $cache = $env:CARGO_BUILD_BUILD_DIR
    try {
        # Share compiled dependencies, but leave the live executable in place.
        $env:CARGO_BUILD_BUILD_DIR = $target
        cargo build --release --locked --bin rustynotes --target-dir $stage
        if ($LASTEXITCODE -ne 0) { throw 'Build failed. The running instance was left untouched.' }
    } finally {
        $env:CARGO_BUILD_BUILD_DIR = $cache
    }

    $hash = (Get-FileHash -LiteralPath $candidate).Hash
    $null = New-Item -ItemType Directory -Force -Path (Split-Path $destination -Parent)
    $next = Join-Path $stage 'next-build.tmp'
    Copy-Item -LiteralPath $candidate -Destination $next -Force
    if ((Get-FileHash -LiteralPath $next).Hash -ne $hash) { throw 'Staged copy failed verification.' }

    # A local build from before the rename may still own the profile.
    $legacy = Join-Path $target 'release\hypernotes.exe'
    $running = @(Get-Process -Name rustynotes,hypernotes -ErrorAction SilentlyContinue |
        Where-Object { $_.Path -in @($destination, $legacy) })
    if ($running.Count -gt 1) { throw 'Multiple profiles are using the local executable. No process was closed.' }
    if ($running.Count -eq 1) {
        $old = $running[0]
        $null = $old.Handle
        $request = Start-Process -FilePath $candidate -WindowStyle Hidden -PassThru -ArgumentList "--prepare-restart $($old.Id)"
        if (!$request.WaitForExit(8000) -or $request.ExitCode -ne 0) { throw 'Could not request a safe restart.' }
        if (!$old.WaitForExit(30000) -or $old.ExitCode -ne 0) {
            throw 'The old session did not finish saving. Check RustyNotes. No process was killed.'
        }
    }

    $hadPrevious = Test-Path -LiteralPath $destination
    $replaced = $false
    $new = $null
    try {
        if ($hadPrevious) { [IO.File]::Replace($next, $destination, $previous) }
        else { [IO.File]::Move($next, $destination) }
        $replaced = $true
        if ((Get-FileHash -LiteralPath $destination).Hash -ne $hash) { throw 'Release verification failed.' }
        $new = Start-Process -FilePath $destination -WindowStyle Normal -PassThru
        if ($new.WaitForExit(1200)) { throw "RustyNotes exited at startup ($($new.ExitCode))." }
        $new.Refresh()
        Write-Output "RustyNotes started (PID $($new.Id)): $destination"
    } catch {
        if ($hadPrevious -and (!$new -or $new.HasExited)) {
            # PowerShell can coerce a null backup path to an invalid empty string.
            if ($replaced) { [IO.File]::Replace($previous, $destination, [NullString]::Value) }
            if ($running.Count -eq 1) { Start-Process -FilePath $destination -WindowStyle Normal }
        }
        throw
    }
} finally {
    Pop-Location
}

#requires -Version 7.0
[CmdletBinding()]
param([switch]$Preview)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$version = (Select-String (Join-Path $root Cargo.toml) -Pattern '^version = "([0-9.]+)"$').Matches[0].Groups[1].Value
$tag = "v$version"
$repo = 'nilcasane/rustynotes'
$api = "https://api.github.com/repos/$repo"
$source = "https://github.com/$repo"
$base = "$source/releases/download/$tag"
$folder = if ($Preview) { 'local' } else { $tag }
$out = New-Item -ItemType Directory -Force -Path "$root/target/rustyfiles-pr/$folder"
Push-Location $out.FullName
try {
    if ($Preview) {
        $entry = Get-Content -Raw addons-entry-x64.json | ConvertFrom-Json
        $proof = 'Local x64 preview only. Public tag build and ARM64 verification pending.'
    } else {
        $release = Invoke-RestMethod "$api/releases/tags/$tag"
        if ($release.draft -or $release.prerelease -or $release.tag_name -cne $tag) { throw 'Expected a public stable release.' }
        $sha = (Invoke-RestMethod "$api/commits/$tag").sha
        $runs = Invoke-RestMethod "$api/actions/workflows/release.yml/runs?event=push&head_sha=$sha&status=success"
        $run = $runs.workflow_runs | Where-Object head_branch -CEQ $tag | Select-Object -First 1
        if (!$run) { throw "No successful release workflow for $tag at $sha." }
        $proof = "[Windows release build]($($run.html_url)) from [$tag]($source/tree/$tag). Both ZIP sizes and SHA-256 hashes were checked against the public downloads."
        foreach ($name in 'addons-entry.json','rustynotes-256.png',"rustynotes-$version-x64.zip","rustynotes-$version-arm64.zip") {
            $asset = $release.assets | Where-Object name -CEQ $name
            if ($asset.uploader.login -cne 'github-actions[bot]' -or $asset.browser_download_url -cne "$base/$name") {
                throw "Missing or unexpected release asset or uploader for $name."
            }
            Invoke-WebRequest "$base/$name" -OutFile $name
            $hash = (Get-FileHash $name -Algorithm SHA256).Hash.ToLowerInvariant()
            $size = (Get-Item $name).Length
            if ($asset.digest -cne "sha256:$hash" -or $asset.size -ne $size) { throw "Invalid download: $name" }
            if ($name -eq 'addons-entry.json') { $entry = Get-Content -Raw $name | ConvertFrom-Json }
            if ($name -match '-(x64|arm64)\.zip$') {
                $arch = $Matches[1]
                $file = $entry.files.$arch
                if ($file.url -cne "$base/$name" -or $file.sha256 -cne $hash -or $file.size -ne $size) { throw "Incorrect catalog record for $arch." }
            }
        }
    }
    if ($entry.id -cne 'rustynotes' -or $entry.version -cne $version -or $entry.source -cne $source -or
        $entry.icon -cne "$base/rustynotes-256.png" -or $entry.uninstall -cne '--uninstall' -or !$entry.experimental) {
        throw 'Unexpected RustyNotes metadata.'
    }
    $commit = (Invoke-RestMethod 'https://api.github.com/repos/gelenmedya/rustyfiles/commits/main').sha
    New-Item -ItemType Directory -Force -Path a,b | Out-Null
    Invoke-WebRequest "https://raw.githubusercontent.com/gelenmedya/rustyfiles/$commit/addons.json" -OutFile a/addons.json
    $original = Get-Content -Raw a/addons.json
    $list = ($original | ConvertFrom-Json).addons
    # Only replace our object, retaining catalog translations and host-owned metadata.
    $doc = [System.Text.Json.JsonDocument]::Parse([string]$original, [System.Text.Json.JsonDocumentOptions]::new())
    try {
        $matchesById = @($doc.RootElement.GetProperty('addons').EnumerateArray() |
            Where-Object { $_.GetProperty('id').GetString() -ceq $entry.id })
        if ($matchesById.Count -ne 1) { throw 'Expected one existing RustyNotes entry.' }
        $old = $matchesById[0].GetRawText()
    } finally { $doc.Dispose() }
    $record = $old | ConvertFrom-Json -AsHashtable
    if ($record.source -cne $source -or [version]$record.version -ge [version]$version) {
        throw 'Unexpected source or catalog version. Review the current listing.'
    }
    if (!$entry.screenshots.Count) { throw 'Missing gallery.' }
    foreach ($image in $entry.screenshots) {
        if (!$image.StartsWith("https://raw.githubusercontent.com/$repo/$tag/docs/screenshots/")) {
            throw "Unexpected gallery URL: $image"
        }
    }
    foreach ($key in 'version','files','icon','screenshots') { $record[$key] = $entry.$key }
    $json = ($record | ConvertTo-Json -Depth 12) -replace '\r?\n', "`n    "
    $updated = $original.Replace($old, $json)
    $items = ($updated | ConvertFrom-Json).addons
    $changed = $items | Where-Object id -CEQ $entry.id
    if ($items.Count -ne $list.Count -or $changed.version -cne $version) { throw 'Unexpected catalog structure.' }
    Set-Content b/addons.json -Value $updated -NoNewline -Encoding utf8NoBOM
    $patch = if ($Preview) { 'preview.patch' } else { 'rustyfiles.patch' }
    git -c core.autocrlf=false diff --no-index --no-prefix --output=$patch a/addons.json b/addons.json
    if ($LASTEXITCODE -ne 1) { throw 'Expected one catalog change.' }
    Push-Location a
    try {
        # Ignore the surrounding RustyNotes repository so Git checks the catalog at this root.
        git --git-dir=.unused --work-tree=. apply --no-index --check "../$patch"
        if ($LASTEXITCODE) { throw 'Catalog patch failed validation.' }
    } finally { Pop-Location }
    @"
# Update RustyNotes to $tag

Updates [RustyNotes]($source) and its screenshot gallery in addons.json. Existing catalog translations are preserved.

$proof

## System changes and privacy

Notes, drafts and preferences stay local under %APPDATA%\RustyNotes by default. Users can choose another notes folder or open external files. Starting with Windows is opt-in. The --uninstall command removes this installation's Run entry and preserves user data. The standalone installer is not run by RustyFiles.

RustyNotes has no self-updater or telemetry. Notes and HyperGlass desktop samples stay on the device. Opening a web link launches the user's browser.

## Appearance

RustyNotes reads and watches look.json for theme, colors, accent, font, text scale and window material. HyperGlass uses rf-glass with Acrylic fallback. The interface supports English, Brazilian Portuguese and Korean.

## Validation

Catalog base: gelenmedya/rustyfiles@$commit. Pending before submission: addons_page tests and Install, Open and Remove on Windows 11 through RustyFiles. ARM64 runtime behavior has not been tested.
"@ | Set-Content PR.md -Encoding utf8NoBOM
    Write-Output "Prepared $($out.FullName)"
} finally { Pop-Location }

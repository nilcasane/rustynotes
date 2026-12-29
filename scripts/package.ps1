[CmdletBinding()]
param(
    [ValidateSet('x64','arm64')][string]$Arch = 'x64',
    [string]$Executable = 'target\release\rustynotes.exe',
    [ValidatePattern('^[\w.-]+/[\w.-]+$')][string]$Repository,
    [string]$OutputDirectory = 'dist'
)
$ErrorActionPreference = 'Stop'
Push-Location (Split-Path $PSScriptRoot -Parent)
try {
    $version = (Select-String -Path Cargo.toml -Pattern '^version = "(.+)"').Matches[0].Groups[1].Value
    if ($env:GITHUB_REF_TYPE -eq 'tag' -and $env:GITHUB_REF_NAME -cne "v$version") {
        throw 'Tag and Cargo.toml do not match.'
    }
    $file = Get-Item -LiteralPath $Executable
    if ($file.Name -cne 'rustynotes.exe') { throw 'Expected rustynotes.exe' }
    if ($file.VersionInfo.ProductVersion -cne $version) {
        throw "Expected RustyNotes $version. Rebuild the executable before packaging."
    }
    $reader = [IO.BinaryReader]::new($file.OpenRead())
    try {
        $reader.BaseStream.Position = 0x3c
        $reader.BaseStream.Position = $reader.ReadUInt32()
        $machine = @{ x64 = 0x8664; arm64 = 0xaa64 }[$Arch]
        if ($reader.ReadUInt32() -ne 0x4550 -or $reader.ReadUInt16() -ne $machine) {
            throw "Not a Windows $Arch binary"
        }
    } finally { $reader.Dispose() }
    $output = New-Item -ItemType Directory -Force -Path $OutputDirectory
    $name = "rustynotes-$version-$Arch.zip"
    $zip = Join-Path $output.FullName $name
    Compress-Archive -LiteralPath $file.FullName, 'scripts/install.ps1', 'LICENSE', 'vendor/gpui_renderer_d3d11/LICENSE-APACHE', 'NOTICE.txt', 'README.md', 'CHANGELOG.md', 'DESIGN.md', 'assets' -DestinationPath $zip -Force
    $archive = [IO.Compression.ZipFile]::OpenRead($zip)
    try {
        $entry = $archive.GetEntry('rustynotes.exe')
        if (!$entry -or !$archive.GetEntry('LICENSE') -or !$archive.GetEntry('LICENSE-APACHE')) { throw 'Missing root entries' }
        $stream = $entry.Open()
        try {
            if ((Get-FileHash -InputStream $stream).Hash -ne (Get-FileHash $file.FullName).Hash) {
                throw 'Archived executable differs'
            }
        } finally { $stream.Dispose() }
    } finally { $archive.Dispose() }
    $hash = (Get-FileHash -Algorithm SHA256 $zip).Hash.ToLowerInvariant()
    $size = (Get-Item $zip).Length
    "$hash  $name" | Set-Content -Encoding ascii "$zip.sha256"
    Get-ChildItem $output.FullName -Filter "rustynotes-$version-*.zip.sha256" |
        Sort-Object Name | Get-Content | Set-Content -Encoding ascii (Join-Path $output.FullName SHA256SUMS.txt)
    if ($Repository) {
        $url = "https://github.com/$Repository"
        $sections = (Get-Content -Raw -Encoding utf8 -LiteralPath CHANGELOG.md) -split '(?m)^## '
        $notes = $sections | Where-Object { ($_ -split '\r?\n', 2)[0] -ceq $version }
        if (@($notes).Count -ne 1) { throw "Expected one changelog section for $version." }
        $body = ($notes -split '\r?\n', 2)[1].Trim()
        if (!$body) { throw 'Empty release notes.' }
        $body, '', "[Windows installation and checksum instructions]($url/blob/v$version/README.md#install)" |
            Set-Content -Encoding utf8 (Join-Path $output.FullName 'release-notes.md')
        Copy-Item -LiteralPath 'assets/rustynotes-256.png' -Destination $output.FullName -Force
        # Publish immutable links to real window captures without shipping them in the ZIP.
        $gallery = foreach ($image in 'studio-dark','glass','markdown','commands','light','preferences') {
            $path = "docs/screenshots/$image.png"
            $png = [IO.File]::ReadAllBytes((Get-Item -LiteralPath $path).FullName)
            if ($png.Length -lt 24 -or [BitConverter]::ToString($png, 0, 8) -cne '89-50-4E-47-0D-0A-1A-0A') {
                throw "Invalid gallery image: $path"
            }
            "https://raw.githubusercontent.com/$Repository/v$version/$path"
        }
        $entry = [ordered]@{
            id = 'rustynotes'
            name = 'RustyNotes'
            version = $version
            license = 'MIT'
            by = 'community'
            author = $Repository.Split('/')[0]
            experimental = $true
            source = $url
            icon = "$url/releases/download/v$version/rustynotes-256.png"
            screenshots = @($gallery)
            files = @{ $Arch = @{url = "$url/releases/download/v$version/$name"; sha256 = $hash; size = $size} }
            uninstall = '--uninstall'
            summary = 'Write plain text and Markdown notes in a floating editor with instant search.'
            description = 'Search local notes by title or content, edit Markdown tables and links, or use the simple editor. Auto-save applies only to the notes folder. RustyNotes follows the RustyFiles appearance, including HyperGlass. Windows startup is optional. The app is unsigned and sends no telemetry or notes over the network.'
            usage = 'Select Open, then press Win+Shift+N to hide or show RustyNotes. Use Ctrl+O to open a file, Ctrl+S to save, Ctrl+K for commands and Ctrl+, for Preferences. To exit, choose Quit from the tray menu.'
        }
        $entry | ConvertTo-Json -Depth 6 | Set-Content -Encoding utf8 (Join-Path $output.FullName "addons-entry-$Arch.json")
    }
    Write-Output "$name  $size bytes  SHA256 $hash"
} finally { Pop-Location }

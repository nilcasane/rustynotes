[CmdletBinding()]
param(
    [ValidateSet('x64','arm64')][string]$Arch = 'x64',
    [string]$Executable = 'target\release\rustynotes.exe',
    [ValidatePattern('^[\w.-]+/[\w.-]+$')][string]$Repository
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
    $output = New-Item -ItemType Directory -Force -Path dist
    $name = "rustynotes-$version-$Arch.zip"
    $zip = Join-Path $output.FullName $name
    Compress-Archive -LiteralPath $file.FullName, 'scripts/install.ps1', 'LICENSE', 'NOTICE.txt', 'README.md', 'CHANGELOG.md', 'DESIGN.md', 'rustynotes.png', 'assets' -DestinationPath $zip -Force
    $archive = [IO.Compression.ZipFile]::OpenRead($zip)
    try {
        $entry = $archive.GetEntry('rustynotes.exe')
        if (!$entry -or !$archive.GetEntry('LICENSE')) { throw 'Missing root entries' }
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
        Copy-Item -LiteralPath 'assets/rustynotes-256.png' -Destination $output.FullName -Force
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
            files = @{ $Arch = @{url = "$url/releases/download/v$version/$name"; sha256 = $hash; size = $size} }
            uninstall = '--uninstall'
            summary = 'A floating text editor and Markdown notes with instant search.'
            description = 'Edit text files and Markdown in a floating window. Search an autosaved library of local notes and follow the RustyFiles appearance, including HyperGlass. RustyNotes sends no data over the network.'
            usage = 'Press Ctrl+Alt+N to show or hide RustyNotes, Ctrl+O to open a file and Ctrl+K for commands. Press Ctrl+, to edit settings.toml. Restart RustyNotes after changing its settings.'
        }
        $entry | ConvertTo-Json -Depth 6 | Set-Content -Encoding utf8 (Join-Path $output.FullName "addons-entry-$Arch.json")
    }
    Write-Output "$name  $size bytes  SHA256 $hash"
} finally { Pop-Location }

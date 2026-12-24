# Per-user standalone installation. Never remove the user's notes or settings.
[CmdletBinding()]
param([switch]$Uninstall, [string]$Executable = 'target\release\rustynotes.exe')
$ErrorActionPreference = 'Stop'
$dir = Join-Path ([Environment]::GetFolderPath('LocalApplicationData')) 'Programs\RustyNotes'
$exe = Join-Path $dir 'rustynotes.exe'
$helper = Join-Path $dir 'uninstall.ps1'
$link = Join-Path ([Environment]::GetFolderPath('Programs')) 'RustyNotes.lnk'
$key = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\RustyNotes'
$classes = 'Software\Classes'
$handler = "$classes\Applications\rustynotes.exe"
$progId = 'RustyNotes.Text'
$capabilities = 'Software\RustyNotes\Capabilities'
$registered = 'Software\RegisteredApplications'
$formats = '.txt','.log','.md','.markdown','.mdown','.mkd','.mdx','.ini','.cfg','.conf','.toml','.json','.yaml','.yml','.csv','.tsv','.xml'
$command = '"{0}" "%1"' -f $exe
$userHive = [Microsoft.Win32.Registry]::CurrentUser
function Update-RustyNotesPath([switch]$Remove) {
    $envKey = $userHive.OpenSubKey('Environment', $true)
    try {
        # Preserve unexpanded variables and the registry value type.
        $raw = $envKey.GetValue('Path', $null, [Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames)
        $kind = if ($null -eq $raw) { [Microsoft.Win32.RegistryValueKind]::ExpandString } else { $envKey.GetValueKind('Path') }
        $entries = [string]$raw -split ';'
        if ($Remove) {
            if (!$ownsPath -or $entries -notcontains $dir) { return }
            $next = ($entries | Where-Object { $_ -ne $dir }) -join ';'
        } else {
            foreach ($entry in $entries) {
                if ([Environment]::ExpandEnvironmentVariables($entry.Trim('"')).TrimEnd('\') -eq $dir) { return }
            }
            $next = if ($raw) { "$raw;$dir" } else { $dir }
        }
        $envKey.SetValue('Path', $next, $kind)
        if (!$Remove) {
            $null = New-ItemProperty -LiteralPath $key -Name AddedToPath -Value 1 -PropertyType DWord -Force
        }
    } finally { $envKey.Dispose() }
    $result = [UIntPtr]::Zero
    [void][RustyNotes.Shell]::SendMessageTimeout([IntPtr]0xffff, 0x1a, [UIntPtr]::Zero, 'Environment', 2, 2000, [ref]$result)
}
function Set-RustyNotesValue([string]$path, [string]$name, [string]$value) {
    $item = $userHive.CreateSubKey($path)
    try { $item.SetValue($name, $value, [Microsoft.Win32.RegistryValueKind]::String) }
    finally { $item.Dispose() }
}
function Get-RustyNotesValue([string]$path, [string]$name) {
    [Microsoft.Win32.Registry]::GetValue("HKEY_CURRENT_USER\$path", $name, $null)
}
function Update-RustyNotesAssociations {
    if (-not ('RustyNotes.Shell' -as [type])) {
        Add-Type -Namespace RustyNotes -Name Shell -MemberDefinition @'
[System.Runtime.InteropServices.DllImport("shell32.dll")]
public static extern void SHChangeNotify(int eventId, uint flags, System.IntPtr item1, System.IntPtr item2);
[System.Runtime.InteropServices.DllImport("user32.dll", CharSet=System.Runtime.InteropServices.CharSet.Unicode)]
public static extern System.IntPtr SendMessageTimeout(System.IntPtr hwnd, uint msg, System.UIntPtr wp, string lp, uint flags, uint timeout, out System.UIntPtr result);
'@
    }
    [RustyNotes.Shell]::SHChangeNotify(0x08000000, 0, [IntPtr]::Zero, [IntPtr]::Zero)
}
function Register-RustyNotesEditor {
    # Leave SupportedTypes absent so extensionless documents are eligible too.
    Set-RustyNotesValue $handler 'FriendlyAppName' 'RustyNotes'
    Set-RustyNotesValue "$classes\$progId" '' 'RustyNotes text document'
    foreach ($path in $handler,"$classes\$progId") {
        Set-RustyNotesValue "$path\DefaultIcon" '' "$exe,0"
        Set-RustyNotesValue "$path\shell\open\command" '' $command
    }
    Set-RustyNotesValue $capabilities 'ApplicationName' 'RustyNotes'
    Set-RustyNotesValue $capabilities 'ApplicationDescription' 'Edit plain text and Markdown files in RustyNotes.'
    Set-RustyNotesValue $capabilities 'ApplicationIcon' "$exe,0"
    foreach ($ext in $formats) {
        Set-RustyNotesValue "$capabilities\FileAssociations" $ext $progId
        Set-RustyNotesValue "$classes\$ext\OpenWithProgids" $progId ''
    }
    Set-RustyNotesValue $registered 'RustyNotes' $capabilities
    Update-RustyNotesAssociations
}
function Unregister-RustyNotesEditor {
    if ((Get-RustyNotesValue $registered 'RustyNotes') -eq $capabilities) {
        $item = $userHive.OpenSubKey($registered, $true)
        try { $item.DeleteValue('RustyNotes', $false) } finally { $item.Dispose() }
        $userHive.DeleteSubKeyTree($capabilities, $false)
    }
    if ((Get-RustyNotesValue "$classes\$progId\shell\open\command" '') -eq $command) {
        foreach ($ext in $formats) {
            $item = $userHive.OpenSubKey("$classes\$ext\OpenWithProgids", $true)
            if ($item) {
                try { $item.DeleteValue($progId, $false) } finally { $item.Dispose() }
            }
        }
        $userHive.DeleteSubKeyTree("$classes\$progId", $false)
    }
    if ((Get-RustyNotesValue "$handler\shell\open\command" '') -eq $command) {
        $userHive.DeleteSubKeyTree($handler, $false)
    }
    Update-RustyNotesAssociations
}
$shell = New-Object -ComObject WScript.Shell
$shortcut = $shell.CreateShortcut($link)
if ((Test-Path -LiteralPath $link) -and $shortcut.TargetPath -ne $exe) { throw 'Another installation owns the shortcut.' }
if ((Test-Path -LiteralPath $key) -and (Get-ItemProperty $key).InstallLocation -ne $dir) { throw 'Another installation owns the registration.' }
function Invoke-RustyNotesCommand([string]$program, [string]$arguments) {
    $request = Start-Process -FilePath $program -ArgumentList $arguments -WindowStyle Hidden -PassThru
    if (!$request.WaitForExit(15000) -or $request.ExitCode -ne 0) { throw 'RustyNotes could not complete the request.' }
}
$running = @(Get-Process -Name rustynotes -ErrorAction SilentlyContinue)
$ownsPath = (Get-ItemProperty -LiteralPath $key -Name AddedToPath -ErrorAction SilentlyContinue).AddedToPath -eq 1
if ($Uninstall) {
    if ($PSCommandPath -ne $helper -or !(Test-Path -LiteralPath $key)) { throw 'Use Windows Installed apps to uninstall.' }
    if (Test-Path -LiteralPath $exe) { Invoke-RustyNotesCommand $exe '--uninstall' }
    foreach ($app in $running) {
        if ($app.Path -eq $exe -and !$app.WaitForExit(30000)) { throw 'RustyNotes is still saving.' }
    }
    Unregister-RustyNotesEditor
    Update-RustyNotesPath -Remove
    foreach ($item in $exe,$link,$helper) {
        if (Test-Path -LiteralPath $item) { Remove-Item -LiteralPath $item }
    }
    Remove-Item -LiteralPath $key
    if (!(Get-ChildItem -LiteralPath $dir -Force)) { [IO.Directory]::Delete($dir) }
    return
}
$source = Get-Item -LiteralPath $Executable
foreach ($path in $handler,"$classes\$progId") {
    $existing = Get-RustyNotesValue "$path\shell\open\command" ''
    if ($existing -and $existing -ne $command) { throw 'Another RustyNotes installation owns this file handler.' }
}
$existing = Get-RustyNotesValue $registered 'RustyNotes'
if ($existing -and $existing -ne $capabilities) { throw 'Another installation owns the Default apps entry.' }
$version = $source.VersionInfo.ProductVersion
if ($source.VersionInfo.ProductName -ne 'RustyNotes' -or !$version -or $source.FullName -eq $exe) { throw 'Expected a separate RustyNotes build.' }
if ((Test-Path -LiteralPath $dir) -and !(Test-Path -LiteralPath $key)) { throw 'Destination already exists.' }
$dev = Join-Path (Split-Path $PSScriptRoot -Parent) 'target\release\rustynotes.exe'
if ($running.Count -gt 1 -or ($running.Count -eq 1 -and $running[0].Path -notin @($exe,$dev))) { throw 'Quit other RustyNotes copies first.' }
if ($running.Count -eq 1) {
    $old = $running[0]
    $null = $old.Handle
    Invoke-RustyNotesCommand $source.FullName "--prepare-restart $($old.Id)"
    if (!$old.WaitForExit(30000) -or $old.ExitCode -ne 0) { throw 'Previous session did not finish saving.' }
}
$null = New-Item -ItemType Directory -Force -Path $dir
Copy-Item -LiteralPath $source.FullName -Destination $exe -Force
if ((Get-FileHash $exe).Hash -ne (Get-FileHash $source.FullName).Hash) { throw 'Copy verification failed.' }
Copy-Item -LiteralPath $PSCommandPath -Destination $helper -Force
$shortcut.TargetPath = $exe
$shortcut.WorkingDirectory = $dir
$shortcut.IconLocation = "$exe,0"
$shortcut.Description = 'RustyNotes'
$shortcut.Save()
$null = New-Item -Path $key -Force
$values = @{
    DisplayName = 'RustyNotes'
    DisplayIcon = "$exe,0"
    DisplayVersion = $version
    InstallLocation = $dir
    URLInfoAbout = 'https://github.com/nilcasane/rustynotes'
    UninstallString = '"{0}\System32\WindowsPowerShell\v1.0\powershell.exe" -NoProfile -File "{1}" -Uninstall' -f $env:SystemRoot,$helper
    NoModify = 1
    NoRepair = 1
    EstimatedSize = [int][Math]::Ceiling($source.Length/1KB)
}
if ($ownsPath) { $values.AddedToPath = 1 }
foreach ($pair in $values.GetEnumerator()) {
    $type = if ($pair.Value -is [int]) { 'DWord' } else { 'String' }
    $null = New-ItemProperty -LiteralPath $key -Name $pair.Key -Value $pair.Value -PropertyType $type -Force
}
if ($shell.CreateShortcut($link).TargetPath -ne $exe) { throw 'Start shortcut verification failed.' }
Register-RustyNotesEditor
Update-RustyNotesPath
$app = Start-Process -FilePath $exe -WorkingDirectory $dir -WindowStyle Normal -PassThru
if ($app.WaitForExit(1800)) { throw 'Installed app exited early.' }
$app.Refresh()
$app | Select-Object Id,Path,Responding,ProductVersion
Get-ItemProperty $key | Select-Object DisplayName,DisplayVersion,InstallLocation,UninstallString

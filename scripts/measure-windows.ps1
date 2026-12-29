#requires -Version 7.0
# Windows-only. Never activate or switch to the test desktop.
param(
    [string]$Executable = 'target\release\rustynotes.exe',
    [string]$Baseline,
    [switch]$Extended
)
$ErrorActionPreference = 'Stop'
if (!('NotesDesktop' -as [type])) {
Add-Type -TypeDefinition @'
using System;
using System.Collections.Generic;
using System.ComponentModel;
using System.Diagnostics;
using System.Runtime.InteropServices;
using System.Text;
public sealed class NotesDesktop : IDisposable {
    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
    struct Startup {
        public int size;
        public string reserved, desktop, title;
        public uint x,y,width,height,columns,lines,attr,flags;
        public ushort show, dataSize;
        public IntPtr data, stdin, stdout, stderr;
    }
    [StructLayout(LayoutKind.Sequential)]
    struct Info { public IntPtr process, thread; public int pid, tid; }
    delegate bool Callback(IntPtr window, IntPtr state);
    [DllImport("user32.dll",CharSet=CharSet.Unicode,SetLastError=true)]
    static extern IntPtr CreateDesktopW(string name, IntPtr device, IntPtr mode, uint flags, uint access, IntPtr attrs);
    [DllImport("user32.dll")] static extern bool CloseDesktop(IntPtr desktop);
    [DllImport("kernel32.dll",CharSet=CharSet.Unicode,SetLastError=true)]
    static extern bool CreateProcessW(string exe,StringBuilder args,IntPtr pa,IntPtr ta,bool inherit,uint flags,IntPtr env,string cwd,ref Startup si,out Info pi);
    [DllImport("kernel32.dll")] static extern bool CloseHandle(IntPtr h);
    [DllImport("user32.dll")] static extern bool EnumDesktopWindows(IntPtr d,Callback callback,IntPtr arg);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h,out int pid);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
    [DllImport("user32.dll",CharSet=CharSet.Unicode)] static extern int GetWindowTextW(IntPtr h,StringBuilder text,int n);
    [DllImport("user32.dll")] static extern bool PostMessageW(IntPtr h,uint msg,int w,int l);
    readonly string name = "RustyNotesTest" + Guid.NewGuid().ToString("N");
    readonly IntPtr desktop;
    public NotesDesktop() {
        desktop=CreateDesktopW(name,IntPtr.Zero,IntPtr.Zero,0,0x1ff,IntPtr.Zero);
        if(desktop==IntPtr.Zero) throw new Win32Exception();
    }
    public void Dispose() { CloseDesktop(desktop); }
    public Process Start(string exe, string args) {
        Startup si = new Startup {size=Marshal.SizeOf<Startup>(),desktop=name,flags=1,show=0};
        Info info;
        if(!CreateProcessW(exe,new StringBuilder("\""+exe+"\" "+args),IntPtr.Zero,IntPtr.Zero,false,0,IntPtr.Zero,null,ref si,out info))
            throw new Win32Exception();
        try { var p=Process.GetProcessById(info.pid); var handle=p.Handle; return p; }
        finally { CloseHandle(info.process); CloseHandle(info.thread); }
    }
    public Dictionary<IntPtr,string> Windows(int pid) {
        var result=new Dictionary<IntPtr,string>();
        EnumDesktopWindows(desktop,(h,p)=>{
            int owner;
            GetWindowThreadProcessId(h,out owner);
            if(owner==pid && IsWindowVisible(h)){
                var title=new StringBuilder(512);
                if(GetWindowTextW(h,title,512)>0) result[h]=title.ToString();
            }
            return true;
        },IntPtr.Zero);
        return result;
    }
    // Address only the editor HWND on this private desktop. No keyboard events,
    // focus changes, clipboard operations or input on the interactive desktop.
    public void EditTestDocument(int pid) {
        EditTestDocument(pid, "Active");
    }
    public void EditTestDocument(int pid, string title, char key = 'X') {
        foreach (var pair in Windows(pid)) {
            if (pair.Value.StartsWith(title) && PostMessageW(pair.Key,258,key,1)) return;
        }
        throw new InvalidOperationException("Missing test editor");
    }
    // Exercise GPUI's WM_ACTIVATE path without switching Windows desktops.
    public void TestActivation(int pid, bool active) {
        foreach (var pair in Windows(pid)) {
            if (pair.Value.StartsWith("Note1") && PostMessageW(pair.Key,6,active ? 1 : 0,0)) return;
        }
        throw new InvalidOperationException("Missing test editor");
    }
}
'@
}
$desktop = [NotesDesktop]::new()
$oldHome = $env:RUSTYNOTES_HOME
$oldLook = $env:RUSTYFILES_LOOK
$oldFrameLog = $env:GPUI_FRAME_LOG
function Invoke-NotesCommand([string]$Command) {
    $child = $desktop.Start($exe, $Command)
    try {
        if (!$child.WaitForExit(6000) -or $child.ExitCode -ne 0) { throw "Command failed: $Command" }
    } finally { $child.Dispose() }
}
function Wait-NotesWindows([int]$Count, [string]$Pattern) {
    $clock = [Diagnostics.Stopwatch]::StartNew()
    do {
        $titles = @($desktop.Windows($app.Id).Values)
        if ($titles.Count -eq $Count -and (!$Pattern -or ($titles -match $Pattern))) {return}
        if ($app.HasExited -or $clock.ElapsedMilliseconds -gt 8000) { throw "Expected $Count windows matching $Pattern. Found $titles" }
        Start-Sleep -Milliseconds 35
    } while ($true)
}
function Measure-NotesWindows([string]$Phase, [int]$Delay = 350) {
    Start-Sleep -Milliseconds $Delay
    $app.Refresh()
    $gpu = @(Get-CimInstance Win32_PerfFormattedData_GPUPerformanceCounters_GPUProcessMemory -Filter "Name LIKE 'pid_$($app.Id)[_]%'" -ErrorAction SilentlyContinue)
    $ws = Get-CimInstance Win32_PerfFormattedData_PerfProc_Process -Filter "IDProcess=$($app.Id)" -ErrorAction SilentlyContinue
    [ordered]@{
        Build = $label
        Phase = $Phase
        PID = $app.Id
        Windows = $desktop.Windows($app.Id).Count
        PrivateMiB = [math]::Round($app.PrivateMemorySize64/1MB,2)
        ResidentPrivateMiB = if ($ws) {[math]::Round($ws.WorkingSetPrivate/1MB,2)}
        DedicatedMiB = if ($gpu.Count) {[math]::Round(($gpu | Measure-Object DedicatedUsage -Sum).Sum/1MB,2)}
        SharedMiB = if ($gpu.Count) {[math]::Round(($gpu | Measure-Object SharedUsage -Sum).Sum/1MB,2)}
    } | ConvertTo-Json -Compress
}
function Measure-DocumentSwitches {
    # Keep both the document set and the window dimensions identical across builds.
    $paths = foreach ($i in 1..4) {
        $path = Join-Path $root "Large$i.log"
        [IO.File]::WriteAllText($path, (('a' * 126 + "`r`n") * 32768))
        '"{0}"' -f $path
    }
    $clock = [Diagnostics.Stopwatch]::StartNew()
    Invoke-NotesCommand ($paths -join ' ')
    Wait-NotesWindows 1 '^Large4'
    "Four files to last title: $($clock.ElapsedMilliseconds) ms"
    Measure-NotesWindows 'FourFiles4MiB'
    $clock.Restart()
    Invoke-NotesCommand $paths[0]
    Wait-NotesWindows 1 '^Large1'
    "Switch via CLI to first title: $($clock.ElapsedMilliseconds) ms"
    Invoke-NotesCommand '--open Note1.txt'
    Wait-NotesWindows 1 '^Note1'
    Measure-NotesWindows 'BackToSmall'
    $frames = @(Get-Content -LiteralPath $env:GPUI_FRAME_LOG).Count
    foreach ($i in 1..3) {
        $desktop.EditTestDocument($app.Id, 'Note1')
        Start-Sleep -Milliseconds 500
    }
    $content = [IO.File]::ReadAllText("$root\Notes\Note1.txt")
    if ($content -ne 'XXXExample note 1') { throw 'Autosave or cursor position mismatch' }
    "Frames during three edits and autosaves: $(@(Get-Content -LiteralPath $env:GPUI_FRAME_LOG).Count - $frames)"
    $desktop.TestActivation($app.Id, $true)
    Start-Sleep -Milliseconds 120
    $desktop.TestActivation($app.Id, $false)
    Measure-NotesWindows 'AfterDeactivationMessage' 3700
    $desktop.TestActivation($app.Id, $true)
    Invoke-NotesCommand '--open Note2.txt'
    Wait-NotesWindows 1 '^Note2'
    Invoke-NotesCommand '--open Note1.txt'
    Wait-NotesWindows 1 '^Note1'
    if ($Label -eq 'Current') {
        $desktop.EditTestDocument($app.Id, 'Note1', '!')
        Start-Sleep -Milliseconds 600
        if ([IO.File]::ReadAllText("$root\Notes\Note1.txt") -ne 'XXX!Example note 1') {
            throw 'Switching notes lost the caret or failed to save'
        }
        'Cursor restoration and autosave passed'
    }
}
function Invoke-NotesTrial([string]$File, [string]$Label) {
    $exe = (Resolve-Path -LiteralPath $File).Path
    $root = Join-Path ([IO.Path]::GetTempPath()) ('rustynotes-windows-' + [guid]::NewGuid().ToString('N'))
    $env:RUSTYNOTES_HOME = $root
    $env:RUSTYFILES_LOOK = Join-Path $root 'look.json'
    if ($Extended) { $env:GPUI_FRAME_LOG = Join-Path $root 'frames.tsv' }
    $library = New-Item -ItemType Directory -Path "$root\Notes" -Force
    Set-Content -LiteralPath "$root\settings.toml" -Value 'hotkey_enabled = false','hotkey = ""','language = "en"'
    Set-Content -LiteralPath $env:RUSTYFILES_LOOK -Value '{"theme":"dark","material":"solid"}'
    foreach ($i in 1..4) { [IO.File]::WriteAllText("$library\Note$i.txt", "Example note $i") }
    $app = $desktop.Start($exe,'--open Note1.txt')
    try {
        Wait-NotesWindows 1 '^Note1'
        Measure-NotesWindows 'Small' 1400
        if ($Extended) { Measure-DocumentSwitches }
        $log = Join-Path $root 'Active.log'
        [IO.File]::WriteAllText($log, (("Record: " + ('X' * 52) + [Environment]::NewLine) * 4096))
        $original = (Get-FileHash -LiteralPath $log).Hash
        Invoke-NotesCommand ('"' + $log + '"')
        Wait-NotesWindows 1 '^Active'
        Measure-NotesWindows 'ActiveLog' 950
        if ($Label -eq 'Current') {
            $desktop.EditTestDocument($app.Id)
            Wait-NotesWindows 1 '^Active.*\*'
            Invoke-NotesCommand '--open Note4.txt'
            Wait-NotesWindows 1 '^Note4'
            Invoke-NotesCommand '--search Note'
            $hideTimer = [Diagnostics.Stopwatch]::StartNew()
            Invoke-NotesCommand '--toggle'
            Wait-NotesWindows 0 ''
            if (!$app.WaitForExit(12000)) {throw 'Expected deep sleep'}
            "Editor exited after $($hideTimer.ElapsedMilliseconds) ms"
            $next = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($app.Id)" |
                Where-Object { $_.ExecutablePath -eq $exe -and $_.CommandLine -match '--resident' })
            if ($next.Count -ne 1) {throw 'Missing tray successor'}
            $app = Get-Process -Id $next[0].ProcessId
            $null = $app.Handle
            Start-Sleep -Milliseconds 650
            # Explorer usually has no notification area on a secondary desktop.
            # In that case the resident process opens a visible fallback editor.
            if ($desktop.Windows($app.Id).Count -eq 0) {
                Measure-NotesWindows 'Tray'
                Invoke-NotesCommand '--toggle'
            } else {
                Write-Warning 'Resident fallback window present. Skipping tray counters.'
            }
            Wait-NotesWindows 1 '^Note4'
            Invoke-NotesCommand ('"' + $log + '"')
            Wait-NotesWindows 1 '^Active.*\*'
            if ((Get-FileHash -LiteralPath $log).Hash -ne $original) {throw 'Original document changed'}
            'Window lifecycle and manual draft recovery passed'
        }
    } finally {
        if (!$app.HasExited) { Invoke-NotesCommand '--quit' }
        if (!$app.WaitForExit(8000) -or $app.ExitCode -ne 0) {throw 'Unexpected application exit'}
        if ((Resolve-Path -LiteralPath $root).Path -eq $root -and $root -eq $env:RUSTYNOTES_HOME) {
            Remove-Item -LiteralPath $root -Recurse -Force
        }
    }
}
try {
    if ($Baseline) { Invoke-NotesTrial $Baseline 'Previous' }
    Invoke-NotesTrial $Executable 'Current'
} finally {
    $desktop.Dispose()
    $env:RUSTYNOTES_HOME = $oldHome
    $env:RUSTYFILES_LOOK = $oldLook
    $env:GPUI_FRAME_LOG = $oldFrameLog
}

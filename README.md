# RustyNotes

A small, native Markdown window for Windows 11. Press **Ctrl+Alt+N** to bring it up, type, then press the shortcut again to hide it. Open **Ctrl+K** for commands.

![RustyNotes on Windows 11 with the sidebar and inline Markdown](rustynotes.png)

RustyNotes is an independent community add-on for [RustyFiles](https://github.com/gelenmedya/rustyfiles). The same executable works on its own. It uses Rust 2024, [rf-gpui](https://github.com/gelenmedya/rf-gpui), Direct3D 11 and Win32. Notes stay on disk. No browser, account, network service or updater is required.

## Install

1. Use `rustynotes-0.1.0-x64.zip` on a Windows 11 x64 machine. Compare its SHA-256 with the accompanying `.zip.sha256` from a trusted source.
2. Extract the archive to a permanent folder and run `rustynotes.exe`. The local build is unsigned.
3. Start typing. An empty workspace creates a file on the first edit. Click the title to rename it. Click the leftmost icon to show the note list.
4. Closing the window hides it. Use the tray icon or launch the executable again to bring it back. To exit and finish pending saves, use **Ctrl+Q** or **Quit** in the tray menu.

```powershell
$zip = 'rustynotes-0.1.0-x64.zip'
if ((Get-FileHash $zip -Algorithm SHA256).Hash -ne ((Get-Content "$zip.sha256" -Raw) -split '\s+')[0]) {
    throw 'Checksum mismatch'
}
Expand-Archive $zip -DestinationPath .\RustyNotes
.\RustyNotes\rustynotes.exe
```

Before moving or removing a standalone installation, run `rustynotes.exe --uninstall` to clear its optional startup entry and request a clean shutdown. Notes and preferences are retained. The source checkout does not register RustyNotes in the RustyFiles catalog.

## Writing and navigation

Markdown stays visible and editable. Headings, emphasis, strong text, code spans, fenced code, lists and completed tasks are styled in place. Enter continues a list, and Enter on an empty marker exits it. Click the brackets of a task to toggle it. This is a focused Markdown subset with no HTML execution or separate preview.

| Shortcut | Action |
| --- | --- |
| Ctrl+Alt+N | Show or hide globally while running |
| Ctrl+K | Search commands |
| Ctrl+P or Ctrl+F | Find a note by title or content |
| Up / Down, Enter, Esc | Select, accept or dismiss search and commands |
| Ctrl+\ | Toggle sidebar |
| Ctrl+N, F2, Ctrl+D | New, rename, duplicate |
| Ctrl+Shift+D | Confirm moving the note to local trash |
| Ctrl+1, Ctrl+Shift+L | Toggle a heading or bullet on the current line |
| Ctrl+B, Ctrl+I, Ctrl+Shift+C | Wrap text in bold, italic or a code fence |
| Ctrl+Enter | Make or toggle a task |
| Ctrl+Z, Ctrl+Y | Undo and redo within the current note |
| Ctrl+S, Ctrl+R | Save now, reload notes from disk |
| Ctrl+Shift+P | Toggle always on top |
| Ctrl+, | Open settings in Notepad |
| Esc or Ctrl+W | Hide the writing window |
| Ctrl+Q | Save and quit |

## Storage and settings

New installations create `%APPDATA%\RustyNotes\settings.toml`. Existing installations keep their previous profile when the new folder is absent. Edit the active settings file, quit with **Ctrl+Q**, then relaunch. Window bounds, sidebar, pin and last note are stored separately in `session.toml`.

```toml
notes_dir = "Notes"
hotkey = "Ctrl+Alt+N"
theme = "auto"
mica = true
startup = false
```

- A relative notes path resolves against the RustyNotes profile. An absolute path such as `'D:\Writing'` selects another directory. Changing this setting does not move your files.
- The shortcut accepts Ctrl, Alt, Shift and Win plus a letter, digit, Space or F1–F24. Use an empty string to disable it. An unavailable shortcut produces a warning.
- Choose `auto`, `system`, `light`, `dark` or `black`. Auto reads the RustyFiles theme, then falls back to the launch preference and Windows. RustyNotes also reads supported accent, font, text scale, animation and theme folder colors. It uses native Mica, Mica Alt, blur or solid backgrounds. Custom HyperGlass falls back to Mica. Set `mica = false` for an opaque window.
- Startup is opt-in. When enabled the program registers its current executable with `--resident` in the current user's Run key. Disable the option and relaunch to remove that entry. Relaunch from the new location after an update.
- Set `RUSTYNOTES_HOME` to isolate the entire profile for development. This also suppresses startup registration.

Notes are regular UTF-8 `.md` files directly inside the notes folder. A note title is its filename without the extension. The app indexes titles and bodies in memory, so memory use grows with the collection. Unreadable files are skipped with a warning. Subfolders are excluded. Use **Ctrl+R** after external edits.

The disk worker coalesces edits over 240 ms, syncs a sibling temporary file and uses a write-through rename. Switching notes and quitting wait for pending writes. A crash can lose changes still in memory. An interrupted write may leave a `.rustynotes-*.tmp` file in the same folder. Compare it with the note before recovering it. Existing BOMs are retained and edited notes use the first line's newline convention.

If the on-disk bytes have changed, the app blocks the save. Use **Ctrl+D** to preserve your version as a separate note, then reload. Avoid simultaneous writers. Deleted files go to `.trash` in the notes folder. Move a file back, give it a unique name, then reload. Keep independent backups.

## Command line

```powershell
.\rustynotes.exe --create "Project notes"
.\rustynotes.exe --open "Project notes"
.\rustynotes.exe --search "release"
.\rustynotes.exe --settings
.\rustynotes.exe --toggle
.\rustynotes.exe --resident
.\rustynotes.exe --quit
```

`--create` without a title chooses Untitled. Name collisions receive numeric suffixes. Open accepts a title or a filename inside the configured library. Search opens the filtered list. A second invocation forwards a request to the existing instance for that profile. Its exit status reports delivery, and file errors appear in the window. No HyperSearch protocol is assumed. The typed requests in `src/config.rs` and pure search functions in `src/search.rs` provide the extension points.

RustyFiles launch flags `--theme` and `--lang` are accepted. The UI is English. `--quit-with PID` follows the lifetime of a host process. Host preferences are read from `RUSTYFILES_CONFIG_DIR` or `%APPDATA%\rustyfiles`. RustyNotes does not edit the host's settings, add-on manifest or file associations.

## Development

Use Windows 11, stable Rust MSVC with rustfmt and Clippy, Git, Visual Studio's **Desktop development with C++** workload and a [Windows 11 SDK](https://learn.microsoft.com/en-us/windows/apps/windows-sdk/downloads) with `fxc.exe` and `rc.exe`. Run these commands from a Developer PowerShell in this checkout. Cargo needs network access for the first dependency fetch.

```powershell
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo build --locked --release
.\scripts\smoke.ps1
.\scripts\package.ps1
```

The optional smoke test needs an interactive desktop. It runs the release executable in a temporary profile, exercises single-instance commands and reports launch-to-file latency, working set and idle CPU time. These measurements include the test harness and vary by machine.

The package script checks the PE architecture and compares the archived executable to the build. It creates `dist\rustynotes-0.1.0-x64.zip`, its SHA-256 file and `SHA256SUMS.txt`. Pass `-Repository owner/repository` only when the intended GitHub location is known to generate a draft community entry. Merge per-architecture `files` objects if distributing both architectures. The release workflow builds Windows x64 and ARM64 artifacts without publishing a release. See [DESIGN.md](DESIGN.md) for the architecture and reference implementations.

## License

MIT. See [LICENSE](LICENSE).

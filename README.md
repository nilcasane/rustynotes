# <img src="assets/rustynotes-256.png" width="48" alt="" align="absmiddle"> RustyNotes

A native Windows 11 text editor with an autosaved notes library. Press **Ctrl+O** to open a file, **Win+Shift+N** to show or hide the window and **Ctrl+K** for commands.

![RustyNotes on Windows 11 with the sidebar and inline Markdown](https://raw.githubusercontent.com/nilcasane/rustynotes/main/docs/screenshots/studio-dark.png)

[View all six screenshots](https://github.com/nilcasane/rustynotes/tree/main/docs/screenshots)

RustyNotes is an independent community add-on for [RustyFiles](https://github.com/gelenmedya/rustyfiles). The same executable works on its own. It uses Rust 2024, [rf-gpui](https://github.com/gelenmedya/rf-gpui), Direct3D 11 and Win32. Notes stay on disk. No browser, account, network service or updater is required.

The per-user installer adds `rustynotes` to your user PATH. Open a new terminal and run `rustynotes "C:\Notes\Project plan.txt"` from any directory. The portable ZIP alone does not change PATH.

## Install

1. Download `rustynotes-0.1.4-x64.zip` for Windows 11 on Intel or AMD, or `rustynotes-0.1.4-arm64.zip` for Windows 11 on Arm. Compare its SHA-256 with the accompanying `.zip.sha256` from a trusted source.
2. Extract the archive to a permanent folder and run `rustynotes.exe`. The local build is unsigned.
3. Start typing. An empty workspace creates a file on the first edit. Click the title to rename it. Click the leftmost icon to show the note list.
4. By default, **X** and **Alt+F4** hide the editor in the system tray. Turn off **Preferences → General → Minimize to tray on close** to quit instead. RustyNotes saves your session and pending drafts before exiting. **Ctrl+Q** and **Quit** in the tray menu always quit the app.

```powershell
$zip = 'rustynotes-0.1.4-x64.zip'
if ((Get-FileHash $zip -Algorithm SHA256).Hash -ne ((Get-Content "$zip.sha256" -Raw) -split '\s+')[0]) {
    throw 'Checksum mismatch'
}
Expand-Archive $zip -DestinationPath .\RustyNotes
.\RustyNotes\rustynotes.exe
```

To update a standalone copy, quit RustyNotes with **Ctrl+Q**, extract the new ZIP and start the new executable. For a versioned RustyFiles installation, opening the newer version requests a clean handoff from the older version in the same add-on folder. If the handoff fails, check the previous window before retrying. The source checkout does not register RustyNotes in the RustyFiles catalog.

Before removing a standalone installation, run `rustynotes.exe --uninstall` and wait for a successful exit. This clears the installation's optional startup entry and keeps notes and preferences. Recovery data stays in the profile under `restart.toml` and `draft-bases/`. Save or discard sensitive drafts yourself before removal if you do not want them retained.

## Open and save text files

Use the folder button, **Ctrl+O**, drag and drop, or File Explorer's **Open with** and choose `rustynotes.exe`. Select multiple files to open them in the sidebar.

For Start menu, **Open with** and **Default apps** integration, quit the portable copy and run `.\install.ps1 -Executable .\rustynotes.exe` from the extracted ZIP in PowerShell. This installs RustyNotes for your Windows account. Open **Preferences → General → Default text editor → Choose in Windows…** and choose RustyNotes for each extension you want, such as `.txt` or `.md`. The installer preserves existing defaults. For a file without an extension, use **Open with** or **Ctrl+O**. Remove the installed copy from Windows **Installed apps**.

Open and Save As use the registered Windows file dialogs. When RustyFiles handles these dialogs, its picker can forward requests to the running desktop session. RustyNotes reads `RUSTYFILES_CONFIG_DIR` for appearance, then clears it together with `RUSTYFILES_INSTANCE` and `RUSTYFILES_MULTI_INSTANCE` in its own process so test profiles stay out of the picker. Use `RUSTYNOTES_HOME` to isolate notes during testing.

- **Standalone files** stay at their original paths. Use **Ctrl+S** to write changes to the original. Switch documents or quit without a save prompt. RustyNotes reopens your files and pending drafts on the next launch. A dot beside the title marks unsaved changes in the header and sidebar. Use **Ctrl+K → Discard draft** to explicitly abandon pending changes.
- **Library notes** are saved automatically by default. Turn off **Preferences → General → Auto-save** to keep pending edits in local recovery drafts until **Ctrl+S**. Use **Ctrl+N** for a new note. New notes default to plain text. F2 can change a note's extension.
- **New note titles** follow the first line until you press **Ctrl+S**. With Auto-save enabled, switching notes or quitting also sets the title. **F2** sets a custom name. If the name already exists, RustyNotes adds a number.
- **New text files** start with **Ctrl+Shift+N**. Saving opens the Windows Save As dialog. Use **Ctrl+Shift+S** to write a UTF-8 copy of a document under a different name. Saving a recognized type directly in the library makes it an autosaved note.

Open accepts plain text with any extension or none, including source code, logs, CSV, JSON, XML and configuration files. Binary documents such as DOCX, PDF and images are unsupported.

When opening several files, RustyNotes displays the last one and lists the others by path. It reads a file on selection and releases its contents when you switch away from a saved document. The sidebar can read short previews and content search can read files in the background. Returning to a saved file picks up external edits and restores the cursor within the current editor session. The active file, pending edits and their original text still need memory. Very large active documents can take time to open.

RustyNotes detects UTF-8 with or without a BOM, UTF-16 LE/BE with a BOM and falls back to Windows-1252. Check the encoding in the status bar before editing older files. Normal saves retain the detected encoding. Mixed line endings are normalized to the first line ending on edit. New standalone files start with UTF-8 and CRLF.

## Writing and navigation

Hover over a toolbar control to see its action and keyboard shortcut. In a TXT file, a Markdown command such as **Ctrl+B** offers to convert the document and apply the formatting to your selection. **Enter** accepts and **Esc** cancels. A library note is renamed to `.md`. For an external TXT file, RustyNotes creates a Markdown copy next to the original. Existing files are never replaced during conversion. Untitled drafts switch format without requiring a filename.

Markdown styling applies to `.md`, `.markdown`, `.mdown`, `.mkd` and `.mdx`. Headings, emphasis, strong text, code spans, fenced code, lists and completed tasks are styled in place. Enter continues a list, and Enter on an empty marker exits it. Click the brackets of a task to toggle it. Other files use literal text, tabs and line breaks.

**Preferences → Editor** lets you toggle the slash menu, formatting toolbar, status bar and **Note previews**. Previews are on by default. Turn them off for a compact, title-only sidebar. **Simple mode** hides previews and extra controls and displays Markdown as plain text. Turn it off to restore your previous settings. Errors remain visible.

Use the three view buttons at the right of the Markdown toolbar to choose **Live**, **Source** or **Preview**. Set the default under **Preferences → Appearance → Markdown**. Live shows formatting as you type. Source exposes every delimiter. Preview is read-only.

Type `/` on a blank Markdown line to search for a block, then use the arrow keys and Enter. Esc keeps the literal slash and query. The heading button opens a choice of six levels and plain paragraph text.

In Live, click a table cell to edit it. Tab and Shift+Tab move between cells. Tab in the last cell adds a row. Use the **+** below or to the right of the table to expand it. The six-dot handle on the left opens a menu to insert or delete rows and columns, change column alignment, promote a row to the header or remove the table. Ctrl+Z undoes each change. Tables cannot be nested. Uneven tables stay editable as source.

Removing header formatting retains the original labels as data. Markdown requires a header row, so RustyNotes writes an empty one and hides it in Live and Preview. Other readers may show that blank row.

Click an inline link to edit its label and address. Tab switches fields, Enter or Esc leaves the link, and Ctrl+click opens a web address. Use Source for reference-style links.

In Preview, drag to select rendered text or press **Ctrl+A** to select all. **Ctrl+C** copies plain text, with tabs between table cells and line breaks between rows.

| Shortcut | Action |
| --- | --- |
| Win+Shift+N | Show or hide globally while running |
| Ctrl+K | Search commands |
| Ctrl+O, Ctrl+Shift+N | Open files, start a new text file |
| Ctrl+P | Find a note or open file by title or content |
| Ctrl+F, F3, Shift+F3 | Find in the current document, next match, previous match |
| Up / Down, Enter, Esc | Select, accept or dismiss search and commands |
| Ctrl+\ | Toggle sidebar |
| Ctrl+N, F2, Ctrl+D | New, rename, duplicate |
| Delete in the sidebar | Move the selected library note to local trash |
| Ctrl+Shift+D | Confirm moving the note to local trash |
| Ctrl+1 through Ctrl+6, Ctrl+0 | Choose a heading level or return to paragraph text |
| Ctrl+Shift+L | Toggle a bullet on the current line |
| Ctrl+B, Ctrl+I, Ctrl+Shift+C | Wrap text in bold, italic or a code fence |
| Ctrl+Shift+M | Toggle the read-only Markdown preview. Esc returns to editing. |
| Ctrl+L | Insert a link using the selection as its label or web address |
| Ctrl+Shift+T | Insert a two-column table. Selected lines become rows, split at the first tab. |
| Ctrl+Enter | Make or toggle a task |
| Ctrl+Z, Ctrl+Y | Undo and redo within the current note |
| Ctrl+S, Ctrl+Shift+S | Save, Save as |
| Ctrl+R | Reload the standalone file or the library from disk |
| Ctrl+Shift+P | Toggle always on top |
| Ctrl+, | Open Preferences |
| Esc | Dismiss a dialog or hide the window |
| Ctrl+W | Close a saved standalone file or hide the window while keeping the draft |
| Ctrl+Q | Quit RustyNotes |

## Storage and settings

Click the sliders beside Open or press **Ctrl+,** to open Preferences. Changes apply automatically and persist across launches. Changing folders leaves existing files in place. Pending drafts from the previous library stay open as standalone documents.

In **Shortcuts**, click a combination to record a replacement. Press **Esc** to cancel recording. The arrow at the right of each row restores its default. The global shortcut has a separate On/Off selector that remembers the combination. While recording, pressing the current global shortcut leaves the editor visible. The shortcut table above shows the defaults.

New installations store preferences in `%APPDATA%\RustyNotes\settings.toml`. Existing installations keep their previous profile when the new folder is absent. Saving in Preferences rewrites the TOML formatting and removes comments. Window bounds, sidebar, pin and last note are stored separately in `session.toml`.

```toml
notes_dir = "Notes"
default_extension = "txt"
markdown_view = "live"
hide_default_extension = true
hide_all_extensions = false
hotkey = "Win+Shift+N"
language = "auto"
theme = "auto"
mica = true
startup = false
minimize_to_tray_on_close = true
autosave = true
```

- A relative notes path resolves against the RustyNotes profile. An absolute path such as `'D:\Writing'` selects another directory. Changing this setting does not move your files.
- The global shortcut accepts Ctrl, Alt, Shift and Win plus a letter, digit, Space or F1–F24. Set `hotkey_enabled = false` to disable it. An unavailable shortcut produces a warning.
- Choose a language in **Preferences → General**. With `language = "auto"` (default), RustyNotes checks `look.json` for a language, then `--lang`, then the Windows display language. If none is supported, it uses English. An explicit choice overrides detection.
- Choose `auto`, `system`, `light`, `dark` or `black`. Auto follows the RustyFiles theme, palette, accent, interface font and text size while you write. Supported materials include Mica, Mica Alt, Acrylic, Solid and HyperGlass. Black is always opaque. Set `mica = false` to disable transparency and HyperGlass.
- Startup is opt-in. When enabled the program registers its current executable with `--resident` in the current user's Run key. Turning it off removes the entry for this installation immediately.
- Set `RUSTYNOTES_HOME` to isolate the entire profile for development. This also suppresses startup registration.

The library indexes common text types directly inside the notes folder, including Markdown, TXT, logs, CSV, configuration and source files. The full list is in `src/document.rs` in the source checkout. Unlisted types can still be opened explicitly as standalone files. Titles hide the extension of the default format unless you change this in **Preferences → General**. Rename and Save As show the actual filename. Unreadable notes are skipped with a warning. Subfolders are excluded. Use **Ctrl+R** after external edits.

At startup the library reads the active note and a limited set of small notes. Other sidebar previews load as they scroll into view. Search shows title matches first, then checks content in the background, including pending edits. A new search cancels the previous scan. Opening or searching a large file still requires decoding the whole file.

The disk worker coalesces library edits over 240 ms and syncs a temporary file in the destination folder before replacing a document. Switching notes and quitting wait for pending writes. A crash can lose changes still in memory. An interrupted write may leave a `.rustynotes-*.tmp` file in the same folder. Compare it with the document before recovering it.

If the on-disk bytes have changed, the app blocks the save. Use **Ctrl+Shift+S** to preserve your version under another name. Avoid simultaneous writers. Deleted library notes go to `.trash` in the notes folder. Move a file back, give it a unique name, then reload. Keep independent backups.

## Command line

```powershell
.\rustynotes.exe "C:\Work\todo.txt" ".\settings.json"
.\rustynotes.exe --open ".\logs\build.log"
.\rustynotes.exe --create "Shopping.txt"
.\rustynotes.exe --create "Project notes"
.\rustynotes.exe --open "Project notes"
.\rustynotes.exe --search "release"
.\rustynotes.exe --settings
.\rustynotes.exe --toggle
.\rustynotes.exe --resident
.\rustynotes.exe --quit
```

`--create` without a title chooses Untitled. Name collisions receive numeric suffixes. With a bare name, `--open` checks the library by filename and then stem before trying the caller's directory. Use a positional path to open a specific file directly. Search opens the filtered list. A second invocation forwards a request to the existing instance for that profile. Its exit status reports delivery, and file errors appear in the window. No HyperSearch protocol is assumed. The typed requests in `src/config.rs` and pure search functions in `src/search.rs` provide the extension points.

RustyFiles launch flags `--theme` and `--lang` are accepted. Translations live in `locales/*.json` (English, Brazilian Portuguese and Korean are included), with English fallback for missing keys or unsupported languages. `--quit-with PID` follows the lifetime of a host process. RustyNotes does not edit the host's settings, add-on manifest or file associations.

RustyNotes reads [the RustyFiles appearance file](https://github.com/gelenmedya/rustyfiles/blob/main/docs/addons.md) from `RUSTYFILES_LOOK` or the add-ons folder's `look.json`. It watches the folder for replacements and keeps the last valid palette if a file is incomplete. Older installations can still supply theme preferences from `settings.toml` at startup. Without a host preference, the launch theme or Windows appearance applies.

When RustyFiles selects HyperGlass, the official `rf-glass` library samples the desktop locally to draw the background. Acrylic stays in place until the first glass frame and returns if the graphics device fails. Hiding the window releases the effect. RustyNotes does not transmit notes, desktop images or telemetry.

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

For a local rebuild while RustyNotes is running, use `.\scripts\rebuild.ps1`. It builds a staged executable first, then requests a safe restart. The active profile's `restart.toml` stores open paths, edits to existing documents and full text for untitled drafts. A compressed copy of each distinct original is written once to `draft-bases/` and reused across checkpoints. Keep both together when backing up the profile. Recovery data is not encrypted. Save pending edits before downgrading to a build that cannot read these changes. If the original file changed or disappeared, the draft opens as an untitled document. Saving or discarding a draft removes its recovery text on the next successful snapshot.

If another application locks a previously loaded `restart.toml`, RustyNotes saves the latest session to `restart.pending.toml` in the same profile. This file takes priority at startup. The next successful save after the lock clears moves it back to `restart.toml`. Both files can contain private text while the lock lasts.

The optional smoke test needs an interactive desktop. It runs the release executable in a temporary profile, exercises single-instance commands and reports launch-to-file latency, working set and idle CPU time. These measurements include the test harness and vary by machine.

Run `./scripts/measure.ps1 -Notes 1000 -Runs 3` in PowerShell 7 to benchmark a release build with a tiny active note and 1,000 additional 33,024-byte text files. Use `-Executable` to compare a previous build. Each invocation creates a separate temporary profile with a solid theme. The script measures time until the window title reflects the active note, private bytes, working set and CPU time over three idle seconds with the editor visible and hidden. Disk caches affect startup times.

Use `./scripts/measure.ps1 -Notes 0 -Documents 4 -DeepTray -Runs 3` to measure a small active note and three external files. Add `-DocumentKiB 2048` to make each external file 2 MiB. The script starts in the tray, opens the documents, waits for deep sleep after hiding the editor and times a second activation. Use `-Tray` instead to also support older builds that stay in the same process. Private bytes, resident private pages and the full working set (including shared libraries) are different counters. GPU memory is reported when Windows exposes it.

For a comparison without interrupting your work, use `./scripts/measure-windows.ps1 -Baseline path\to\previous\rustynotes.exe`. The script uses a separate, inactive Windows desktop and temporary profiles. It measures the editor with a short note and a 4,096-line log, hides the editor and checks draft recovery. If Windows has no notification area there, the resident process shows the editor and the script skips tray counters.

### Tray memory

Quick toggles reuse the window. After about 1.2 seconds with the editor hidden and Preferences closed, RustyNotes releases the editor window and graphics session. After another 1.5 seconds it checkpoints the session and hands the tray to a fresh process running the same executable. The PID changes. The shortcut and tray menu remain available without keeping a renderer or a process per note. The Windows tray waits for messages without polling. Editor graphics libraries load on demand. The active document's undo history travels through a private pipe and is restored only if the path and text still match. Open search fields and the command palette can resume without writing the query to disk. Manual drafts remain separate from the original files.

An open dialog, an unfinished edit, an error, a large history or a host lifetime binding (`--quit-with`) can keep the editor process alive. If the checkpoint or handoff fails, the current process stays available. To release the tray too, use **Ctrl+Q** or **Quit**.

On entry to native tray standby, RustyNotes releases unused heap pages and asks Windows to trim its working set once. It repeats the request if you dismiss the tray menu without opening the editor. There is no periodic trim or memory cap. Windows can bring pages back on demand, so waking may take longer under memory pressure.

Run `./scripts/measure.ps1 -TrayOnly -Runs 3` to sample a single idle tray process with a temporary profile. The target is **500 KiB of private resident memory** (`PrivateWorkingSetKiB`) after settling. The total working set includes shared libraries. Private committed memory (`PrivateMiB`) includes pages outside the working set and can exceed this target.

### Open editor memory

RustyNotes uses a [project-local Direct3D 11 renderer](vendor/gpui_renderer_d3d11/README.md) with two swap-chain buffers, ordered 2D composition, smaller initial glyph textures and on-demand shader creation. This Cargo override applies only to builds rooted in this workspace. Other applications keep their own GPUI renderer.

The visible window keeps its text renderer and Direct3D surfaces. RustyNotes requests a one-time working set trim after the editor has been inactive for three seconds with no other window open. Switching back before that cancels the request. The active editor never runs a periodic memory trim.

Use `./scripts/measure-windows.ps1 -Extended -Baseline path\to\previous\rustynotes.exe` to compare four 4 MiB files, a return to a small note and frames during three edits. The script sends activation and deactivation messages to the test window on the isolated desktop, then checks cursor restoration and autosave. Switching times include the CLI process and title detection.

The package script checks the Windows version metadata and PE architecture, then compares the archived executable to the build. It creates `dist\rustynotes-0.1.4-x64.zip`, its SHA-256 file and `SHA256SUMS.txt`. Pass `-Repository owner/repository` to generate a draft catalog entry for the selected architecture. See [DESIGN.md](DESIGN.md) for the architecture and reference implementations.

## Translations

RustyNotes embeds every `*.json` file in `locales/` at compile time via `build.rs`, keeping the app a single portable executable with zero runtime parsing overhead. Any missing key automatically falls back to `locales/en.json`.

To add a new language, follow these steps.

1. Copy `locales/en.json` to `locales/<bcp47>.json` (for example, `locales/es-ES.json`).
2. Set `"_meta.name"` to the language's native display name (shown in **Preferences → General → Language**).
3. Translate the remaining values while preserving placeholders such as `{stem}`, `{key}`, `{spec}`, and `{error}`.
4. Run `cargo test --locked` to validate JSON syntax, keys, and placeholders.

The build discovers new language files automatically. Keep every catalog complete, including the English fallback.

## Publishing a release

The [Windows release workflow](.github/workflows/release.yml) follows the [RustyGroups release process](https://github.com/k1rkman/rustygroups/blob/main/.github/workflows/release.yml). A manual run builds downloadable artifacts only. Pushing a tag such as `v0.1.4` that matches `Cargo.toml` triggers publication after the x64 tests and both Windows builds succeed.

GitHub Actions verifies the size and SHA-256 of each ZIP and publishes the x64 and ARM64 archives, checksums, icon and combined `addons-entry.json` in a single release. Use that release's JSON for the RustyFiles catalog. Locally packaged ZIPs can have different hashes.

To update the RustyFiles listing, run `./scripts/prepare-rustyfiles-pr.ps1` in PowerShell 7 after the tagged workflow succeeds. It checks the workflow, uploader, downloads and catalog metadata, then writes a patch and PR draft under `target/rustyfiles-pr/v<version>`. The update preserves catalog translations and links to the screenshots in the release tag. Apply the patch to a clean RustyFiles checkout and follow the [catalog test instructions](https://github.com/gelenmedya/rustyfiles/blob/main/docs/addons.md#the-list-entry). Record actual results in the draft before submitting.

To review the wording before publication, package x64 with `-Repository nilcasane/rustynotes -OutputDirectory target/rustyfiles-pr/local`, then run the preparation script with `-Preview`. This local preview uses unpublished URLs and local hashes. Never submit it.

The Windows icon uses the two SVGs in `assets`. Run `cargo run --locked --example make_icon` after changing the artwork to regenerate the multi-size ICO and catalog PNG.

## License

MIT. See [LICENSE](LICENSE) and [icon credits](NOTICE.txt).

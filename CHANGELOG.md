# Changelog

## 0.1.4

- Use grayscale text antialiasing to reduce per-window GPU memory. Share clean document text, lay out long plain-text files in visible blocks and avoid a full diff for small edits on existing lines.
- Turn off **Preferences → General → Minimize to tray on close** to quit RustyNotes with the main window’s **X** or **Alt+F4**. The default still hides the editor in the tray.
- Defer loading graphics libraries until the editor opens. Hiding the last window releases graphics resources and normally returns to a lightweight tray process in about three seconds, including during search. Quick toggles reuse the editor.
- Open large libraries without reading every document. Sidebar previews load on demand, title matches appear first and a cancellable background search checks the content.
- Turn off **Preferences → Editor → Note previews** for a compact sidebar that shows only titles. Previews are on by default and the sidebar updates immediately.
- Reduce graphics memory while the editor is open. RustyNotes uses two display buffers, draws layers in order without a depth buffer, starts with smaller glyph textures and loads shaders on demand. These changes apply only to RustyNotes.
- Load saved documents on selection, keep their cursor positions during switching and release inactive text. Avoid a second full copy of Windows line endings and legacy encodings by verifying a digest of the original bytes before replacing a file. Pending drafts keep their originals.
- Skip redundant frames during autosave and selection. Release cold memory after the editor loses focus for three seconds.
- Release unused heap pages and request a one-time working set trim when entering native tray standby. Measure idle memory without opening the editor using `scripts/measure.ps1 -TrayOnly`.
- Choose English, Brazilian Portuguese or Korean in Preferences. Auto follows the host or Windows language when supported.
- Include six Windows screenshots in the RustyFiles catalog metadata without adding the gallery to the download.

## 0.1.3

### Editor

- Edit Markdown tables and links in Live view, switch to Source or select and copy text from Preview.
- Type `/` to insert a block or turn on Simple mode to write without menus and formatting controls.
- Resize the notes sidebar and choose which file extensions appear in titles.

### Preferences and Windows

- Open Preferences with **Ctrl+,**. Changes apply immediately, including the notes folder and startup settings.
- Use **Win+Shift+N** to show or hide RustyNotes by default. Customize shortcuts, restore individual defaults or disable the launcher.
- Install for your Windows account to use the Start menu, Open with and the `rustynotes` command.
- Use tray commands and quit even when the editor is hidden.

### Saving and recovery

- Turn off auto-save to keep library edits as recoverable drafts until you press **Ctrl+S**.
- Pending edits to existing files share a compressed copy of each original. RustyNotes verifies the recovered text before opening it and keeps a separate session file if another app locks the primary one.

**Before downgrading**, save pending edits. Older versions cannot read the new draft format.

## 0.1.2

- Suggest new note titles from the first line and keep the chosen name after saving.
- Restore pending drafts and open documents after quitting without prompting to save. Keep external files unchanged until explicitly saved.
- Offer Markdown conversion for TXT formatting shortcuts and preserve the selection.
- Hide TXT extensions in titles, mark pending edits in the sidebar and show keyboard shortcuts on hover.

## 0.1.1

- Follow RustyFiles palette, accent, font, text size and material changes live through `look.json`. Support HyperGlass with an Acrylic fallback.
- Mark the initial catalog entry as experimental and accept additional RustyFiles launch flags.
- Build and publish Windows x64 and ARM64 packages, checksums and a combined RustyFiles catalog entry from version tags in GitHub Actions.
- On launch, a newer RustyFiles add-on build takes over from the previous version in the same installation. Standalone copies in other folders stay separate.
- Preserve unsaved text during updates and removal, even when a save prompt is open. If a library save fails, recover the edits in an untitled document.
- Leave other installations' startup entries intact on removal.
- Mark unsaved manual edits in the title bar, keep sidebar selection steady and show the note name before deletion.
- Show the build version in Windows file properties and reject mismatched executables during packaging.

## 0.1.0

- New notes default to TXT. Select a library note in the sidebar and press Delete to move it to local trash.
- Added draft recovery across local rebuilds.
- Fixed Open and Save As starting a separate RustyFiles session when launched with test profile settings.
- Added plain text editing for files with any extension, multi-file Open, drag and drop, Explorer Open with, Save as and unsaved change prompts.
- Added in-document search, selectable TXT or Markdown defaults, encoding and line ending indicators, and support for UTF-8, BOM-marked UTF-16 and Windows-1252.
- Added a floating native Windows 11 editor with a resizable, pinnable window, optional sidebar, tray menu and configurable global shortcut.
- Added local Markdown notes, inline styling, list continuation, checklists, undo, redo and a searchable command palette.
- Added fuzzy title and content search, note duplication, rename and recoverable deletion.
- Added background autosave, atomic file replacement, external change detection and window restoration.
- Added TOML settings, optional Windows startup, RustyFiles appearance support, single-instance CLI commands and Windows ZIP packaging.

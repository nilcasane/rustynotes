# Changelog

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

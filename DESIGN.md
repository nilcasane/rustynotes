# RustyNotes 0.1 design and delivery plan

## Interaction

Start with a compact 650 × 455 resizable sheet. Use Windows 11 rounded corners, system shadow and tinted Mica, a thin draggable header and an uninterrupted writing column. The header groups sidebar and new note on the left, the current filename, then pin, command and hide controls. Keep the title editable by click or F2. Use Segoe UI, generous line height, muted Markdown punctuation, warm amber selection accents on charcoal or warm white, and monospace code. Keep the source visible while typing so cursor positions match the file. The bottom edge reports save state and a short keyboard hint. An optional contrasting rail shows a search field and compact two-line note previews. Ctrl+K opens a floating, shadowed command list with a short fade. Errors stay visible. Delete moves a focused sidebar note to local trash. The delete command asks for confirmation.

## Text files

The folder button, Explorer launch paths and file drops feed one queue. The worker opens each document by full path, checks for binary data and decodes the text before sending it to the editor. Only Markdown extensions enable formatting commands. The status bar shows the encoding and line endings. Ctrl+F searches the current document and Ctrl+P searches across documents.

The library scans common text extensions and autosaves. Standalone files require explicit saves to the original. The disk worker checkpoints drafts in the profile when editing, switching documents and quitting. A changed or missing source recovers as an untitled buffer. Only library notes can be renamed or moved to note trash. Markdown commands on TXT offer conversion before editing the selection.

## Boundaries and milestones

The primary models are RustyFiles, [HyperDownload](https://github.com/gelenmedya/hyperdownload/blob/89319da243303c15fd3ab90020651302dbe3fe18/.github/workflows/release.yml) and [inalterm](https://github.com/gelenmedya/inalterm/tree/c2170eeffac63d66f57649154456551d628f56e5/crates/inal-ui/src/look). Resolve the first frame from the host palette, with RustyNotes overrides. Use a single command dispatcher for buttons, keys and fuzzy results. [Notchi](https://github.com/NiAlCa/notchi/tree/6a3065471d1a6c818b33f103e981e0099074baef) informs the community lifecycle, isolated profile and checksum bundle. Keep startup opt-in and all writes outside RustyFiles.

1. Build on the [RustyFiles dependency revision](https://github.com/gelenmedya/rustyfiles/blob/9c607393640c4d2b1b9bb69d787d5ebfc01badec/Cargo.toml). Use only the required [rf-gpui](https://github.com/gelenmedya/rf-gpui/blob/53f1ec86814bedabd8a926401a0db8a3b95e85cd/FORK.md) crates directly, with D3D11 and native text.
2. Test the file store, editing operations, Markdown spans, search and launch requests independently. Use a single ordered disk worker, synced same-directory replacements and external-change checks inspired by [Tachyon](https://github.com/DailenG/tachyon/blob/bce5d1f1031e9cc235f18d9372ebc2690d6db42a/crates/tachyon-editor/src/disk.rs). Keep preferences separate from window state.
3. Connect the GPUI view and native input handler to the model. Route secondary launches, hotkeys and tray actions through events. Keep command parsing independent of any future search provider. Use the actual RustyFiles theme argument and read-only preference fallback.
4. Verify Windows interaction in an isolated profile, run format, lint and test gates, then build, measure and package locally. Match [RustyIsland's archive layout](https://github.com/CHEYCKIT/rustyisland/blob/f85190835bdb67042a57e0f5f9ae8e27650c7953/.github/workflows/release.yml) and [community catalog](https://github.com/gelenmedya/rustyfiles/blob/9c607393640c4d2b1b9bb69d787d5ebfc01badec/addons.json). No registration, publishing or shell changes during development.

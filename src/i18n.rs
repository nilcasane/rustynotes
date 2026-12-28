//! Lightweight localization for RustyNotes (English and Korean).
use serde::{Deserialize, Deserializer, Serialize};
use std::sync::atomic::{AtomicU8, Ordering};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Lang {
    #[default]
    En = 0,
    Ko = 1,
}

impl Lang {
    pub fn from_u8(value: u8) -> Self {
        match value {
            1 => Self::Ko,
            _ => Self::En,
        }
    }

    pub fn strings(self) -> &'static Strings {
        match self {
            Self::En => &EN,
            Self::Ko => &KO,
        }
    }
}

/// User-configurable language preference stored in `settings.toml`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    #[default]
    Auto,
    En,
    Ko,
}

impl Language {
    pub fn from_setting(raw: &str) -> Self {
        match parse_tag(raw) {
            ParsedTag::System => Self::Auto,
            ParsedTag::Lang(Lang::En) => Self::En,
            ParsedTag::Lang(Lang::Ko) => Self::Ko,
        }
    }

    pub fn explicit(self) -> Option<Lang> {
        match self {
            Self::Auto => None,
            Self::En => Some(Lang::En),
            Self::Ko => Some(Lang::Ko),
        }
    }
}

impl<'de> Deserialize<'de> for Language {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = String::deserialize(deserializer)?;
        Ok(Self::from_setting(&raw))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParsedTag {
    /// Empty or `"system"` / `"auto"` — defer to the next source or Windows UI language.
    System,
    /// Resolved language (unknown non-empty tags fall back to `Lang::En`).
    Lang(Lang),
}

pub fn parse_tag(raw: &str) -> ParsedTag {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return ParsedTag::System;
    }
    let lower = trimmed.to_ascii_lowercase();
    if matches!(lower.as_str(), "system" | "auto" | "default") {
        return ParsedTag::System;
    }
    if matches!(lower.as_str(), "korean" | "한국어" | "한글") {
        return ParsedTag::Lang(Lang::Ko);
    }
    if matches!(lower.as_str(), "english" | "영어") {
        return ParsedTag::Lang(Lang::En);
    }
    let primary = lower.split(['-', '_', '.', '@']).next().unwrap_or_default();
    match primary {
        "ko" | "kor" => ParsedTag::Lang(Lang::Ko),
        "en" | "eng" => ParsedTag::Lang(Lang::En),
        _ => ParsedTag::Lang(Lang::En),
    }
}

pub fn lang_from_win32_langid(langid: u16) -> Lang {
    if (langid & 0x3ff) == 0x12 {
        Lang::Ko
    } else {
        Lang::En
    }
}

pub fn system_lang() -> Lang {
    // SAFETY: GetUserDefaultUILanguage takes no pointers and returns the current user's LANGID.
    let langid = unsafe { windows_sys::Win32::Globalization::GetUserDefaultUILanguage() };
    lang_from_win32_langid(langid)
}

/// Resolve active language following RustyFiles priority:
/// app setting → `look.json` `language` → `--lang` CLI flag → Windows UI language → `Lang::En`.
pub fn resolve_with_system(
    app_setting: Language,
    look_lang: Option<&str>,
    cli_lang: Option<&str>,
    system: Lang,
) -> Lang {
    if let Some(lang) = app_setting.explicit() {
        return lang;
    }
    if let Some(tag) = look_lang
        && let ParsedTag::Lang(lang) = parse_tag(tag)
    {
        return lang;
    }
    if let Some(tag) = cli_lang
        && let ParsedTag::Lang(lang) = parse_tag(tag)
    {
        return lang;
    }
    system
}

pub fn resolve(app_setting: Language, look_lang: Option<&str>, cli_lang: Option<&str>) -> Lang {
    resolve_with_system(app_setting, look_lang, cli_lang, system_lang())
}

static CURRENT: AtomicU8 = AtomicU8::new(Lang::En as u8);

pub fn lang() -> Lang {
    Lang::from_u8(CURRENT.load(Ordering::Relaxed))
}

pub fn set_lang(next: Lang) {
    CURRENT.store(next as u8, Ordering::Relaxed);
}

pub fn strings() -> &'static Strings {
    lang().strings()
}

pub struct Strings {
    // CLI & startup
    pub help_body: &'static str,
    pub err_profile_not_running: &'static str,
    pub err_appdata_unavailable: &'static str,
    pub err_specify_notes_dir: &'static str,
    pub err_default_extension: &'static str,
    pub err_settings_changed_outside: &'static str,
    pub err_choose_notes_folder: &'static str,
    pub err_settings_changed_saving: &'static str,
    pub err_unknown_theme: &'static str,
    pub err_invalid_pid: &'static str,
    pub err_choose_one_command: &'static str,

    // Native / single instance / tray
    pub err_instance_starting: &'static str,
    pub err_other_profile_owns_window: &'static str,
    pub err_already_restarting: &'static str,
    pub err_verify_installation: &'static str,
    pub err_instance_reject_command: &'static str,
    pub err_confirm_shutdown: &'static str,
    pub tray_show: &'static str,
    pub tray_new_note: &'static str,
    pub tray_search_notes: &'static str,
    pub tray_settings: &'static str,
    pub tray_quit: &'static str,
    pub err_tray_unavailable: &'static str,
    pub err_invalid_shortcut: &'static str,

    // Document & storage errors
    pub err_binary_or_missing_bom: &'static str,
    pub err_not_plain_text: &'static str,
    pub err_incomplete_utf16: &'static str,
    pub err_invalid_utf16: &'static str,
    pub err_invalid_utf8: &'static str,
    pub err_outside_windows1252: &'static str,
    pub err_binary_or_unsupported: &'static str,
    pub err_invalid_filename: &'static str,
    pub err_valid_windows_filename: &'static str,
    pub err_extension_not_indexed: &'static str,
    pub err_markdown_exists: &'static str,
    pub err_too_many_duplicates: &'static str,
    pub err_select_regular_text: &'static str,
    pub err_file_changed_on_disk: &'static str,
    pub err_ambiguous_encoding: &'static str,
    pub err_save_as_external: &'static str,
    pub err_choose_filename_save_as: &'static str,
    pub err_markdown_copy_preserve: &'static str,
    pub err_external_no_trash: &'static str,

    // Recovery & restart
    pub err_previous_session_unavailable: &'static str,
    pub warn_recovered_untitled: &'static str,
    pub warn_restored_as_new: &'static str,
    pub err_damaged_draft: &'static str,

    // Editor runtime errors
    pub err_storage_worker_stopped: &'static str,
    pub err_draft_kept_reload: &'static str,
    pub err_save_or_discard_delete: &'static str,
    pub err_window_level: &'static str,
    pub err_markdown_already_open: &'static str,
    pub err_text_not_found: &'static str,
    pub prompt_open: &'static str,
    pub err_file_picker_closed: &'static str,
    pub err_choose_save_location: &'static str,
    pub err_file_already_open: &'static str,
    pub err_paste_table_outside: &'static str,
    pub err_shortcut_reserved: &'static str,
    pub err_shortcut_used_by_launcher: &'static str,

    // Markdown views
    pub view_live: &'static str,
    pub view_source: &'static str,
    pub view_preview: &'static str,

    // Commands
    pub cmd_new: &'static str,
    pub cmd_new_text: &'static str,
    pub cmd_open_file: &'static str,
    pub cmd_save: &'static str,
    pub cmd_save_as: &'static str,
    pub cmd_discard: &'static str,
    pub cmd_find: &'static str,
    pub cmd_close: &'static str,
    pub cmd_search: &'static str,
    pub cmd_rename: &'static str,
    pub cmd_duplicate: &'static str,
    pub cmd_sidebar: &'static str,
    pub cmd_pin: &'static str,
    pub cmd_check: &'static str,
    pub cmd_heading_1: &'static str,
    pub cmd_heading_2: &'static str,
    pub cmd_heading_3: &'static str,
    pub cmd_heading_4: &'static str,
    pub cmd_heading_5: &'static str,
    pub cmd_heading_6: &'static str,
    pub cmd_paragraph: &'static str,
    pub cmd_bullet: &'static str,
    pub cmd_bold: &'static str,
    pub cmd_italic: &'static str,
    pub cmd_code: &'static str,
    pub cmd_link: &'static str,
    pub cmd_table: &'static str,
    pub cmd_insert_row: &'static str,
    pub cmd_insert_column: &'static str,
    pub cmd_hide_header: &'static str,
    pub cmd_show_header: &'static str,
    pub cmd_promote_header: &'static str,
    pub cmd_align_left: &'static str,
    pub cmd_align_center: &'static str,
    pub cmd_align_right: &'static str,
    pub cmd_delete_row: &'static str,
    pub cmd_delete_column: &'static str,
    pub cmd_delete_table: &'static str,
    pub cmd_preview: &'static str,
    pub cmd_settings: &'static str,
    pub cmd_folder: &'static str,
    pub cmd_reload: &'static str,
    pub cmd_delete: &'static str,
    pub cmd_hide: &'static str,
    pub cmd_quit: &'static str,
    pub cmd_palette: &'static str,

    // Tooltips & action hints
    pub hint_headings: &'static str,
    pub hint_table_options: &'static str,
    pub hint_unpin_window: &'static str,
    pub hint_keep_on_top: &'static str,
    pub hint_hide_sidebar: &'static str,
    pub hint_show_sidebar: &'static str,
    pub hint_unsaved_changes: &'static str,
    pub hint_add_column: &'static str,
    pub hint_add_row: &'static str,
    pub hint_open: &'static str,

    // Placeholders & sidebar
    pub placeholder_start_writing: &'static str,
    pub placeholder_search_notes: &'static str,
    pub placeholder_filename: &'static str,
    pub placeholder_find_text: &'static str,
    pub placeholder_insert_block: &'static str,
    pub placeholder_heading_level: &'static str,
    pub placeholder_table_options: &'static str,
    pub placeholder_type_command: &'static str,
    pub no_matches: &'static str,
    pub no_saved_notes: &'static str,
    pub new_file: &'static str,
    pub empty_note: &'static str,
    pub nothing_to_preview: &'static str,

    // Dialogs & palette
    pub no_matching_commands: &'static str,
    pub no_matching_actions: &'static str,
    pub dialog_convert_title: &'static str,
    pub dialog_discard_title: &'static str,
    pub dialog_find_title: &'static str,
    pub dialog_delete_title: &'static str,
    pub dialog_rename_title: &'static str,
    pub dialog_convert_draft: &'static str,
    pub dialog_convert_new: &'static str,
    pub dialog_discard_body: &'static str,
    pub dialog_delete_body: &'static str,
    pub btn_cancel: &'static str,
    pub btn_confirm: &'static str,
    pub btn_delete: &'static str,
    pub btn_convert: &'static str,
    pub btn_discard: &'static str,
    pub btn_find_next: &'static str,
    pub btn_save: &'static str,

    // Context popup sections & labels
    pub popup_sec_basic_blocks: &'static str,
    pub popup_sec_lists_blocks: &'static str,
    pub popup_sec_inline: &'static str,
    pub popup_sec_table: &'static str,
    pub popup_sec_column_alignment: &'static str,
    pub popup_sec_remove: &'static str,
    pub popup_sec_text_style: &'static str,
    pub popup_text: &'static str,
    pub popup_bulleted_list: &'static str,
    pub popup_todo_list: &'static str,
    pub popup_table: &'static str,
    pub popup_link: &'static str,
    pub popup_insert_col_right: &'static str,
    pub popup_header_row: &'static str,
    pub popup_make_row_header: &'static str,
    pub popup_left: &'static str,
    pub popup_center: &'static str,
    pub popup_right: &'static str,

    // Status bar
    pub status_loading: &'static str,
    pub status_autosave_on: &'static str,
    pub status_saving: &'static str,
    pub status_unsaved: &'static str,
    pub status_new_file: &'static str,
    pub status_new_note: &'static str,
    pub status_saved: &'static str,
    pub status_commands: &'static str,

    // Preferences window
    pub preferences_title: &'static str,
    pub preferences_heading: &'static str,
    pub err_shortcut_modifiers: &'static str,
    pub err_global_shortcut_keys: &'static str,
    pub prompt_choose_folder: &'static str,
    pub err_open_folder_picker: &'static str,
    pub err_editor_unavailable: &'static str,
    pub err_switch_folders: &'static str,
    pub nav_general: &'static str,
    pub nav_appearance: &'static str,
    pub nav_shortcuts: &'static str,
    pub nav_editor: &'static str,
    pub pref_start_with_windows: &'static str,
    pub pref_language: &'static str,
    pub pref_language_auto: &'static str,
    pub pref_launcher_shortcut: &'static str,
    pub pref_show_or_hide: &'static str,
    pub pref_default_text_editor: &'static str,
    pub pref_choose_in_windows: &'static str,
    pub pref_group_notes: &'static str,
    pub pref_show_all_extensions: &'static str,
    pub pref_show_default_extension: &'static str,
    pub pref_default_format: &'static str,
    pub pref_plain_text: &'static str,
    pub pref_autosave_folder: &'static str,
    pub pref_autosave_external_hint: &'static str,
    pub pref_notes_folder: &'static str,
    pub pref_choose: &'static str,
    pub pref_group_color_theme: &'static str,
    pub theme_auto: &'static str,
    pub theme_system: &'static str,
    pub theme_light: &'static str,
    pub theme_dark: &'static str,
    pub theme_black: &'static str,
    pub theme_desc_auto: &'static str,
    pub theme_desc_system: &'static str,
    pub theme_desc_black: &'static str,
    pub theme_desc_fixed: &'static str,
    pub pref_default_view: &'static str,
    pub pref_source_simple_mode: &'static str,
    pub pref_group_window: &'static str,
    pub pref_transparency: &'static str,
    pub pref_backdrop_hint: &'static str,
    pub pref_simple_mode: &'static str,
    pub pref_simple_mode_hint: &'static str,
    pub pref_slash_commands: &'static str,
    pub pref_formatting_toolbar: &'static str,
    pub pref_status_bar: &'static str,
    pub pref_group_launcher: &'static str,
    pub pref_group_in_app: &'static str,
    pub pref_press_keys: &'static str,
    pub pref_set_shortcut: &'static str,
    pub pref_restore_default: &'static str,
}

pub static EN: Strings = Strings {
    help_body: concat!(
        "RustyNotes ",
        env!("CARGO_PKG_VERSION"),
        "\n\nrustynotes.exe [file ...]\n--create [filename]\n--open <title or path>\n--search <text>\n--lang <language>\n--settings\n--toggle\n--resident\n--quit"
    ),
    err_profile_not_running: "The requested RustyNotes profile is not running.",
    err_appdata_unavailable: "APPDATA is unavailable",
    err_specify_notes_dir: "Specify a notes_dir in settings.toml",
    err_default_extension: "default_extension must be md or txt",
    err_settings_changed_outside: "Settings changed outside RustyNotes. Reopen the app before saving.",
    err_choose_notes_folder: "Choose an available notes folder.",
    err_settings_changed_saving: "Settings changed while saving.",
    err_unknown_theme: "Unknown theme",
    err_invalid_pid: "Invalid process ID",
    err_choose_one_command: "Choose one command",

    err_instance_starting: "The running instance is still starting",
    err_other_profile_owns_window: "Another RustyNotes profile owns this window. Restart cancelled.",
    err_already_restarting: "RustyNotes is already restarting. Try again shortly.",
    err_verify_installation: "Could not verify the running installation.",
    err_instance_reject_command: "The running instance could not accept this command",
    err_confirm_shutdown: "RustyNotes could not confirm a clean shutdown. Check the previous window and try again.",
    tray_show: "Show RustyNotes",
    tray_new_note: "New note",
    tray_search_notes: "Search notes",
    tray_settings: "Settings",
    tray_quit: "Quit",
    err_tray_unavailable: "Tray unavailable. Run RustyNotes again to show it.",
    err_invalid_shortcut: "Invalid shortcut.",

    err_binary_or_missing_bom: "Binary data or missing UTF-16 BOM.",
    err_not_plain_text: "This file is not plain text.",
    err_incomplete_utf16: "Incomplete UTF-16 file.",
    err_invalid_utf16: "Invalid UTF-16 file.",
    err_invalid_utf8: "Invalid UTF-8 file.",
    err_outside_windows1252: "Character outside Windows-1252. Use Save as to create a UTF-8 file.",
    err_binary_or_unsupported: "Binary data or unsupported encoding. Open a plain text file.",
    err_invalid_filename: "Invalid filename",
    err_valid_windows_filename: "Choose a valid Windows filename (1–230 characters)",
    err_extension_not_indexed: "This extension isn't indexed in the library. Use Save as for a standalone file.",
    err_markdown_exists: "A Markdown file with that name already exists. Choose a different name first.",
    err_too_many_duplicates: "Too many duplicate names",
    err_select_regular_text: "Select a regular text file.",
    err_file_changed_on_disk: "File changed on disk. Save as a new file to keep your edits.",
    err_ambiguous_encoding: "Ambiguous encoding. Save as a UTF-8 copy instead.",
    err_save_as_external: "Use Save As for an external file.",
    err_choose_filename_save_as: "Choose a filename with Save As.",
    err_markdown_copy_preserve: "The Markdown copy could not preserve the text.",
    err_external_no_trash: "External files are never moved to note trash.",

    err_previous_session_unavailable: "Previous session unavailable. Save your changes before quitting.",
    warn_recovered_untitled: "The original changed or is unavailable. Recovered edits as an untitled document.",
    warn_restored_as_new: "Could not safely restore the original. Your edits opened as a new document.",
    err_damaged_draft: "Damaged draft. Recovery files have been preserved.",

    err_storage_worker_stopped: "Storage worker stopped. Copy your unsaved text before closing.",
    err_draft_kept_reload: "Draft kept. Save it or choose Discard draft before reloading.",
    err_save_or_discard_delete: "Save or discard this draft before deleting the note.",
    err_window_level: "Could not change window level",
    err_markdown_already_open: "That Markdown file is already open. Choose a different name first.",
    err_text_not_found: "Text not found",
    prompt_open: "Open",
    err_file_picker_closed: "The file picker closed unexpectedly.",
    err_choose_save_location: "Could not choose a save location.",
    err_file_already_open: "That file is already open. Choose a different name.",
    err_paste_table_outside: "Move outside the table to paste another table.",
    err_shortcut_reserved: "Reserved for editing or window controls.",
    err_shortcut_used_by_launcher: "Already used by the Launcher shortcut.",

    view_live: "Live",
    view_source: "Source",
    view_preview: "Preview",

    cmd_new: "New note",
    cmd_new_text: "New text file",
    cmd_open_file: "Open file…",
    cmd_save: "Save",
    cmd_save_as: "Save as…",
    cmd_discard: "Discard draft…",
    cmd_find: "Find in document",
    cmd_close: "Close file",
    cmd_search: "Find a note",
    cmd_rename: "Rename note",
    cmd_duplicate: "Duplicate to library",
    cmd_sidebar: "Toggle sidebar",
    cmd_pin: "Toggle always on top",
    cmd_check: "Toggle checklist",
    cmd_heading_1: "Heading 1",
    cmd_heading_2: "Heading 2",
    cmd_heading_3: "Heading 3",
    cmd_heading_4: "Heading 4",
    cmd_heading_5: "Heading 5",
    cmd_heading_6: "Heading 6",
    cmd_paragraph: "Paragraph",
    cmd_bullet: "Toggle bullet list",
    cmd_bold: "Bold",
    cmd_italic: "Italic",
    cmd_code: "Code block",
    cmd_link: "Insert link",
    cmd_table: "Insert table",
    cmd_insert_row: "Insert row below",
    cmd_insert_column: "Insert column to the right",
    cmd_hide_header: "Remove header formatting",
    cmd_show_header: "Use first row as header",
    cmd_promote_header: "Use selected row as header",
    cmd_align_left: "Align column left",
    cmd_align_center: "Center column",
    cmd_align_right: "Align column right",
    cmd_delete_row: "Delete row",
    cmd_delete_column: "Delete column",
    cmd_delete_table: "Delete table",
    cmd_preview: "Toggle Markdown preview",
    cmd_settings: "Preferences",
    cmd_folder: "Open notes folder",
    cmd_reload: "Reload notes from disk",
    cmd_delete: "Delete note",
    cmd_hide: "Hide window",
    cmd_quit: "Quit RustyNotes",
    cmd_palette: "Command palette",

    hint_headings: "Headings",
    hint_table_options: "Table options",
    hint_unpin_window: "Unpin window",
    hint_keep_on_top: "Keep on top",
    hint_hide_sidebar: "Hide sidebar",
    hint_show_sidebar: "Show sidebar",
    hint_unsaved_changes: "Unsaved changes",
    hint_add_column: "Add column",
    hint_add_row: "Add row",
    hint_open: "Open",

    placeholder_start_writing: "Start writing…",
    placeholder_search_notes: "Search notes",
    placeholder_filename: "Filename",
    placeholder_find_text: "Find text",
    placeholder_insert_block: "Insert a block…",
    placeholder_heading_level: "Heading level…",
    placeholder_table_options: "Table options…",
    placeholder_type_command: "Type a command…",
    no_matches: "No matches",
    no_saved_notes: "No saved notes",
    new_file: "New file",
    empty_note: "Empty note",
    nothing_to_preview: "Nothing to preview yet.",

    no_matching_commands: "No matching commands",
    no_matching_actions: "No matching actions",
    dialog_convert_title: "Convert to Markdown?",
    dialog_discard_title: "Discard this draft?",
    dialog_find_title: "Find in document",
    dialog_delete_title: "Move note to trash?",
    dialog_rename_title: "Name your note",
    dialog_convert_draft: "Switch this draft to Markdown and apply the formatting.",
    dialog_convert_new: "Create a Markdown note and apply the formatting.",
    dialog_discard_body: "Your unsaved changes will be lost.",
    dialog_delete_body: "You can recover the file from the .trash folder.",
    btn_cancel: "Cancel",
    btn_confirm: "Confirm",
    btn_delete: "Delete",
    btn_convert: "Convert",
    btn_discard: "Discard",
    btn_find_next: "Find next",
    btn_save: "Save",

    popup_sec_basic_blocks: "Basic blocks",
    popup_sec_lists_blocks: "Lists & blocks",
    popup_sec_inline: "Inline",
    popup_sec_table: "Table",
    popup_sec_column_alignment: "Column alignment",
    popup_sec_remove: "Remove",
    popup_sec_text_style: "Text style",
    popup_text: "Text",
    popup_bulleted_list: "Bulleted list",
    popup_todo_list: "To-do list",
    popup_table: "Table",
    popup_link: "Link",
    popup_insert_col_right: "Insert column right",
    popup_header_row: "Header row",
    popup_make_row_header: "Make this row the header",
    popup_left: "Left",
    popup_center: "Center",
    popup_right: "Right",

    status_loading: "Loading…",
    status_autosave_on: "Auto-save on",
    status_saving: "Saving…",
    status_unsaved: "Unsaved",
    status_new_file: "New file",
    status_new_note: "New note",
    status_saved: "Saved",
    status_commands: "Commands",

    preferences_title: "RustyNotes Preferences",
    preferences_heading: "Preferences",
    err_shortcut_modifiers: "Use Ctrl, Alt or Win with a key, or a function key.",
    err_global_shortcut_keys: "Use a modifier with a letter, digit, Space or F1–F24.",
    prompt_choose_folder: "Choose folder",
    err_open_folder_picker: "Could not open the folder picker.",
    err_editor_unavailable: "Editor unavailable.",
    err_switch_folders: "Could not switch folders. Check the current note.",
    nav_general: "General",
    nav_appearance: "Appearance",
    nav_shortcuts: "Shortcuts",
    nav_editor: "Editor",
    pref_start_with_windows: "Start with Windows",
    pref_language: "Language",
    pref_language_auto: "Auto",
    pref_launcher_shortcut: "Launcher shortcut",
    pref_show_or_hide: "Show or hide RustyNotes",
    pref_default_text_editor: "Default text editor",
    pref_choose_in_windows: "Choose in Windows…",
    pref_group_notes: "Notes",
    pref_show_all_extensions: "Show all file extensions",
    pref_show_default_extension: "Show default format extension",
    pref_default_format: "Default format",
    pref_plain_text: "Plain text",
    pref_autosave_folder: "Auto-save in Note folder",
    pref_autosave_external_hint: "Files outside this folder must be saved manually.",
    pref_notes_folder: "Notes folder",
    pref_choose: "Choose",
    pref_group_color_theme: "Color theme",
    theme_auto: "Auto",
    theme_system: "System",
    theme_light: "Light",
    theme_dark: "Dark",
    theme_black: "Black",
    theme_desc_auto: "Follow the RustyFiles theme and accent color.",
    theme_desc_system: "Match the light or dark mode of Windows.",
    theme_desc_black: "Use a solid black background.",
    theme_desc_fixed: "Keep this theme when Windows changes appearance.",
    pref_default_view: "Default view",
    pref_source_simple_mode: "Source · Simple mode",
    pref_group_window: "Window",
    pref_transparency: "Transparency",
    pref_backdrop_hint: "Backdrop effects depend on the theme and Windows settings.",
    pref_simple_mode: "Simple mode",
    pref_simple_mode_hint: "Edit Markdown as plain text and hide extra controls.",
    pref_slash_commands: "Open block menu with /",
    pref_formatting_toolbar: "Formatting toolbar",
    pref_status_bar: "Status bar",
    pref_group_launcher: "Launcher",
    pref_group_in_app: "In RustyNotes",
    pref_press_keys: "Press keys…",
    pref_set_shortcut: "Set shortcut",
    pref_restore_default: "Restore default",
};

pub static KO: Strings = Strings {
    help_body: concat!(
        "RustyNotes ",
        env!("CARGO_PKG_VERSION"),
        "\n\nrustynotes.exe [파일 ...]\n--create [파일 이름]\n--open <제목 또는 경로>\n--search <검색어>\n--lang <언어>\n--settings\n--toggle\n--resident\n--quit"
    ),
    err_profile_not_running: "요청한 RustyNotes 프로필이 실행 중이 아닙니다.",
    err_appdata_unavailable: "APPDATA 경로를 사용할 수 없습니다.",
    err_specify_notes_dir: "settings.toml에 notes_dir를 지정하세요.",
    err_default_extension: "default_extension은 md 또는 txt여야 합니다.",
    err_settings_changed_outside: "RustyNotes 외부에서 설정이 변경되었습니다. 저장하기 전에 앱을 다시 여세요.",
    err_choose_notes_folder: "사용 가능한 노트 폴더를 선택하세요.",
    err_settings_changed_saving: "저장하는 동안 설정이 변경되었습니다.",
    err_unknown_theme: "알 수 없는 테마입니다.",
    err_invalid_pid: "올바르지 않은 프로세스 ID입니다.",
    err_choose_one_command: "명령은 하나만 지정하세요.",

    err_instance_starting: "실행 중인 인스턴스가 아직 시작 중입니다.",
    err_other_profile_owns_window: "다른 RustyNotes 프로필이 이 창을 사용 중입니다. 다시 시작이 취소되었습니다.",
    err_already_restarting: "RustyNotes가 이미 다시 시작 중입니다. 잠시 후 다시 시도하세요.",
    err_verify_installation: "실행 중인 설치 정보를 확인할 수 없습니다.",
    err_instance_reject_command: "실행 중인 인스턴스가 이 명령을 처리할 수 없습니다.",
    err_confirm_shutdown: "RustyNotes의 정상 종료를 확인할 수 없습니다. 이전 창을 확인한 후 다시 시도하세요.",
    tray_show: "RustyNotes 표시",
    tray_new_note: "새 노트",
    tray_search_notes: "노트 검색",
    tray_settings: "설정",
    tray_quit: "종료",
    err_tray_unavailable: "시스템 트레이를 사용할 수 없습니다. 창을 표시하려면 RustyNotes를 다시 실행하세요.",
    err_invalid_shortcut: "올바르지 않은 단축키입니다.",

    err_binary_or_missing_bom: "바이너리 데이터이거나 UTF-16 BOM이 누락되었습니다.",
    err_not_plain_text: "이 파일은 일반 텍스트가 아닙니다.",
    err_incomplete_utf16: "UTF-16 파일이 불완전합니다.",
    err_invalid_utf16: "올바르지 않은 UTF-16 파일입니다.",
    err_invalid_utf8: "올바르지 않은 UTF-8 파일입니다.",
    err_outside_windows1252: "Windows-1252 범위를 벗어난 문자가 있습니다. '다른 이름으로 저장'을 사용해 UTF-8 파일로 저장하세요.",
    err_binary_or_unsupported: "바이너리 데이터이거나 지원하지 않는 인코딩입니다. 일반 텍스트 파일을 여세요.",
    err_invalid_filename: "올바르지 않은 파일 이름입니다.",
    err_valid_windows_filename: "올바른 Windows 파일 이름(1–230자)을 입력하세요.",
    err_extension_not_indexed: "이 확장자는 라이브러리에 색인되지 않습니다. 독립 파일로 저장하려면 '다른 이름으로 저장'을 사용하세요.",
    err_markdown_exists: "같은 이름의 Markdown 파일이 이미 있습니다. 먼저 다른 이름을 지정하세요.",
    err_too_many_duplicates: "중복된 이름이 너무 많습니다.",
    err_select_regular_text: "일반 텍스트 파일을 선택하세요.",
    err_file_changed_on_disk: "디스크에서 파일이 변경되었습니다. 편집 내용을 유지하려면 새 파일로 저장하세요.",
    err_ambiguous_encoding: "인코딩이 모호합니다. 대신 UTF-8 사본으로 저장하세요.",
    err_save_as_external: "외부 파일에는 '다른 이름으로 저장'을 사용하세요.",
    err_choose_filename_save_as: "'다른 이름으로 저장'으로 파일 이름을 지정하세요.",
    err_markdown_copy_preserve: "Markdown 사본에 텍스트를 그대로 보존할 수 없습니다.",
    err_external_no_trash: "외부 파일은 노트 휴지통으로 이동되지 않습니다.",

    err_previous_session_unavailable: "이전 세션을 사용할 수 없습니다. 종료하기 전에 변경 내용을 저장하세요.",
    warn_recovered_untitled: "원본 파일이 변경되었거나 사용할 수 없습니다. 편집 내용을 제목 없는 문서로 복구했습니다.",
    warn_restored_as_new: "원본을 안전하게 복원할 수 없습니다. 편집 내용을 새 문서로 열었습니다.",
    err_damaged_draft: "임시 저장본이 손상되었습니다. 복구 파일은 그대로 보존되었습니다.",

    err_storage_worker_stopped: "저장 작업이 중지되었습니다. 닫기 전에 저장되지 않은 텍스트를 복사하세요.",
    err_draft_kept_reload: "임시 저장본이 유지되었습니다. 다시 불러오기 전에 저장하거나 '임시 저장본 버리기'를 선택하세요.",
    err_save_or_discard_delete: "노트를 삭제하기 전에 이 임시 저장본을 저장하거나 버리세요.",
    err_window_level: "창 고정 상태를 변경할 수 없습니다.",
    err_markdown_already_open: "해당 Markdown 파일이 이미 열려 있습니다. 먼저 다른 이름을 지정하세요.",
    err_text_not_found: "텍스트를 찾을 수 없습니다.",
    prompt_open: "열기",
    err_file_picker_closed: "파일 선택 창이 예기치 않게 닫혔습니다.",
    err_choose_save_location: "저장 위치를 선택할 수 없습니다.",
    err_file_already_open: "해당 파일이 이미 열려 있습니다. 다른 이름을 지정하세요.",
    err_paste_table_outside: "다른 표를 붙여넣으려면 표 바깥으로 이동하세요.",
    err_shortcut_reserved: "편집 또는 창 제어용으로 예약된 단축키입니다.",
    err_shortcut_used_by_launcher: "실행기 단축키에서 이미 사용 중입니다.",

    view_live: "라이브",
    view_source: "원본",
    view_preview: "미리 보기",

    cmd_new: "새 노트",
    cmd_new_text: "새 텍스트 파일",
    cmd_open_file: "파일 열기…",
    cmd_save: "저장",
    cmd_save_as: "다른 이름으로 저장…",
    cmd_discard: "임시 저장본 버리기…",
    cmd_find: "문서에서 찾기",
    cmd_close: "파일 닫기",
    cmd_search: "노트 찾기",
    cmd_rename: "노트 이름 바꾸기",
    cmd_duplicate: "라이브러리에 복제",
    cmd_sidebar: "사이드바 전환",
    cmd_pin: "항상 위 전환",
    cmd_check: "체크리스트 전환",
    cmd_heading_1: "제목 1",
    cmd_heading_2: "제목 2",
    cmd_heading_3: "제목 3",
    cmd_heading_4: "제목 4",
    cmd_heading_5: "제목 5",
    cmd_heading_6: "제목 6",
    cmd_paragraph: "본문",
    cmd_bullet: "글머리 기호 목록 전환",
    cmd_bold: "굵게",
    cmd_italic: "기울임꼴",
    cmd_code: "코드 블록",
    cmd_link: "링크 삽입",
    cmd_table: "표 삽입",
    cmd_insert_row: "아래에 행 삽입",
    cmd_insert_column: "오른쪽에 열 삽입",
    cmd_hide_header: "머리글 서식 제거",
    cmd_show_header: "첫 번째 행을 머리글로 사용",
    cmd_promote_header: "선택한 행을 머리글로 사용",
    cmd_align_left: "열 왼쪽 맞춤",
    cmd_align_center: "열 가운데 맞춤",
    cmd_align_right: "열 오른쪽 맞춤",
    cmd_delete_row: "행 삭제",
    cmd_delete_column: "열 삭제",
    cmd_delete_table: "표 삭제",
    cmd_preview: "Markdown 미리 보기 전환",
    cmd_settings: "환경설정",
    cmd_folder: "노트 폴더 열기",
    cmd_reload: "디스크에서 노트 다시 불러오기",
    cmd_delete: "노트 삭제",
    cmd_hide: "창 숨기기",
    cmd_quit: "RustyNotes 종료",
    cmd_palette: "명령 팔레트",

    hint_headings: "제목",
    hint_table_options: "표 옵션",
    hint_unpin_window: "창 고정 해제",
    hint_keep_on_top: "항상 위 고정",
    hint_hide_sidebar: "사이드바 숨기기",
    hint_show_sidebar: "사이드바 표시",
    hint_unsaved_changes: "저장되지 않은 변경 내용",
    hint_add_column: "열 추가",
    hint_add_row: "행 추가",
    hint_open: "열기",

    placeholder_start_writing: "작성을 시작하세요…",
    placeholder_search_notes: "노트 검색",
    placeholder_filename: "파일 이름",
    placeholder_find_text: "찾을 텍스트",
    placeholder_insert_block: "블록 삽입…",
    placeholder_heading_level: "제목 수준…",
    placeholder_table_options: "표 옵션…",
    placeholder_type_command: "명령 입력…",
    no_matches: "일치하는 항목 없음",
    no_saved_notes: "저장된 노트 없음",
    new_file: "새 파일",
    empty_note: "빈 노트",
    nothing_to_preview: "아직 미리 볼 내용이 없습니다.",

    no_matching_commands: "일치하는 명령 없음",
    no_matching_actions: "일치하는 동작 없음",
    dialog_convert_title: "Markdown으로 변환할까요?",
    dialog_discard_title: "이 임시 저장본을 버릴까요?",
    dialog_find_title: "문서에서 찾기",
    dialog_delete_title: "노트를 휴지통으로 이동할까요?",
    dialog_rename_title: "노트 이름 지정",
    dialog_convert_draft: "이 임시 저장본을 Markdown으로 전환하고 서식을 적용합니다.",
    dialog_convert_new: "Markdown 노트를 만들고 서식을 적용합니다.",
    dialog_discard_body: "저장되지 않은 변경 내용이 사라집니다.",
    dialog_delete_body: ".trash 폴더에서 파일을 복구할 수 있습니다.",
    btn_cancel: "취소",
    btn_confirm: "확인",
    btn_delete: "삭제",
    btn_convert: "변환",
    btn_discard: "버리기",
    btn_find_next: "다음 찾기",
    btn_save: "저장",

    popup_sec_basic_blocks: "기본 블록",
    popup_sec_lists_blocks: "목록 및 블록",
    popup_sec_inline: "인라인",
    popup_sec_table: "표",
    popup_sec_column_alignment: "열 맞춤",
    popup_sec_remove: "제거",
    popup_sec_text_style: "텍스트 스타일",
    popup_text: "텍스트",
    popup_bulleted_list: "글머리 기호 목록",
    popup_todo_list: "할 일 목록",
    popup_table: "표",
    popup_link: "링크",
    popup_insert_col_right: "오른쪽에 열 삽입",
    popup_header_row: "머리글 행",
    popup_make_row_header: "이 행을 머리글로 지정",
    popup_left: "왼쪽",
    popup_center: "가운데",
    popup_right: "오른쪽",

    status_loading: "불러오는 중…",
    status_autosave_on: "자동 저장 켜짐",
    status_saving: "저장 중…",
    status_unsaved: "저장 안 됨",
    status_new_file: "새 파일",
    status_new_note: "새 노트",
    status_saved: "저장됨",
    status_commands: "명령",

    preferences_title: "RustyNotes 환경설정",
    preferences_heading: "환경설정",
    err_shortcut_modifiers: "Ctrl, Alt 또는 Win 키와 다른 키를 함께 누르거나 기능 키를 사용하세요.",
    err_global_shortcut_keys: "보조 키와 문자, 숫자, Space 또는 F1–F24를 함께 사용하세요.",
    prompt_choose_folder: "폴더 선택",
    err_open_folder_picker: "폴더 선택 창을 열 수 없습니다.",
    err_editor_unavailable: "편집기를 사용할 수 없습니다.",
    err_switch_folders: "폴더를 전환할 수 없습니다. 현재 노트를 확인하세요.",
    nav_general: "일반",
    nav_appearance: "모양",
    nav_shortcuts: "단축키",
    nav_editor: "편집기",
    pref_start_with_windows: "Windows 시작 시 실행",
    pref_language: "언어",
    pref_language_auto: "자동",
    pref_launcher_shortcut: "실행기 단축키",
    pref_show_or_hide: "RustyNotes 표시 또는 숨기기",
    pref_default_text_editor: "기본 텍스트 편집기",
    pref_choose_in_windows: "Windows에서 선택…",
    pref_group_notes: "노트",
    pref_show_all_extensions: "모든 파일 확장자 표시",
    pref_show_default_extension: "기본 형식 확장자 표시",
    pref_default_format: "기본 형식",
    pref_plain_text: "일반 텍스트",
    pref_autosave_folder: "노트 폴더에서 자동 저장",
    pref_autosave_external_hint: "이 폴더 외부의 파일은 수동으로 저장해야 합니다.",
    pref_notes_folder: "노트 폴더",
    pref_choose: "선택",
    pref_group_color_theme: "색상 테마",
    theme_auto: "자동",
    theme_system: "시스템",
    theme_light: "라이트",
    theme_dark: "다크",
    theme_black: "블랙",
    theme_desc_auto: "RustyFiles 테마와 강조 색상을 따릅니다.",
    theme_desc_system: "Windows의 라이트 또는 다크 모드에 맞춥니다.",
    theme_desc_black: "단색 검은색 배경을 사용합니다.",
    theme_desc_fixed: "Windows 모양이 바뀌어도 이 테마를 유지합니다.",
    pref_default_view: "기본 보기",
    pref_source_simple_mode: "원본 · 단순 모드",
    pref_group_window: "창",
    pref_transparency: "투명 효과",
    pref_backdrop_hint: "배경 효과는 테마와 Windows 설정에 따라 달라집니다.",
    pref_simple_mode: "단순 모드",
    pref_simple_mode_hint: "Markdown을 일반 텍스트로 편집하고 추가 컨트롤을 숨깁니다.",
    pref_slash_commands: "/로 블록 메뉴 열기",
    pref_formatting_toolbar: "서식 도구 모음",
    pref_status_bar: "상태 표시줄",
    pref_group_launcher: "실행기",
    pref_group_in_app: "RustyNotes 앱 내",
    pref_press_keys: "키를 누르세요…",
    pref_set_shortcut: "단축키 설정",
    pref_restore_default: "기본값 복원",
};

// Formatted / interpolated messages
pub fn fmt_open_failed(err: impl std::fmt::Display) -> String {
    match lang() {
        Lang::En => format!("Could not open RustyNotes: {err}"),
        Lang::Ko => format!("RustyNotes를 열 수 없습니다: {err}"),
    }
}

pub fn fmt_arg_needs_value(arg: &str) -> String {
    match lang() {
        Lang::En => format!("{arg} needs a value"),
        Lang::Ko => format!("{arg} 옵션에 값이 필요합니다."),
    }
}

pub fn fmt_windows_startup(err: impl std::fmt::Display) -> String {
    match lang() {
        Lang::En => format!("Could not change Windows startup: {err}"),
        Lang::Ko => format!("Windows 시작 프로그램 설정을 변경할 수 없습니다: {err}"),
    }
}

pub fn fmt_hotkey_unavailable(spec: &str) -> String {
    match lang() {
        Lang::En => format!("Hotkey {spec} unavailable. Open Preferences (Ctrl+,)."),
        Lang::Ko => format!("단축키 {spec}을(를) 사용할 수 없습니다. 환경설정(Ctrl+,)을 여세요."),
    }
}

pub fn fmt_shortcut_unavailable(spec: &str) -> String {
    match lang() {
        Lang::En => format!("{spec} is unavailable. Try another shortcut."),
        Lang::Ko => format!("{spec}은(는) 사용할 수 없습니다. 다른 단축키를 사용하세요."),
    }
}

pub fn fmt_skipped_files(count: usize) -> String {
    match lang() {
        Lang::En => format!("Skipped {count} unreadable or unsupported files"),
        Lang::Ko => format!("읽을 수 없거나 지원하지 않는 파일 {count}개를 건너뛰었습니다."),
    }
}

pub fn fmt_save_for_restart(err: impl std::fmt::Display) -> String {
    match lang() {
        Lang::En => format!("Could not save your work for restart: {err}"),
        Lang::Ko => format!("다시 시작을 위해 작업 내용을 저장할 수 없습니다: {err}"),
    }
}

pub fn fmt_preserve_drafts(err: impl std::fmt::Display) -> String {
    match lang() {
        Lang::En => format!("Could not preserve drafts: {err}"),
        Lang::Ko => format!("임시 저장본을 보존할 수 없습니다: {err}"),
    }
}

pub fn fmt_could_not_read(file: &str, err: impl std::fmt::Display) -> String {
    match lang() {
        Lang::En => format!("Could not read {file}: {err}"),
        Lang::Ko => format!("{file}을(를) 읽을 수 없습니다: {err}"),
    }
}

pub fn fmt_could_not_preserve(file: &str, err: impl std::fmt::Display) -> String {
    match lang() {
        Lang::En => format!("Could not preserve {file}: {err}"),
        Lang::Ko => format!("{file}을(를) 보존할 수 없습니다: {err}"),
    }
}

pub fn fmt_unreadable_session(backup: &str) -> String {
    match lang() {
        Lang::En => format!("Unreadable session preserved in {backup}"),
        Lang::Ko => format!("읽을 수 없는 세션을 {backup}에 보관했습니다."),
    }
}

pub fn fmt_cannot_recover(file: &str, err: impl std::fmt::Display) -> String {
    match lang() {
        Lang::En => format!("Cannot recover {file}: {err}"),
        Lang::Ko => format!("{file}을(를) 복구할 수 없습니다: {err}"),
    }
}

pub fn fmt_could_not_reopen(path: impl std::fmt::Display, err: impl std::fmt::Display) -> String {
    match lang() {
        Lang::En => format!("Could not reopen {path}: {err}"),
        Lang::Ko => format!("{path}을(를) 다시 열 수 없습니다: {err}"),
    }
}

pub fn fmt_already_used_by(label: &str) -> String {
    match lang() {
        Lang::En => format!("Already used by {label}."),
        Lang::Ko => format!("'{label}'에서 이미 사용 중입니다."),
    }
}

pub fn fmt_convert_external(stem: &str) -> String {
    match lang() {
        Lang::En => format!(
            "Create {stem}.md with your edits and formatting. The original file stays unchanged."
        ),
        Lang::Ko => format!(
            "편집 내용과 서식을 담아 {stem}.md 파일을 만듭니다. 원본 파일은 변경되지 않습니다."
        ),
    }
}

pub fn fmt_convert_rename(stem: &str) -> String {
    match lang() {
        Lang::En => format!("Rename this note to {stem}.md and apply the formatting."),
        Lang::Ko => format!("이 노트의 이름을 {stem}.md로 바꾸고 서식을 적용합니다."),
    }
}

pub fn fmt_keep_drafts_until(key: &str) -> String {
    match lang() {
        Lang::En => format!("Keep drafts until you save with {key}."),
        Lang::Ko => format!("{key} 단축키로 저장할 때까지 임시 저장본을 유지합니다."),
    }
}

pub fn markdown_view_label(view: crate::config::MarkdownView) -> &'static str {
    let t = strings();
    match view {
        crate::config::MarkdownView::Live => t.view_live,
        crate::config::MarkdownView::Source => t.view_source,
        crate::config::MarkdownView::Preview => t.view_preview,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_korean_english_system_and_unknown_tags() {
        for tag in [
            "ko",
            "KO",
            "ko-KR",
            "ko_KR",
            "ko-Kore-KR",
            "ko_KR.UTF-8",
            "kor",
            "korean",
            "Korean",
            "한국어",
            "한글",
            "  ko-KR  ",
        ] {
            assert_eq!(parse_tag(tag), ParsedTag::Lang(Lang::Ko), "{tag}");
        }
        for tag in ["", "   ", "system", "SYSTEM", "auto", "Auto", "default"] {
            assert_eq!(parse_tag(tag), ParsedTag::System, "{tag}");
        }
        for tag in [
            "en", "en-US", "en_GB", "english", "영어", "fr", "ja-JP", "zz",
        ] {
            assert_eq!(parse_tag(tag), ParsedTag::Lang(Lang::En), "{tag}");
        }
    }

    #[test]
    fn win32_langid_detects_korean_primary_language() {
        assert_eq!(lang_from_win32_langid(0x0412), Lang::Ko);
        assert_eq!(lang_from_win32_langid(0x0012), Lang::Ko);
        assert_eq!(lang_from_win32_langid(0x0409), Lang::En);
        assert_eq!(lang_from_win32_langid(0x0411), Lang::En);
        assert_eq!(lang_from_win32_langid(0x0000), Lang::En);
    }

    #[test]
    fn resolution_priority_matches_rustyfiles_standard() {
        // 1. App setting wins over look.json, --lang, and system
        assert_eq!(
            resolve_with_system(Language::En, Some("ko-KR"), Some("ko"), Lang::Ko),
            Lang::En
        );
        assert_eq!(
            resolve_with_system(Language::Ko, Some("en-US"), Some("en"), Lang::En),
            Lang::Ko
        );
        // 2. look.json wins over --lang and system
        assert_eq!(
            resolve_with_system(Language::Auto, Some("ko-KR"), Some("en"), Lang::En),
            Lang::Ko
        );
        assert_eq!(
            resolve_with_system(Language::Auto, Some("en"), Some("ko"), Lang::Ko),
            Lang::En
        );
        // 3. --lang wins when look.json is absent or "system"
        assert_eq!(
            resolve_with_system(Language::Auto, None, Some("ko"), Lang::En),
            Lang::Ko
        );
        assert_eq!(
            resolve_with_system(Language::Auto, Some("system"), Some("ko"), Lang::En),
            Lang::Ko
        );
        // 4. Windows system language fallback when all are Auto / system / None
        assert_eq!(
            resolve_with_system(Language::Auto, Some("system"), Some(""), Lang::Ko),
            Lang::Ko
        );
        assert_eq!(
            resolve_with_system(Language::Auto, None, None, Lang::En),
            Lang::En
        );
        // 5. Unknown language code falls back to English even on Korean Windows
        assert_eq!(
            resolve_with_system(Language::Auto, Some("ja-JP"), None, Lang::Ko),
            Lang::En
        );
        assert_eq!(
            resolve_with_system(Language::Auto, None, Some("de-DE"), Lang::Ko),
            Lang::En
        );
    }

    #[test]
    fn language_setting_deserializes_variants() {
        #[derive(Deserialize)]
        struct Boxed {
            language: Language,
        }
        assert_eq!(
            toml::from_str::<Boxed>("language = 'auto'")
                .unwrap()
                .language,
            Language::Auto
        );
        assert_eq!(
            toml::from_str::<Boxed>("language = 'system'")
                .unwrap()
                .language,
            Language::Auto
        );
        assert_eq!(
            toml::from_str::<Boxed>("language = 'ko-KR'")
                .unwrap()
                .language,
            Language::Ko
        );
        assert_eq!(
            toml::from_str::<Boxed>("language = 'en'").unwrap().language,
            Language::En
        );
        assert_eq!(
            toml::from_str::<Boxed>("language = 'fr'").unwrap().language,
            Language::En
        );
    }

    #[test]
    fn all_translations_are_non_empty_and_localized() {
        fn all_fields(s: &Strings) -> Vec<(&'static str, &'static str)> {
            let Strings {
                help_body,
                err_profile_not_running,
                err_appdata_unavailable,
                err_specify_notes_dir,
                err_default_extension,
                err_settings_changed_outside,
                err_choose_notes_folder,
                err_settings_changed_saving,
                err_unknown_theme,
                err_invalid_pid,
                err_choose_one_command,
                err_instance_starting,
                err_other_profile_owns_window,
                err_already_restarting,
                err_verify_installation,
                err_instance_reject_command,
                err_confirm_shutdown,
                tray_show,
                tray_new_note,
                tray_search_notes,
                tray_settings,
                tray_quit,
                err_tray_unavailable,
                err_invalid_shortcut,
                err_binary_or_missing_bom,
                err_not_plain_text,
                err_incomplete_utf16,
                err_invalid_utf16,
                err_invalid_utf8,
                err_outside_windows1252,
                err_binary_or_unsupported,
                err_invalid_filename,
                err_valid_windows_filename,
                err_extension_not_indexed,
                err_markdown_exists,
                err_too_many_duplicates,
                err_select_regular_text,
                err_file_changed_on_disk,
                err_ambiguous_encoding,
                err_save_as_external,
                err_choose_filename_save_as,
                err_markdown_copy_preserve,
                err_external_no_trash,
                err_previous_session_unavailable,
                warn_recovered_untitled,
                warn_restored_as_new,
                err_damaged_draft,
                err_storage_worker_stopped,
                err_draft_kept_reload,
                err_save_or_discard_delete,
                err_window_level,
                err_markdown_already_open,
                err_text_not_found,
                prompt_open,
                err_file_picker_closed,
                err_choose_save_location,
                err_file_already_open,
                err_paste_table_outside,
                err_shortcut_reserved,
                err_shortcut_used_by_launcher,
                view_live,
                view_source,
                view_preview,
                cmd_new,
                cmd_new_text,
                cmd_open_file,
                cmd_save,
                cmd_save_as,
                cmd_discard,
                cmd_find,
                cmd_close,
                cmd_search,
                cmd_rename,
                cmd_duplicate,
                cmd_sidebar,
                cmd_pin,
                cmd_check,
                cmd_heading_1,
                cmd_heading_2,
                cmd_heading_3,
                cmd_heading_4,
                cmd_heading_5,
                cmd_heading_6,
                cmd_paragraph,
                cmd_bullet,
                cmd_bold,
                cmd_italic,
                cmd_code,
                cmd_link,
                cmd_table,
                cmd_insert_row,
                cmd_insert_column,
                cmd_hide_header,
                cmd_show_header,
                cmd_promote_header,
                cmd_align_left,
                cmd_align_center,
                cmd_align_right,
                cmd_delete_row,
                cmd_delete_column,
                cmd_delete_table,
                cmd_preview,
                cmd_settings,
                cmd_folder,
                cmd_reload,
                cmd_delete,
                cmd_hide,
                cmd_quit,
                cmd_palette,
                hint_headings,
                hint_table_options,
                hint_unpin_window,
                hint_keep_on_top,
                hint_hide_sidebar,
                hint_show_sidebar,
                hint_unsaved_changes,
                hint_add_column,
                hint_add_row,
                hint_open,
                placeholder_start_writing,
                placeholder_search_notes,
                placeholder_filename,
                placeholder_find_text,
                placeholder_insert_block,
                placeholder_heading_level,
                placeholder_table_options,
                placeholder_type_command,
                no_matches,
                no_saved_notes,
                new_file,
                empty_note,
                nothing_to_preview,
                no_matching_commands,
                no_matching_actions,
                dialog_convert_title,
                dialog_discard_title,
                dialog_find_title,
                dialog_delete_title,
                dialog_rename_title,
                dialog_convert_draft,
                dialog_convert_new,
                dialog_discard_body,
                dialog_delete_body,
                btn_cancel,
                btn_confirm,
                btn_delete,
                btn_convert,
                btn_discard,
                btn_find_next,
                btn_save,
                popup_sec_basic_blocks,
                popup_sec_lists_blocks,
                popup_sec_inline,
                popup_sec_table,
                popup_sec_column_alignment,
                popup_sec_remove,
                popup_sec_text_style,
                popup_text,
                popup_bulleted_list,
                popup_todo_list,
                popup_table,
                popup_link,
                popup_insert_col_right,
                popup_header_row,
                popup_make_row_header,
                popup_left,
                popup_center,
                popup_right,
                status_loading,
                status_autosave_on,
                status_saving,
                status_unsaved,
                status_new_file,
                status_new_note,
                status_saved,
                status_commands,
                preferences_title,
                preferences_heading,
                err_shortcut_modifiers,
                err_global_shortcut_keys,
                prompt_choose_folder,
                err_open_folder_picker,
                err_editor_unavailable,
                err_switch_folders,
                nav_general,
                nav_appearance,
                nav_shortcuts,
                nav_editor,
                pref_start_with_windows,
                pref_language,
                pref_language_auto,
                pref_launcher_shortcut,
                pref_show_or_hide,
                pref_default_text_editor,
                pref_choose_in_windows,
                pref_group_notes,
                pref_show_all_extensions,
                pref_show_default_extension,
                pref_default_format,
                pref_plain_text,
                pref_autosave_folder,
                pref_autosave_external_hint,
                pref_notes_folder,
                pref_choose,
                pref_group_color_theme,
                theme_auto,
                theme_system,
                theme_light,
                theme_dark,
                theme_black,
                theme_desc_auto,
                theme_desc_system,
                theme_desc_black,
                theme_desc_fixed,
                pref_default_view,
                pref_source_simple_mode,
                pref_group_window,
                pref_transparency,
                pref_backdrop_hint,
                pref_simple_mode,
                pref_simple_mode_hint,
                pref_slash_commands,
                pref_formatting_toolbar,
                pref_status_bar,
                pref_group_launcher,
                pref_group_in_app,
                pref_press_keys,
                pref_set_shortcut,
                pref_restore_default,
            } = s;
            vec![
                ("help_body", help_body),
                ("err_profile_not_running", err_profile_not_running),
                ("err_appdata_unavailable", err_appdata_unavailable),
                ("err_specify_notes_dir", err_specify_notes_dir),
                ("err_default_extension", err_default_extension),
                ("err_settings_changed_outside", err_settings_changed_outside),
                ("err_choose_notes_folder", err_choose_notes_folder),
                ("err_settings_changed_saving", err_settings_changed_saving),
                ("err_unknown_theme", err_unknown_theme),
                ("err_invalid_pid", err_invalid_pid),
                ("err_choose_one_command", err_choose_one_command),
                ("err_instance_starting", err_instance_starting),
                (
                    "err_other_profile_owns_window",
                    err_other_profile_owns_window,
                ),
                ("err_already_restarting", err_already_restarting),
                ("err_verify_installation", err_verify_installation),
                ("err_instance_reject_command", err_instance_reject_command),
                ("err_confirm_shutdown", err_confirm_shutdown),
                ("tray_show", tray_show),
                ("tray_new_note", tray_new_note),
                ("tray_search_notes", tray_search_notes),
                ("tray_settings", tray_settings),
                ("tray_quit", tray_quit),
                ("err_tray_unavailable", err_tray_unavailable),
                ("err_invalid_shortcut", err_invalid_shortcut),
                ("err_binary_or_missing_bom", err_binary_or_missing_bom),
                ("err_not_plain_text", err_not_plain_text),
                ("err_incomplete_utf16", err_incomplete_utf16),
                ("err_invalid_utf16", err_invalid_utf16),
                ("err_invalid_utf8", err_invalid_utf8),
                ("err_outside_windows1252", err_outside_windows1252),
                ("err_binary_or_unsupported", err_binary_or_unsupported),
                ("err_invalid_filename", err_invalid_filename),
                ("err_valid_windows_filename", err_valid_windows_filename),
                ("err_extension_not_indexed", err_extension_not_indexed),
                ("err_markdown_exists", err_markdown_exists),
                ("err_too_many_duplicates", err_too_many_duplicates),
                ("err_select_regular_text", err_select_regular_text),
                ("err_file_changed_on_disk", err_file_changed_on_disk),
                ("err_ambiguous_encoding", err_ambiguous_encoding),
                ("err_save_as_external", err_save_as_external),
                ("err_choose_filename_save_as", err_choose_filename_save_as),
                ("err_markdown_copy_preserve", err_markdown_copy_preserve),
                ("err_external_no_trash", err_external_no_trash),
                (
                    "err_previous_session_unavailable",
                    err_previous_session_unavailable,
                ),
                ("warn_recovered_untitled", warn_recovered_untitled),
                ("warn_restored_as_new", warn_restored_as_new),
                ("err_damaged_draft", err_damaged_draft),
                ("err_storage_worker_stopped", err_storage_worker_stopped),
                ("err_draft_kept_reload", err_draft_kept_reload),
                ("err_save_or_discard_delete", err_save_or_discard_delete),
                ("err_window_level", err_window_level),
                ("err_markdown_already_open", err_markdown_already_open),
                ("err_text_not_found", err_text_not_found),
                ("prompt_open", prompt_open),
                ("err_file_picker_closed", err_file_picker_closed),
                ("err_choose_save_location", err_choose_save_location),
                ("err_file_already_open", err_file_already_open),
                ("err_paste_table_outside", err_paste_table_outside),
                ("err_shortcut_reserved", err_shortcut_reserved),
                (
                    "err_shortcut_used_by_launcher",
                    err_shortcut_used_by_launcher,
                ),
                ("view_live", view_live),
                ("view_source", view_source),
                ("view_preview", view_preview),
                ("cmd_new", cmd_new),
                ("cmd_new_text", cmd_new_text),
                ("cmd_open_file", cmd_open_file),
                ("cmd_save", cmd_save),
                ("cmd_save_as", cmd_save_as),
                ("cmd_discard", cmd_discard),
                ("cmd_find", cmd_find),
                ("cmd_close", cmd_close),
                ("cmd_search", cmd_search),
                ("cmd_rename", cmd_rename),
                ("cmd_duplicate", cmd_duplicate),
                ("cmd_sidebar", cmd_sidebar),
                ("cmd_pin", cmd_pin),
                ("cmd_check", cmd_check),
                ("cmd_heading_1", cmd_heading_1),
                ("cmd_heading_2", cmd_heading_2),
                ("cmd_heading_3", cmd_heading_3),
                ("cmd_heading_4", cmd_heading_4),
                ("cmd_heading_5", cmd_heading_5),
                ("cmd_heading_6", cmd_heading_6),
                ("cmd_paragraph", cmd_paragraph),
                ("cmd_bullet", cmd_bullet),
                ("cmd_bold", cmd_bold),
                ("cmd_italic", cmd_italic),
                ("cmd_code", cmd_code),
                ("cmd_link", cmd_link),
                ("cmd_table", cmd_table),
                ("cmd_insert_row", cmd_insert_row),
                ("cmd_insert_column", cmd_insert_column),
                ("cmd_hide_header", cmd_hide_header),
                ("cmd_show_header", cmd_show_header),
                ("cmd_promote_header", cmd_promote_header),
                ("cmd_align_left", cmd_align_left),
                ("cmd_align_center", cmd_align_center),
                ("cmd_align_right", cmd_align_right),
                ("cmd_delete_row", cmd_delete_row),
                ("cmd_delete_column", cmd_delete_column),
                ("cmd_delete_table", cmd_delete_table),
                ("cmd_preview", cmd_preview),
                ("cmd_settings", cmd_settings),
                ("cmd_folder", cmd_folder),
                ("cmd_reload", cmd_reload),
                ("cmd_delete", cmd_delete),
                ("cmd_hide", cmd_hide),
                ("cmd_quit", cmd_quit),
                ("cmd_palette", cmd_palette),
                ("hint_headings", hint_headings),
                ("hint_table_options", hint_table_options),
                ("hint_unpin_window", hint_unpin_window),
                ("hint_keep_on_top", hint_keep_on_top),
                ("hint_hide_sidebar", hint_hide_sidebar),
                ("hint_show_sidebar", hint_show_sidebar),
                ("hint_unsaved_changes", hint_unsaved_changes),
                ("hint_add_column", hint_add_column),
                ("hint_add_row", hint_add_row),
                ("hint_open", hint_open),
                ("placeholder_start_writing", placeholder_start_writing),
                ("placeholder_search_notes", placeholder_search_notes),
                ("placeholder_filename", placeholder_filename),
                ("placeholder_find_text", placeholder_find_text),
                ("placeholder_insert_block", placeholder_insert_block),
                ("placeholder_heading_level", placeholder_heading_level),
                ("placeholder_table_options", placeholder_table_options),
                ("placeholder_type_command", placeholder_type_command),
                ("no_matches", no_matches),
                ("no_saved_notes", no_saved_notes),
                ("new_file", new_file),
                ("empty_note", empty_note),
                ("nothing_to_preview", nothing_to_preview),
                ("no_matching_commands", no_matching_commands),
                ("no_matching_actions", no_matching_actions),
                ("dialog_convert_title", dialog_convert_title),
                ("dialog_discard_title", dialog_discard_title),
                ("dialog_find_title", dialog_find_title),
                ("dialog_delete_title", dialog_delete_title),
                ("dialog_rename_title", dialog_rename_title),
                ("dialog_convert_draft", dialog_convert_draft),
                ("dialog_convert_new", dialog_convert_new),
                ("dialog_discard_body", dialog_discard_body),
                ("dialog_delete_body", dialog_delete_body),
                ("btn_cancel", btn_cancel),
                ("btn_confirm", btn_confirm),
                ("btn_delete", btn_delete),
                ("btn_convert", btn_convert),
                ("btn_discard", btn_discard),
                ("btn_find_next", btn_find_next),
                ("btn_save", btn_save),
                ("popup_sec_basic_blocks", popup_sec_basic_blocks),
                ("popup_sec_lists_blocks", popup_sec_lists_blocks),
                ("popup_sec_inline", popup_sec_inline),
                ("popup_sec_table", popup_sec_table),
                ("popup_sec_column_alignment", popup_sec_column_alignment),
                ("popup_sec_remove", popup_sec_remove),
                ("popup_sec_text_style", popup_sec_text_style),
                ("popup_text", popup_text),
                ("popup_bulleted_list", popup_bulleted_list),
                ("popup_todo_list", popup_todo_list),
                ("popup_table", popup_table),
                ("popup_link", popup_link),
                ("popup_insert_col_right", popup_insert_col_right),
                ("popup_header_row", popup_header_row),
                ("popup_make_row_header", popup_make_row_header),
                ("popup_left", popup_left),
                ("popup_center", popup_center),
                ("popup_right", popup_right),
                ("status_loading", status_loading),
                ("status_autosave_on", status_autosave_on),
                ("status_saving", status_saving),
                ("status_unsaved", status_unsaved),
                ("status_new_file", status_new_file),
                ("status_new_note", status_new_note),
                ("status_saved", status_saved),
                ("status_commands", status_commands),
                ("preferences_title", preferences_title),
                ("preferences_heading", preferences_heading),
                ("err_shortcut_modifiers", err_shortcut_modifiers),
                ("err_global_shortcut_keys", err_global_shortcut_keys),
                ("prompt_choose_folder", prompt_choose_folder),
                ("err_open_folder_picker", err_open_folder_picker),
                ("err_editor_unavailable", err_editor_unavailable),
                ("err_switch_folders", err_switch_folders),
                ("nav_general", nav_general),
                ("nav_appearance", nav_appearance),
                ("nav_shortcuts", nav_shortcuts),
                ("nav_editor", nav_editor),
                ("pref_start_with_windows", pref_start_with_windows),
                ("pref_language", pref_language),
                ("pref_language_auto", pref_language_auto),
                ("pref_launcher_shortcut", pref_launcher_shortcut),
                ("pref_show_or_hide", pref_show_or_hide),
                ("pref_default_text_editor", pref_default_text_editor),
                ("pref_choose_in_windows", pref_choose_in_windows),
                ("pref_group_notes", pref_group_notes),
                ("pref_show_all_extensions", pref_show_all_extensions),
                ("pref_show_default_extension", pref_show_default_extension),
                ("pref_default_format", pref_default_format),
                ("pref_plain_text", pref_plain_text),
                ("pref_autosave_folder", pref_autosave_folder),
                ("pref_autosave_external_hint", pref_autosave_external_hint),
                ("pref_notes_folder", pref_notes_folder),
                ("pref_choose", pref_choose),
                ("pref_group_color_theme", pref_group_color_theme),
                ("theme_auto", theme_auto),
                ("theme_system", theme_system),
                ("theme_light", theme_light),
                ("theme_dark", theme_dark),
                ("theme_black", theme_black),
                ("theme_desc_auto", theme_desc_auto),
                ("theme_desc_system", theme_desc_system),
                ("theme_desc_black", theme_desc_black),
                ("theme_desc_fixed", theme_desc_fixed),
                ("pref_default_view", pref_default_view),
                ("pref_source_simple_mode", pref_source_simple_mode),
                ("pref_group_window", pref_group_window),
                ("pref_transparency", pref_transparency),
                ("pref_backdrop_hint", pref_backdrop_hint),
                ("pref_simple_mode", pref_simple_mode),
                ("pref_simple_mode_hint", pref_simple_mode_hint),
                ("pref_slash_commands", pref_slash_commands),
                ("pref_formatting_toolbar", pref_formatting_toolbar),
                ("pref_status_bar", pref_status_bar),
                ("pref_group_launcher", pref_group_launcher),
                ("pref_group_in_app", pref_group_in_app),
                ("pref_press_keys", pref_press_keys),
                ("pref_set_shortcut", pref_set_shortcut),
                ("pref_restore_default", pref_restore_default),
            ]
        }

        let en = all_fields(Lang::En.strings());
        let ko = all_fields(Lang::Ko.strings());
        assert_eq!(en.len(), ko.len());
        for ((key, en_val), (_, ko_val)) in en.iter().zip(ko.iter()) {
            assert!(!en_val.trim().is_empty(), "empty EN value for {key}");
            assert!(!ko_val.trim().is_empty(), "empty KO value for {key}");
            assert!(
                ko_val
                    .chars()
                    .any(|c| ('\u{AC00}'..='\u{D7A3}').contains(&c)),
                "expected Hangul in KO value for {key}: {ko_val}"
            );
            assert_eq!(
                en_val.ends_with('…'),
                ko_val.ends_with('…'),
                "ellipsis mismatch for {key}"
            );
            assert_eq!(
                en_val.ends_with('?'),
                ko_val.ends_with('?'),
                "question mark mismatch for {key}"
            );
        }
    }
}

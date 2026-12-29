//! Compile-time locale tables generated from `locales/*.json` by `build.rs`.
use std::sync::atomic::{AtomicUsize, Ordering};

include!(concat!(env!("OUT_DIR"), "/i18n_generated.rs"));

static CURRENT: AtomicUsize = AtomicUsize::new(0);

#[inline]
pub fn t(key: Key) -> &'static str {
    LOCALES[CURRENT.load(Ordering::Relaxed)].strings[key as usize]
}

pub fn fmt(key: Key, vars: &[(&str, &str)]) -> String {
    interpolate(t(key), vars)
}

// Never interpret placeholders in a filename or error message as more variables.
fn interpolate(mut template: &str, vars: &[(&str, &str)]) -> String {
    let mut text = String::with_capacity(template.len());
    while let Some((prefix, rest)) = template.split_once('{')
        && let Some((name, suffix)) = rest.split_once('}')
    {
        text.push_str(prefix);
        if let Some((_, value)) = vars.iter().find(|(key, _)| *key == name) {
            text.push_str(value);
        } else {
            text.push('{');
            text.push_str(name);
            text.push('}');
        }
        template = suffix;
    }
    text.push_str(template);
    text
}

pub fn locales() -> &'static [Locale] {
    LOCALES
}

pub fn preference_code(code: &str) -> &'static str {
    resolve_index(code).map_or("auto", |i| LOCALES[i].code)
}

fn resolve_index(code: &str) -> Option<usize> {
    let normalized = code.trim().replace('_', "-");
    if normalized.is_empty()
        || normalized.eq_ignore_ascii_case("auto")
        || normalized.eq_ignore_ascii_case("system")
    {
        return None;
    }
    if let Some(index) = LOCALES
        .iter()
        .position(|l| l.code.eq_ignore_ascii_case(&normalized))
    {
        return Some(index);
    }
    let primary = normalized.split('-').next().unwrap_or(&normalized);
    LOCALES.iter().position(|l| {
        l.code
            .split('-')
            .next()
            .unwrap_or(l.code)
            .eq_ignore_ascii_case(primary)
    })
}

fn resolve(preferred: &str, host: Option<&str>, cli: Option<&str>, system: Option<&str>) -> usize {
    let pref = preferred.trim();
    if !pref.is_empty() && !pref.eq_ignore_ascii_case("auto") {
        return resolve_index(pref).unwrap_or(0);
    }
    host.and_then(resolve_index)
        .or_else(|| cli.and_then(resolve_index))
        .or_else(|| system.and_then(resolve_index))
        .unwrap_or(0)
}

fn system_locale() -> Option<String> {
    use windows_sys::Win32::Globalization::{GetUserDefaultUILanguage, LCIDToLocaleName};

    let mut buf = [0u16; 85];
    // SAFETY: the default sort order is zero and the buffer length is in UTF-16 units.
    let len = unsafe {
        let language = GetUserDefaultUILanguage();
        LCIDToLocaleName(u32::from(language), buf.as_mut_ptr(), buf.len() as i32, 0)
    };
    (len > 1).then(|| String::from_utf16_lossy(&buf[..(len - 1) as usize]))
}

pub fn apply(preferred: &str, host: Option<&str>, cli: Option<&str>) {
    let system = system_locale();
    CURRENT.store(
        resolve(preferred, host, cli, system.as_deref()),
        Ordering::Relaxed,
    );
}

/// The default name for a newly created document, not a name read from disk.
pub fn untitled_filename(number: usize, ext: &str) -> String {
    let stem = if number == 1 {
        t(Key::GeneratedUntitled).to_owned()
    } else {
        fmt(
            Key::GeneratedUntitledNumbered,
            &[("number", &number.to_string())],
        )
    };
    format!("{stem}.{ext}")
}

/// Suggest a new copy name without translating the user's existing filename.
pub fn copy_filename(name: &str, ext: &str) -> String {
    let stem = fmt(Key::GeneratedCopy, &[("name", name)]);
    format!("{stem}.{ext}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        collections::{BTreeMap, BTreeSet},
        fs,
        path::Path,
    };

    fn placeholders(text: &str) -> Vec<&str> {
        let mut names: Vec<_> = text
            .split('{')
            .skip(1)
            .map(|s| s.split_once('}').expect("unclosed placeholder").0)
            .collect();
        names.sort_unstable();
        names
    }

    #[test]
    fn inserted_values_are_literal() {
        assert_eq!(
            interpolate(
                "{file}: {error}",
                &[("file", "{error}.txt"), ("error", "failed")]
            ),
            "{error}.txt: failed"
        );
    }

    #[test]
    fn locale_files_are_valid_and_consistent() {
        let dir = Path::new("locales");
        let mut files = Vec::new();
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().and_then(|e| e.to_str()) == Some("json") {
                files.push(path);
            }
        }
        assert!(files.iter().any(|p| p.file_stem() == Some("en".as_ref())));
        let english = fs::read_to_string(dir.join("en.json")).unwrap();
        let en: BTreeMap<String, String> =
            serde_json::from_str(english.trim_start_matches('\u{feff}')).unwrap();
        let en_keys: BTreeSet<&String> = en.keys().filter(|k| !k.starts_with("_meta.")).collect();

        for path in files {
            let code = path.file_stem().unwrap().to_str().unwrap();
            let raw = fs::read_to_string(&path).unwrap();
            let map: BTreeMap<String, String> =
                serde_json::from_str(raw.trim_start_matches('\u{feff}'))
                    .unwrap_or_else(|e| panic!("invalid JSON in {code}.json: {e}"));
            assert!(
                map.get("_meta.name").is_some_and(|s| !s.trim().is_empty()),
                "{code}.json missing _meta.name"
            );
            for (key, value) in &map {
                if key.starts_with("_meta.") {
                    continue;
                }
                assert!(
                    !value.trim().is_empty(),
                    "{code}.json has empty key '{key}'"
                );
                assert!(en.contains_key(key), "{code}.json has unknown key '{key}'");
                assert_eq!(
                    placeholders(value),
                    placeholders(&en[key]),
                    "placeholder mismatch in {code}.json for '{key}'"
                );
            }
            let keys: BTreeSet<&String> = map.keys().filter(|k| !k.starts_with("_meta.")).collect();
            assert_eq!(keys, en_keys, "incomplete translation in {code}.json");
        }
    }

    #[test]
    fn generated_names_follow_language_and_keep_user_text() {
        apply("ko-KR", None, None);
        assert_eq!(untitled_filename(1, "md"), "제목 없음.md");
        assert_eq!(untitled_filename(2, "txt"), "제목 없음 2.txt");
        assert_eq!(
            copy_filename("Plan {number}", "md"),
            "Plan {number} 복사본.md"
        );
        apply("en", None, None);
        assert_eq!(untitled_filename(1, "md"), "Untitled.md");
        assert_eq!(untitled_filename(2, "txt"), "Untitled 2.txt");
        assert_eq!(copy_filename("Plan", "md"), "Plan copy.md");
    }

    #[test]
    fn locale_resolution_priority_and_matching() {
        let pt = resolve_index("pt-BR").unwrap();
        assert_eq!(resolve_index("en"), Some(0));
        assert_eq!(resolve_index("en-US"), Some(0));
        assert_eq!(resolve_index("pt_br"), Some(pt));
        assert_eq!(resolve_index("pt"), Some(pt));
        assert_eq!(resolve_index("pt-PT"), Some(pt));
        assert_eq!(resolve_index("xx-YY"), None);
        assert_eq!(resolve_index("auto"), None);

        assert_eq!(
            resolve("en", Some("pt-BR"), Some("pt-BR"), Some("pt-BR")),
            0
        );
        assert_eq!(resolve("pt-BR", Some("en"), Some("en"), Some("en")), pt);
        assert_eq!(preference_code("pt_BR"), "pt-BR");
        assert_eq!(preference_code("xx"), "auto");
        assert_eq!(resolve("auto", Some("xx"), Some("pt-BR"), Some("en")), pt);
        assert_eq!(resolve("auto", Some("pt-BR"), Some("en"), Some("en")), pt);
        assert_eq!(resolve("auto", None, Some("pt-BR"), Some("en")), pt);
        assert_eq!(resolve("auto", None, None, Some("pt-BR")), pt);
        assert_eq!(resolve("auto", Some("xx"), Some("yy"), Some("zz")), 0);
    }
}

//! Text formats are determined by the contents. Only editor behavior depends on the extension.
use crate::i18n::{self, Key};
use std::{borrow::Cow, io, path::Path};

pub fn markdown(path: &Path) -> bool {
    matches!(
        extension(path).as_str(),
        "md" | "markdown" | "mdown" | "mkd" | "mdx"
    )
}

fn extension(path: &Path) -> String {
    path.extension()
        .and_then(|s| s.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase()
}

// The automatic library scan is conservative. Explicit Open works with any text extension.
pub fn library_file(path: &Path) -> bool {
    markdown(path)
        || matches!(
            extension(path).as_str(),
            "txt"
                | "text"
                | "log"
                | "csv"
                | "tsv"
                | "json"
                | "jsonc"
                | "jsonl"
                | "xml"
                | "html"
                | "htm"
                | "css"
                | "svg"
                | "yaml"
                | "yml"
                | "toml"
                | "ini"
                | "cfg"
                | "conf"
                | "config"
                | "env"
                | "properties"
                | "rst"
                | "tex"
                | "sql"
                | "rs"
                | "py"
                | "js"
                | "ts"
                | "jsx"
                | "tsx"
                | "java"
                | "c"
                | "h"
                | "cpp"
                | "hpp"
                | "cs"
                | "go"
                | "php"
                | "rb"
                | "lua"
                | "ps1"
                | "bat"
                | "cmd"
                | "sh"
                | "srt"
                | "vtt"
                | "nfo"
                | "org"
                | "adoc"
        )
}

#[derive(Clone, Copy, Debug, PartialEq, Default)]
enum Encoding {
    #[default]
    Utf8,
    Utf8Bom,
    Le,
    Be,
    Western,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Format {
    encoding: Encoding,
    eol: &'static str,
}

fn invalid(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

// Windows-1252 differs from Latin-1 only in this interval. Undefined bytes are rejected.
const WESTERN: [char; 32] = [
    '€', '\0', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\0', 'Ž', '\0', '\0', '‘',
    '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\0', 'ž', 'Ÿ',
];

impl Format {
    pub fn utf8_copy(self) -> Self {
        Self {
            encoding: Encoding::Utf8,
            ..self
        }
    }
    pub fn plain() -> Self {
        Self {
            encoding: Encoding::Utf8,
            eol: "\r\n",
        }
    }
    pub fn label(self) -> &'static str {
        match self.encoding {
            Encoding::Utf8 => "UTF-8",
            Encoding::Utf8Bom => "UTF-8 BOM",
            Encoding::Le => "UTF-16 LE",
            Encoding::Be => "UTF-16 BE",
            Encoding::Western => "Windows-1252",
        }
    }
    pub fn newline(self) -> &'static str {
        match self.eol {
            "\r\n" => "CRLF",
            "\r" => "CR",
            _ => "LF",
        }
    }
    pub fn check_prefix(raw: &[u8]) -> io::Result<()> {
        let utf16 = raw.starts_with(b"\xff\xfe") || raw.starts_with(b"\xfe\xff");
        if !utf16 && raw.contains(&0) {
            return Err(invalid(i18n::t(Key::ErrBinaryOrMissingBom)));
        }
        if [
            b"%PDF-".as_slice(),
            b"PK\x03\x04",
            b"\x89PNG",
            b"\xff\xd8\xff",
            b"GIF87a",
            b"GIF89a",
            b"\xd0\xcf\x11\xe0",
            b"{\\rtf",
            b"\x1f\x8b",
            b"\xff\xfe\x00\x00",
        ]
        .iter()
        .any(|sig| raw.starts_with(sig))
        {
            return Err(invalid(i18n::t(Key::ErrNotPlainText)));
        }
        Ok(())
    }
    pub fn decode(raw: &[u8]) -> io::Result<(Self, Cow<'_, str>)> {
        Self::check_prefix(&raw[..raw.len().min(8192)])?;
        let (encoding, text) = if raw.starts_with(b"\xff\xfe") || raw.starts_with(b"\xfe\xff") {
            let little = raw[0] == 0xff;
            if !raw.len().is_multiple_of(2) {
                return Err(invalid(i18n::t(Key::ErrIncompleteUtf16)));
            }
            let words = raw[2..].as_chunks::<2>().0.iter().map(|p| {
                if little {
                    u16::from_le_bytes(*p)
                } else {
                    u16::from_be_bytes(*p)
                }
            });
            let text = char::decode_utf16(words)
                .collect::<Result<String, _>>()
                .map_err(|_| invalid(i18n::t(Key::ErrInvalidUtf16)))?;
            (
                if little { Encoding::Le } else { Encoding::Be },
                Cow::Owned(text),
            )
        } else if let Some(data) = raw.strip_prefix(b"\xef\xbb\xbf") {
            (
                Encoding::Utf8Bom,
                Cow::Borrowed(
                    std::str::from_utf8(data).map_err(|_| invalid(i18n::t(Key::ErrInvalidUtf8)))?,
                ),
            )
        } else if let Ok(s) = std::str::from_utf8(raw) {
            (Encoding::Utf8, Cow::Borrowed(s))
        } else {
            (
                Encoding::Western,
                Cow::Owned(
                    raw.iter()
                        .map(|&b| {
                            if (128..160).contains(&b) {
                                WESTERN[(b - 128) as usize]
                            } else {
                                char::from(b)
                            }
                        })
                        .collect(),
                ),
            )
        };
        validate_text(&text)?;
        let eol = match text.find(['\r', '\n']) {
            Some(i) if text[i..].starts_with("\r\n") => "\r\n",
            Some(i) if text[i..].starts_with('\r') => "\r",
            _ => "\n",
        };
        let text = if text.contains('\r') {
            let mut normalized = String::with_capacity(text.len());
            let mut parts = text.split('\r');
            normalized.push_str(parts.next().unwrap_or_default());
            for part in parts {
                normalized.push('\n');
                normalized.push_str(part.strip_prefix('\n').unwrap_or(part));
            }
            Cow::Owned(normalized)
        } else {
            text
        };
        Ok((Self { encoding, eol }, text))
    }
    pub fn encode(self, text: &str) -> io::Result<Vec<u8>> {
        validate_text(text)?;
        let text = if self.eol == "\n" {
            text.into()
        } else {
            Cow::Owned(text.replace('\n', self.eol))
        };
        let mut bytes = Vec::with_capacity(text.len());
        match self.encoding {
            Encoding::Utf8 | Encoding::Utf8Bom => {
                if self.encoding == Encoding::Utf8Bom {
                    bytes.extend(b"\xef\xbb\xbf")
                }
                bytes.extend(text.as_bytes());
            }
            Encoding::Le | Encoding::Be => {
                for u in std::iter::once(0xfeff).chain(text.encode_utf16()) {
                    bytes.extend(if self.encoding == Encoding::Le {
                        u.to_le_bytes()
                    } else {
                        u.to_be_bytes()
                    })
                }
            }
            Encoding::Western => {
                for c in text.chars() {
                    let b = match c {
                        '\0'..='\u{7f}' | '\u{a0}'..='\u{ff}' => c as u8,
                        _ => WESTERN
                            .iter()
                            .position(|&w| w == c)
                            .map(|i| 128 + i as u8)
                            .ok_or_else(|| invalid(i18n::t(Key::ErrCharOutsideWin1252)))?,
                    };
                    bytes.push(b)
                }
            }
        }
        Ok(bytes)
    }
}

fn validate_text(text: &str) -> io::Result<()> {
    if text
        .chars()
        .any(|c| c.is_control() && !matches!(c, '\n' | '\t' | '\r' | '\u{c}'))
    {
        return Err(invalid(i18n::t(Key::ErrBinaryOrUnsupported)));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn utf8_is_borrowed_until_normalization_is_needed() {
        let (_, clean) = Format::decode("¡Hola!\n".as_bytes()).unwrap();
        assert!(matches!(clean, Cow::Borrowed(_)));
        let (_, mixed) = Format::decode(b"a\r\nb\rc\n\r\r\n").unwrap();
        assert_eq!(mixed, "a\nb\nc\n\n\n");
    }

    #[test]
    fn text_roundtrip() {
        for raw in [
            b"abc\r\n".as_slice(),
            b"\xef\xbb\xbfhello\n",
            b"\xff\xfeH\0i\0\r\0\n\0",
            b"\xfe\xff\0H\0i\0\r",
            b"caf\xe9 \x80",
        ] {
            let (f, t) = Format::decode(raw).unwrap();
            assert_eq!(f.encode(&t).unwrap(), raw)
        }
        let (w, t) = Format::decode(b"caf\xe9").unwrap();
        assert_eq!(t, "café");
        assert!(w.encode("🌍").is_err());
    }
    #[test]
    fn reject_nontext() {
        for raw in [
            b"MZ\0".as_slice(),
            b"\xff\xfeA",
            b"PK\x03\x04word",
            b"%PDF-1.6",
            b"\xef\xbb\xbf\xff",
        ] {
            assert!(Format::decode(raw).is_err())
        }
    }
    #[test]
    fn styles() {
        assert!(markdown(Path::new("Work.MD")));
        assert!(!markdown(Path::new("work.md.txt")));
        assert!(library_file(Path::new("work.ini")));
    }
}

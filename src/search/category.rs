//! Shared predicates for the category bar and explicit type filters.
use super::record::{Block, Record};
use std::path::Path;

#[cfg(test)]
mod tests;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Category {
    #[default]
    All,
    Folder,
    File,
    App,
    Document,
    Text,
    Code,
    Image,
    Audio,
    Video,
    Archive,
}

impl Category {
    pub(super) fn parse(name: &str) -> Option<Self> {
        Some(match name {
            "dir" | "folder" => Self::Folder,
            "file" => Self::File,
            "app" => Self::App,
            "doc" | "document" => Self::Document,
            "text" => Self::Text,
            "code" => Self::Code,
            "image" | "pic" => Self::Image,
            "audio" => Self::Audio,
            "video" => Self::Video,
            "archive" => Self::Archive,
            _ => return None,
        })
    }

    pub(super) fn matches(self, entry: &Record<impl std::ops::Deref<Target = Block>>) -> bool {
        if self == Self::All {
            return true;
        }
        if entry.size().is_none() {
            return self == Self::Folder;
        }
        let name = entry.spelling();
        let actual = Path::new(name)
            .extension()
            .and_then(|ext| ext.to_str())
            .unwrap_or("");
        let mut lowercase = [0; 8]; // "markdown" is the longest supported suffix.
        let ext = if let Some(buf) = lowercase.get_mut(..actual.len()) {
            buf.copy_from_slice(actual.as_bytes());
            buf.make_ascii_lowercase();
            std::str::from_utf8(buf).unwrap_or("")
        } else {
            ""
        };
        match self {
            Self::All | Self::File => true,
            Self::Folder => false,
            Self::App => match ext {
                "exe" => true,
                "lnk" => crate::launcher::app_shortcut(&entry.path()),
                _ => false,
            },
            Self::Document => matches!(
                ext,
                "doc"
                    | "docx"
                    | "pdf"
                    | "xls"
                    | "xlsx"
                    | "ppt"
                    | "pptx"
                    | "txt"
                    | "md"
                    | "rtf"
                    | "csv"
                    | "odt"
                    | "ods"
                    | "odp"
                    | "wps"
                    | "et"
                    | "dps"
            ),
            Self::Text => {
                matches!(
                    ext,
                    "txt" | "md" | "markdown" | "log" | "rtf" | "rst" | "text" | "nfo"
                ) || ["readme", "license", "changelog"]
                    .iter()
                    .any(|known| name.eq_ignore_ascii_case(known))
            }
            Self::Code => {
                matches!(
                    ext,
                    "rs" | "py"
                        | "pyw"
                        | "c"
                        | "cc"
                        | "cpp"
                        | "cxx"
                        | "h"
                        | "hpp"
                        | "cs"
                        | "fs"
                        | "java"
                        | "kt"
                        | "kts"
                        | "swift"
                        | "go"
                        | "js"
                        | "jsx"
                        | "ts"
                        | "tsx"
                        | "mjs"
                        | "cjs"
                        | "vue"
                        | "svelte"
                        | "html"
                        | "htm"
                        | "css"
                        | "scss"
                        | "less"
                        | "php"
                        | "rb"
                        | "lua"
                        | "dart"
                        | "pl"
                        | "r"
                        | "m"
                        | "sql"
                        | "sh"
                        | "bash"
                        | "bat"
                        | "cmd"
                        | "ps1"
                        | "psm1"
                        | "json"
                        | "jsonc"
                        | "xml"
                        | "yaml"
                        | "yml"
                        | "toml"
                        | "ini"
                        | "conf"
                        | "cmake"
                        | "ipynb"
                        | "tex"
                        | "zig"
                        | "asm"
                ) || ["makefile", "dockerfile", "go.mod", "go.sum", ".gitignore"]
                    .iter()
                    .any(|known| name.eq_ignore_ascii_case(known))
            }
            Self::Image => matches!(
                ext,
                "png"
                    | "jpg"
                    | "jpeg"
                    | "webp"
                    | "gif"
                    | "bmp"
                    | "svg"
                    | "tif"
                    | "tiff"
                    | "heic"
                    | "avif"
                    | "ico"
                    | "heif"
                    | "jfif"
                    | "psd"
                    | "raw"
                    | "dng"
            ),
            Self::Audio => matches!(
                ext,
                "mp3" | "flac" | "wav" | "m4a" | "aac" | "ogg" | "opus" | "wma" | "ape" | "aiff"
            ),
            Self::Video => matches!(
                ext,
                "mp4"
                    | "mkv"
                    | "mov"
                    | "avi"
                    | "webm"
                    | "wmv"
                    | "m4v"
                    | "flv"
                    | "mpeg"
                    | "mpg"
                    | "m2ts"
            ),
            Self::Archive => matches!(
                ext,
                "zip" | "rar" | "7z" | "tar" | "gz" | "xz" | "bz2" | "tgz" | "zst" | "cab"
            ),
        }
    }
}

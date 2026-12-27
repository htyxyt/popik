//! Parse only known title templates. A second drive or a virtual location is ambiguous.
use super::local_path;
use std::path::PathBuf;

pub(super) fn free(text: &str) -> Option<PathBuf> {
    let raw = text.strip_suffix(" - FreeCommander XE").unwrap_or(text);
    local_path(raw)
}

pub(super) fn xy(text: &str) -> Option<PathBuf> {
    // Use the last separator: the folder itself may include the application name.
    let Some((path, suffix)) = text.rsplit_once(" - XYplorer") else {
        return local_path(text);
    };
    if !suffix.is_empty() && !suffix.starts_with(' ') && !suffix.starts_with("64 ") {
        return None;
    }
    if suffix.contains(['\\', '/', ':']) {
        return None;
    }
    local_path(path)
}

pub(super) fn double(text: &str) -> Option<PathBuf> {
    // "<folder> (<absolute path>) - Double Commander ...". Ignore parentheses in names.
    let (left, version) = text.rsplit_once(") - Double Commander")?;
    if version.contains(['\\', '/', ':']) {
        return None;
    }
    let drive = left.rfind(":\\")?.checked_sub(1)?;
    let label = left.get(..drive)?.strip_suffix(" (")?;
    if label.contains(':') && !(label.len() == 3 && label == left.get(drive..)?) {
        return None;
    }
    local_path(left.get(drive..)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn panel_paths_and_custom_titles() {
        assert_eq!(free(r"E:\新目录"), Some(r"E:\新目录".into()));
        assert_eq!(free(r"D:\ - FreeCommander XE"), Some(r"D:\".into()));
        assert_eq!(
            xy(r"C:\foo - XYplorer\会议 - XYplorer 28.60 - Trial"),
            Some(r"C:\foo - XYplorer\会议".into())
        );
        assert_eq!(xy(r"C:\实验"), Some(r"C:\实验".into()));
        assert_eq!(
            double(r"实验 (一) (D:\资料\实验 (一)\) - Double Commander 1.2.13"),
            Some(r"D:\资料\实验 (一)\".into())
        );
        assert_eq!(double(r"C:\ (C:\) - Double Commander"), Some(r"C:\".into()));
    }
    #[test]
    fn skip_non_filesystem_or_ambiguous_captions() {
        for s in [
            r"FTP://foo",
            r"\\server\share",
            r"Recent",
            r"C:\foo | D:\bar",
            r"D:\..\private",
            r"C:\a - XYplorer D:\b",
        ] {
            assert!(
                free(s).is_none() && xy(s).is_none() && double(s).is_none(),
                "{s}"
            );
        }
        assert!(double(r"Folder (D:\Docs) - Unknown").is_none());
    }
}

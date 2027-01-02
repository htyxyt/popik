//! Keep the guide's Markdown for the native reader. Strip web-only navigation,
//! screenshots and link destinations. Only level-two headings start chapters.
use std::fmt::Write;

pub fn chapters(source: &str) -> String {
    let mut chapters = Vec::new();
    let mut body = String::new();
    let mut heading = None;
    let mut columns = None;
    for line in source.lines() {
        if let Some(title) = line.strip_prefix("## ") {
            if let Some(previous) = heading.replace(title) {
                chapters.push((previous, std::mem::take(&mut body)));
            }
        } else if heading.is_some()
            && !line.is_empty()
            && !line.starts_with("![")
            && !line.starts_with('[')
        {
            if let Some(row) = line.strip_prefix("| ").and_then(|s| s.strip_suffix(" |")) {
                let count = row.split(" | ").count();
                assert!((2..=3).contains(&count), "Unsupported guide table: {line}");
                assert_eq!(
                    *columns.get_or_insert(count),
                    count,
                    "Check guide cells: {line}"
                );
                if row.starts_with("---") {
                    continue;
                }
            } else {
                columns = None;
            }
            writeln!(body, "{line}").unwrap();
        } else {
            columns = None;
        }
    }
    chapters.push((heading.expect("Missing guide chapters"), body));
    format!("&{chapters:?}")
}

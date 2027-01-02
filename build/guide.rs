//! Compile the Markdown subset used by MANUAL.md into selectable chapter text.
//! No browser, Markdown runtime, or screenshot assets are needed in the EXE.
use std::fmt::Write;

fn plain(line: &str) -> String {
    let mut text = line.replace("**", "").replace('`', "");
    while let Some((start, end)) = text.find("](").and_then(|mid| {
        Some((
            text[..mid].rfind('[')?,
            mid + 2 + text[mid + 2..].find(')')?,
        ))
    }) {
        let label = text[start + 1..end].split_once("](").unwrap().0.to_owned();
        text.replace_range(start..=end, &label);
    }
    text
}

pub fn chapters(source: &str) -> String {
    let mut chapters = Vec::new();
    let mut body = String::new();
    let mut heading = None;
    for line in source.lines() {
        if line.starts_with("# ")
            || line.starts_with("![")
            || line.starts_with("| ---")
            || (heading.is_none() && line.starts_with('['))
        {
            continue;
        }
        if let Some(title) = line
            .strip_prefix("## ")
            .or_else(|| line.strip_prefix("### "))
        {
            if let Some(previous) = heading.replace(title) {
                chapters.push((previous, std::mem::take(&mut body)));
            }
            continue;
        }
        if line.is_empty() {
            continue;
        }
        if let Some(row) = line.strip_prefix('|').and_then(|r| r.strip_suffix('|')) {
            let fields: Vec<_> = row.split(" | ").map(|s| plain(s.trim())).collect();
            writeln!(body, "{}", fields.join("　 · 　")).unwrap();
        } else {
            if !body.is_empty() && !body.ends_with("\n\n") {
                body.push('\n');
            }
            let line = match line {
                "> [!WARNING]" => "请注意",
                _ => line.strip_prefix("> ").unwrap_or(line),
            };
            writeln!(body, "{}\n", plain(line)).unwrap();
        }
    }
    chapters.push((heading.expect("Missing guide chapters"), body));
    format!("&{chapters:?}")
}

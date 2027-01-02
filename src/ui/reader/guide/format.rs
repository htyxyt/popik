//! Render the Markdown subset in MANUAL.md. Rich Edit lays out paragraphs
//! and table cells, so wrapped lines, text selection and copying stay native.
use std::fmt::Write;

const HEADER: &str = concat!(
    r"{\rtf1\ansi\deff0\uc1",
    r"{\fonttbl{\f0\fnil\fcharset134 Microsoft YaHei UI;}{\f1\fmodern Consolas;}}",
    r"{\colortbl;\red24\green36\blue59;\red39\green92\blue143;",
    r"\red230\green240\blue250;\red211\green224\blue237;",
    r"\red246\green249\blue253;\red149\green73\blue18;\red85\green103\blue129;}",
);

// The only emitted control words are ours. Escape paths, regexes and both
// halves of non-BMP characters, regardless of the system ANSI code page.
fn literal(out: &mut String, text: &str) {
    for unit in text.encode_utf16() {
        if unit < 128 {
            let c = unit as u8 as char;
            if matches!(c, '\\' | '{' | '}') {
                out.push('\\');
            }
            out.push(c);
        } else {
            write!(out, "\\u{}?", unit as i16).unwrap();
        }
    }
}

fn inline(out: &mut String, text: &str) {
    let mut bold = false;
    for (i, span) in text.split('`').enumerate() {
        if i % 2 == 1 {
            out.push_str(r"{\cf2\f1 ");
            literal(out, span);
            out.push('}');
        } else {
            for (n, part) in span.split("**").enumerate() {
                if n != 0 {
                    out.push_str(if bold { "}" } else { r"{\b " });
                    bold = !bold;
                }
                literal(out, part);
            }
        }
    }
    if bold {
        out.push('}');
    }
}

fn row(out: &mut String, text: &str, n: usize, width: i32) {
    let cells = text.split(" | ");
    let edges: &[i32] = if cells.clone().count() == 2 {
        &[36, 100]
    } else {
        &[31, 68, 100]
    };
    out.push_str(r"\trowd\trgaph130\trleft130");
    for edge in edges {
        out.push_str(r"\clvertalc");
        for side in ["t", "b", "l", "r"] {
            write!(out, "\\clbrdr{side}\\brdrs\\brdrw10\\brdrcf4").unwrap();
        }
        if n == 0 {
            out.push_str(r"\clcbpat3");
        } else if n.is_multiple_of(2) {
            out.push_str(r"\clcbpat5");
        }
        write!(out, "\\cellx{}", width * edge / 100).unwrap();
    }
    for cell in cells {
        out.push_str(r"\pard\intbl\plain\f0\fs22\cf1\sb88\sa88");
        if n == 0 {
            out.push_str(r"\b\cf2");
        }
        out.push(' ');
        inline(out, &cell.replace(r"\|", "|"));
        out.push_str(r"\cell ");
    }
    out.push_str(r"\row ");
}

pub(super) fn render(markdown: &str, width: i32) -> String {
    let mut out = String::from(HEADER);
    let mut rows = 0;
    let mut warning = false;
    for line in markdown.lines() {
        if let Some(cells) = line.strip_prefix("| ").and_then(|s| s.strip_suffix(" |")) {
            row(&mut out, cells, rows, width);
            rows += 1;
            continue;
        }
        out.push_str(r"\pard\plain\f0\cf1\fs23\sa150\sl310\slmult0");
        if rows > 0 {
            out.push_str(r"\sb160");
            rows = 0;
        }
        if let Some(title) = line.strip_prefix("### ") {
            out.push_str(r"\b\cf2\fs28\sb100\sa95\sl390 ");
            inline(&mut out, title);
        } else if line == "> [!WARNING]" {
            warning = true;
            out.push_str(r"\b\cf6\fs26\sb120\sa55 ");
            literal(&mut out, "请注意");
        } else if let Some(note) = line.strip_prefix("> ") {
            out.push_str(if warning { r"\cf6 " } else { r"\cf7\fs21 " });
            inline(&mut out, note);
            warning = false;
        } else if let Some((number, step)) = line.split_once(". ")
            && number.parse::<u8>().is_ok()
        {
            out.push_str(r"\li390\fi-390\tx390{\b\cf2 ");
            literal(&mut out, number);
            out.push_str(r".}\tab ");
            inline(&mut out, step);
        } else {
            out.push(' ');
            inline(&mut out, line);
        }
        out.push_str(r"\par ");
    }
    out.push_str(r"\pard}");
    out.push('\0');
    out
}

pub(super) fn plain(markdown: &str) -> String {
    let mut out = String::new();
    for line in markdown.lines() {
        let text = match line {
            "> [!WARNING]" => "请注意",
            _ => line
                .strip_prefix("### ")
                .or_else(|| line.strip_prefix("> "))
                .unwrap_or(line),
        };
        let text = text
            .strip_prefix("| ")
            .and_then(|s| s.strip_suffix(" |"))
            .unwrap_or(text);
        out.push_str(
            &text
                .replace("**", "")
                .replace('`', "")
                .replace(" | ", "    ")
                .replace(r"\|", "|"),
        );
        out.push_str("\r\n\r\n");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn examples_are_text_not_rtf_commands() {
        let mut text = String::new();
        inline(&mut text, r"**Ctrl + F** ` \([0-9]{2}\)\.pdf$`");
        assert!(text.contains(r"{\b Ctrl + F}"));
        assert!(text.contains(r" \\([0-9]\{2\}\\)\\.pdf$"));
        text.clear();
        literal(&mut text, "测😀");
        assert_eq!(text, r"\u27979?\u-10179?\u-8704?");
    }

    #[test]
    fn table_width_and_heading_styles() {
        let md = "### Header\n| A | B |\n| 1 | `a\\|b` |\n### Next\n| C | D | E |\n> [!WARNING]\n> **Enter**";
        let text = render(md, 9000);
        assert_eq!(text.matches(r"\trowd").count(), 3);
        assert_eq!(text.matches(r"\cellx").count(), 7);
        assert_eq!(text.matches(r"\cellx9000").count(), 3);
        assert_eq!(text.matches(r"\clcbpat3").count(), 5);
        assert!(text.contains("a|b"));
        assert!(text.contains(r"\b\cf2\fs28"));
        assert!(text.contains(r"\cf6 "));
        assert!(text.is_ascii() && text.ends_with("}\0"));
        let narrow = render(md, 5400);
        assert!(!narrow.contains(r"\cellx9000"));
        assert_eq!(narrow.matches(r"\cellx5400").count(), 3);
    }
}

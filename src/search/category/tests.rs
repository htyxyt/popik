use super::super::{Entry, Matcher, Query, query};
use super::Category;
use std::collections::{BTreeMap, BTreeSet};

// Expected memberships from the supported-format list, independent of the matcher.
const FORMATS: [(Category, &str); 8] = [
    (Category::App, "exe"),
    (
        Category::Document,
        "doc docx pdf xls xlsx ppt pptx csv odt ods odp wps et dps",
    ),
    (Category::Text, "txt md markdown log rtf rst text nfo"),
    (
        Category::Code,
        "rs py pyw c cc cpp cxx h hpp cs fs java kt kts swift go js jsx ts tsx mjs cjs vue svelte html htm css scss less php rb lua dart pl r m sql sh bash bat cmd ps1 psm1 json jsonc xml yaml yml toml ini conf cmake ipynb tex zig asm",
    ),
    (
        Category::Image,
        "png jpg jpeg webp gif bmp svg tif tiff heic avif ico heif jfif psd raw dng",
    ),
    (
        Category::Audio,
        "mp3 flac wav m4a aac ogg opus wma ape aiff",
    ),
    (
        Category::Video,
        "mp4 mkv mov avi webm wmv m4v flv mpeg mpg m2ts",
    ),
    (Category::Archive, "zip rar 7z tar gz xz bz2 tgz zst cab"),
];

#[test]
fn every_documented_suffix_matches_only_its_expected_categories() {
    let mut by_extension = BTreeMap::new();
    for (category, extensions) in FORMATS {
        for extension in extensions.split_whitespace() {
            assert!(
                by_extension.insert(extension, category).is_none(),
                "overlapping suffix {extension}"
            );
        }
    }

    let mut fixtures = Vec::new();
    let mut add = |name, dir: bool, categories: &[Category]| {
        let mut expected = vec![Category::All];
        expected.push(if dir {
            Category::Folder
        } else {
            Category::File
        });
        expected.extend_from_slice(categories);
        fixtures.push((name, dir, expected));
    };
    for (ext, category) in by_extension {
        let categories = [category];
        let wide: String = ext
            .chars()
            .map(|c| char::from_u32(c as u32 + 0xfee0).unwrap())
            .collect();
        add(format!("样本.{ext}"), false, &categories);
        add(
            format!("UPPER.{}", ext.to_ascii_uppercase()),
            false,
            &categories,
        );
        add(format!("多段.backup.{ext}"), false, &categories);
        add(format!("旧版.{ext}.bak"), false, &[]);
        add(format!("全角点．{ext}"), false, &[]);
        add(format!("全角扩展名.{wide}"), false, &[]);
        add(format!("目录.{ext}"), true, &[]);
    }
    for (name, category) in [
        ("README", Category::Text),
        ("LICENSE", Category::Text),
        ("CHANGELOG", Category::Text),
        ("Makefile", Category::Code),
        ("Dockerfile", Category::Code),
        ("go.mod", Category::Code),
        ("go.sum", Category::Code),
        (".gitignore", Category::Code),
    ] {
        add(name.to_owned(), false, &[category]);
        add(name.to_ascii_uppercase() + ".bak", false, &[]);
        add(name.to_owned(), true, &[]);
        if name.to_ascii_uppercase() != name {
            add(name.to_ascii_uppercase(), false, &[category]);
        }
    }
    for name in [
        "未知",
        "sample.unknown",
        ".png",
        "file.markdownx",
        "file.exe.txt",
    ] {
        let categories = if name == "file.exe.txt" {
            &[Category::Text][..]
        } else {
            &[]
        };
        add(name.to_owned(), false, categories);
    }
    add("snapshot.tar.gz".into(), false, &[Category::Archive]);

    let entries: Vec<_> = fixtures
        .iter()
        .enumerate()
        .map(|(i, (name, dir, _))| Entry::new(name.into(), *dir, i as u64, 0))
        .collect();
    for attached in [false, true] {
        let mut matcher = Matcher::default();
        for (category, filter) in [
            (Category::All, ""),
            (Category::Folder, "folder"),
            (Category::File, "file"),
            (Category::App, "app"),
            (Category::Document, "document"),
            (Category::Text, "text"),
            (Category::Code, "code"),
            (Category::Image, "image"),
            (Category::Audio, "audio"),
            (Category::Video, "video"),
            (Category::Archive, "archive"),
            (Category::All, ""),
        ] {
            let expected: BTreeSet<_> = fixtures
                .iter()
                .enumerate()
                .filter(|(_, (_, _, types))| types.contains(&category))
                .map(|(i, _)| i as u64)
                .collect();
            let q = Query {
                term: "size:any".into(),
                category,
                attached,
                ..Default::default()
            };
            let explicit = if filter.is_empty() {
                q.clone()
            } else {
                Query {
                    term: format!("size:any type:{filter}"),
                    category: Category::All,
                    ..q.clone()
                }
            };
            for (query, hits) in [
                (&q, matcher.run(&entries, &q)),
                (&explicit, query(&entries, &explicit)),
            ] {
                let actual: BTreeSet<_> = hits.iter().map(|hit| hit.modified()).collect();
                assert_eq!(actual.len(), hits.len(), "duplicate hit in {query:?}");
                if actual != expected {
                    let names = |ids: Vec<u64>| -> Vec<_> {
                        ids.into_iter().map(|i| &fixtures[i as usize].0).collect()
                    };
                    panic!(
                        "{query:?}: missing {:?}, unexpected {:?}",
                        names(expected.difference(&actual).copied().collect()),
                        names(actual.difference(&expected).copied().collect()),
                    );
                }
            }
        }
    }
}

#[test]
fn guide_type_aliases_and_search_examples() {
    let guide = include_str!("../../../MANUAL.md");
    let table = guide
        .split_once("### type:")
        .unwrap()
        .1
        .split("\n\n**")
        .next()
        .unwrap();
    let mut keywords = BTreeSet::new();
    for row in table.lines().filter(|s| s.starts_with("| `type:")) {
        let field = row.split(" | ").next().unwrap();
        for word in field.split('`').filter_map(|s| s.strip_prefix("type:")) {
            assert!(Category::parse(word).is_some(), "{word}");
            keywords.insert(word);
        }
    }
    assert_eq!(keywords.len(), 13);
    let fixtures = [
        (r"D:\项目\实验数据.xlsx", false, 8192),
        (r"D:\项目\实验数据草稿.xlsx", false, 8192),
        (r"D:\论文\会议报告.pdf", false, 12345),
        (r"D:\样品.png", false, 2048576),
        (r"D:\实验", true, 0),
        (r"D:\Code.exe", false, 31000),
        (r"D:\说明.txt", false, 20),
        (r"D:\预算.xlsx", false, 32768),
        (r"D:\协议.pdf", false, 4096),
        (r"D:\报告草稿", true, 0),
    ];
    let entries: Vec<_> = fixtures
        .iter()
        .enumerate()
        .map(|(id, (path, dir, size))| Entry::new((*path).into(), *dir, id as u64, *size))
        .collect();
    for (term, expected) in [
        ("sysj ext:xlsx,xls path:项目 -草稿", 0),
        ("会议 ext:pdf,docx", 2),
        ("预算 *.xlsx", 7),
        ("type:image 样品", 3),
        ("path:论文 报告", 2),
        ("dir:实验", 4),
        ("file:报告", 2),
        ("app:code", 5),
        ("size:1MB..5MB", 3),
        ("说明 ext:txt size:any", 6),
        ("合同 OR 协议", 8),
        ("(合同 OR 协议) ext:pdf", 8),
        ("报告 -草稿", 2),
    ] {
        assert!(guide.contains(&format!("`{term}`")));
        let hits = query(
            &entries,
            &Query {
                term: term.into(),
                ..Default::default()
            },
        );
        assert_eq!(hits.len(), 1, "{term}");
        assert_eq!(hits[0].modified(), expected, "{term}");
    }
}

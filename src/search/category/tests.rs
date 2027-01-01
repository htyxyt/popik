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

use std::{env, fs, path::PathBuf, process::Command};

fn product_version(version: &str) -> String {
    let preview = env::var("POPIK_PREVIEW").unwrap_or_default();
    let mut product = version.to_string();
    let mut label = String::new();
    if !preview.is_empty() {
        // Only accept the portable identifier, never a branch name or a local path.
        let mut fields = preview.split('.');
        let (Some(task), Some(number), Some(revision), None) =
            (fields.next(), fields.next(), fields.next(), fields.next())
        else {
            panic!("Expected TASK-00.01.gabcdef0");
        };
        let (area, id) = task.split_once('-').expect("Expected a task ID");
        let hash = revision.strip_prefix('g').expect("Expected a Git revision");
        let clean_hash = hash.strip_suffix("-dirty").unwrap_or(hash);
        assert!(
            (2..=12).contains(&area.len())
                && area.bytes().all(|c| c.is_ascii_uppercase())
                && (2..=5).contains(&id.len())
                && id.bytes().all(|c| c.is_ascii_digit())
                && (2..=10).contains(&number.len())
                && number.bytes().all(|c| c.is_ascii_digit())
                && (7..=12).contains(&clean_hash.len())
                && clean_hash.bytes().all(|c| c.is_ascii_hexdigit()),
            "Invalid preview identifier"
        );
        product = format!("{version}+preview.{preview}");
        label = format!("   ·   {task} #{number}   ·   {hash}");
    }
    println!("cargo:rustc-env=POPIK_PREVIEW_LABEL={label}");
    product
}

#[path = "build/guide.rs"]
mod guide;

fn main() {
    println!("cargo:rerun-if-changed=MANUAL.md");
    println!("cargo:rerun-if-changed=build/guide.rs");
    println!("cargo:rerun-if-changed=assets/popik.ico");
    println!("cargo:rerun-if-changed=Cargo.toml");
    println!("cargo:rerun-if-env-changed=RC");
    println!("cargo:rerun-if-env-changed=POPIK_PREVIEW");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    fs::write(
        out.join("guide.rs"),
        guide::chapters(include_str!("MANUAL.md")),
    )
    .unwrap();
    let version = env!("CARGO_PKG_VERSION");
    let tuple = version.replace('.', ",");
    let product = product_version(version);
    let rc = out.join("popik.rc");
    let res = out.join("popik.res");
    fs::write(
        &rc,
        format!(
            r#"
101 ICON "assets/popik.ico"
1 VERSIONINFO
FILEVERSION {tuple},0
PRODUCTVERSION {tuple},0
FILEOS 0x40004
FILETYPE 1
BEGIN
 BLOCK "StringFileInfo"
 BEGIN
  BLOCK "040904B0"
  BEGIN
   VALUE "FileDescription", "Popik"
   VALUE "FileVersion", "{version}"
   VALUE "InternalName", "popik"
   VALUE "OriginalFilename", "Popik.exe"
   VALUE "ProductName", "Popik"
   VALUE "ProductVersion", "{product}"
  END
 END
 BLOCK "VarFileInfo"
 BEGIN
  VALUE "Translation", 0x0409, 1200
 END
END
"#
        ),
    )
    .unwrap();
    let tool = env::var_os("RC")
        .map(PathBuf::from)
        .or_else(|| {
            let root = env::var_os("WindowsSdkDir")
                .map(PathBuf::from)
                .or_else(|| {
                    Some(PathBuf::from(env::var_os("ProgramFiles(x86)")?).join("Windows Kits/10"))
                })?;
            fs::read_dir(root.join("bin"))
                .ok()?
                .flatten()
                .map(|entry| entry.path().join("x64/rc.exe"))
                .filter(|path| path.is_file())
                .max()
        })
        .unwrap_or_else(|| PathBuf::from("rc.exe"));
    let status = Command::new(tool)
        .args(["/nologo", "/fo"])
        .arg(&res)
        .arg(rc)
        .status()
        .expect("Windows SDK resource compiler rc.exe required");
    assert!(status.success(), "Unable to build Popik resources");
    println!("cargo:rustc-link-arg-bin=popik={}", res.display());
}

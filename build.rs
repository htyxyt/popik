use std::{env, fs, path::PathBuf, process::Command};

fn main() {
    println!("cargo:rerun-if-changed=assets/popik.ico");
    println!("cargo:rerun-if-changed=Cargo.toml");
    println!("cargo:rerun-if-env-changed=RC");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let version = env!("CARGO_PKG_VERSION");
    let tuple = version.replace('.', ",");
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
   VALUE "ProductVersion", "{version}"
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

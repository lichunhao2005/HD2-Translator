use std::{
    env,
    path::{Path, PathBuf},
    process::Command,
};

fn find_rc() -> Option<PathBuf> {
    // 允许用环境变量显式指定 rc.exe。
    for key in ["RC_EXE", "RC"] {
        if let Some(p) = env::var_os(key).map(PathBuf::from) {
            if p.is_file() {
                return Some(p);
            }
        }
    }
    // 标准 Windows SDK 路径：优先取版本号最大的 x64 rc.exe。
    let mut found: Vec<PathBuf> = Vec::new();
    for key in ["ProgramFiles(x86)", "ProgramFiles"] {
        let Some(base) = env::var_os(key) else { continue };
        let bin = Path::new(&base).join("Windows Kits").join("10").join("bin");
        let Ok(entries) = std::fs::read_dir(&bin) else { continue };
        for entry in entries.flatten() {
            let candidate = entry.path().join("x64").join("rc.exe");
            if candidate.is_file() {
                found.push(candidate);
            }
        }
    }
    found.sort();
    found.pop()
}

fn main() {
    println!("cargo:rerun-if-changed=app.rc");
    println!("cargo:rerun-if-changed=assets/app.ico");
    println!("cargo:rerun-if-env-changed=RC_EXE");
    println!("cargo:rerun-if-env-changed=RC");

    let manifest = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let out = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
    let rc = find_rc().expect("未找到 rc.exe：请安装 Windows SDK，或通过环境变量 RC_EXE 指定 rc.exe");
    let res = out.join("app.res");
    let status = Command::new(&rc)
        .current_dir(&manifest)
        .arg("/nologo")
        .arg("/fo")
        .arg(&res)
        .arg("app.rc")
        .status()
        .unwrap_or_else(|e| panic!("无法运行 {}: {e}", rc.display()));
    assert!(status.success(), "rc.exe 编译 app.rc 失败：{status}");
    println!("cargo:rustc-link-arg-bins={}", res.display());
}

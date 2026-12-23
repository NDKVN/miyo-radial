use std::env;
use std::path::{Path, PathBuf};
use std::process::Command;

fn find_windres() -> PathBuf {
    let probe = Command::new("windres").arg("--version").output();
    if matches!(probe, Ok(out) if out.status.success()) {
        return PathBuf::from("windres");
    }
    let mingw = Path::new(r"C:\Program Files\CodeBlocks\MinGW\bin\windres.exe");
    if mingw.is_file() {
        return mingw.to_path_buf();
    }
    panic!("windres.exe not found in PATH or C:\\Program Files\\CodeBlocks\\MinGW\\bin\\windres.exe");
}

fn main() {
    println!("cargo:rerun-if-changed=assets/app.rc");
    println!("cargo:rerun-if-changed=assets/miyo.ico");
    println!("cargo:rerun-if-changed=assets/app.manifest");
    println!("cargo:rerun-if-changed=../scripts/pdf_to_word.py");
    println!("cargo:rerun-if-changed=../scripts/image_to_pdf.py");

    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR not set"));
    let obj_path = out_dir.join("app_res.o");
    let windres = find_windres();

    let output = Command::new(&windres)
        .args([
            "-I",
            "assets",
            "-F",
            "pe-x86-64",
            "-O",
            "coff",
            "-i",
            "assets/app.rc",
            "-o",
        ])
        .arg(&obj_path)
        .output()
        .expect("failed to invoke windres");

    if !output.status.success() {
        panic!(
            "windres failed ({}):\n{}",
            output.status,
            String::from_utf8_lossy(&output.stderr)
        );
    }

    println!("cargo:rustc-link-arg-bin=miyo-radial={}", obj_path.display());
}

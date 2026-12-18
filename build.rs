// Make a small Win32 icon resource. No image library is needed.
use std::{env, fs, path::PathBuf, process::Command};

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    for path in [
        ".build/studio/dpdfnet2_48khz_hr.onnx",
        ".build/studio/onnxruntime-win-x64-1.32.0/lib/onnxruntime.dll",
        ".build/studio/StudioNotices.txt",
    ] {
        println!("cargo:rerun-if-changed={path}");
        assert!(
            std::path::Path::new(path).is_file(),
            "Missing {path}. Run Get-ModelAssets.ps1 in PowerShell before building QuietWire."
        );
    }
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    // build.ps1 signs the Android app first. A Rust-only build can still run
    // with no Android SDK, but it will not offer offline APK export.
    println!("cargo:rerun-if-changed=dist/QuietWire.apk");
    let apk = std::path::Path::new("dist/QuietWire.apk");
    if apk.exists() {
        fs::copy(apk, out.join("QuietWire.apk")).unwrap();
    } else {
        fs::write(out.join("QuietWire.apk"), []).unwrap();
    }
    let mut ico = vec![0, 0, 1, 0, 1, 0, 64, 64, 0, 0, 1, 0, 32, 0];
    for n in [
        40u32 + 64 * 64 * 4 + 512,
        22,
        40,
        64,
        128,
        0x00200001,
        0,
        0,
        0,
        0,
        0,
        0,
    ] {
        ico.extend(n.to_le_bytes());
    }
    for y in 0i32..64 {
        for x in 0i32..64 {
            let d = |a: i32| (a - 31).abs();
            let bg = (d(x) - 17).max(0).pow(2) + (d(y) - 17).max(0).pow(2) < 14 * 14;
            let bar = [4, 11, 18, 8, 4]
                .iter()
                .enumerate()
                .any(|(i, h)| (x - 13 - i as i32 * 9).pow(2) + (d(y) - h).max(0).pow(2) <= 5);
            ico.extend(if bar {
                [104, 250, 192, 255]
            } else if bg {
                [20, 19, 17, 255]
            } else {
                [0, 0, 0, 0]
            });
        }
    }
    ico.extend([0u8; 512]);
    fs::write(out.join("app.ico"), ico).unwrap();
    fs::write(out.join("app.rc"), "1 ICON \"app.ico\"\n").unwrap();
    let kits =
        PathBuf::from(env::var_os("ProgramFiles(x86)").unwrap()).join(r"Windows Kits\10\bin");
    let rc = fs::read_dir(kits)
        .unwrap()
        .flatten()
        .map(|e| e.path().join(r"x64\rc.exe"))
        .filter(|p| p.is_file())
        .max()
        .expect("Windows SDK rc.exe required");
    assert!(Command::new(rc)
        .args(["/nologo", "app.rc"])
        .current_dir(&out)
        .status()
        .unwrap()
        .success());
    println!(
        "cargo:rustc-link-arg-bins={}",
        out.join("app.res").display()
    );
}

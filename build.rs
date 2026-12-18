use std::env;
use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=chromium_helper/obsidian_chromium_view.cpp");
    println!("cargo:rerun-if-changed=packaging/onyxhub.rc");
    println!("cargo:rerun-if-changed=packaging/onyxhub.ico");

    let target_os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if target_os == "windows" {
        embed_windows_icon();
        return;
    }
    if target_os != "linux" {
        return;
    }

    // Check if Qt6WebEngineWidgets development headers & libraries are installed.
    // When available, compile the sleek embedded Chromium helper binary right next to
    // `obsidian-chat` so Linux gets full Chromium WebRTC (Microsoft Teams voice/video calls!).
    // When absent (e.g. minimal CI containers), succeed silently so WebKitGTK fallback works.
    let Ok(cflags_out) = Command::new("pkg-config")
        .args(["--cflags", "Qt6WebEngineWidgets"])
        .output()
    else {
        return;
    };
    if !cflags_out.status.success() {
        return;
    }
    let Ok(libs_out) = Command::new("pkg-config")
        .args(["--libs", "Qt6WebEngineWidgets"])
        .output()
    else {
        return;
    };
    if !libs_out.status.success() {
        return;
    }

    let compiler = ["g++", "clang++"].into_iter().find(|cc| {
        Command::new(cc)
            .arg("--version")
            .output()
            .is_ok_and(|o| o.status.success())
    });
    let Some(cc) = compiler else {
        return;
    };

    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
    // Place `obsidian-chromium-view` inside target/<profile>/ right alongside `obsidian-chat`.
    // Walk up until we pass the `build` directory so this works across all Cargo layouts.
    let target_profile_dir = out_dir
        .ancestors()
        .find(|p| p.file_name().and_then(|n| n.to_str()) == Some("build"))
        .and_then(|p| p.parent())
        .map(PathBuf::from)
        .unwrap_or_else(|| out_dir.clone());
    let helper_bin = target_profile_dir.join("obsidian-chromium-view");

    let mut cmd = Command::new(cc);
    cmd.args([
        "-std=c++17",
        "-O2",
        "-fPIC",
        "chromium_helper/obsidian_chromium_view.cpp",
        "-o",
    ]);
    cmd.arg(&helper_bin);

    let cflags = String::from_utf8_lossy(&cflags_out.stdout);
    for tok in cflags.split_whitespace() {
        cmd.arg(tok);
    }
    let libs = String::from_utf8_lossy(&libs_out.stdout);
    for tok in libs.split_whitespace() {
        cmd.arg(tok);
    }

    match cmd.status() {
        Ok(st) if st.success() => {}
        Ok(st) => {
            println!(
                "cargo:warning=Could not compile optional Chromium helper (exit {st}); Linux will fall back to WebKitGTK."
            );
        }
        Err(err) => {
            println!(
                "cargo:warning=Could not invoke {cc} for optional Chromium helper ({err}); Linux will fall back to WebKitGTK."
            );
        }
    }
}

fn find_windows_rc_exe() -> Option<PathBuf> {
    if Command::new("rc.exe")
        .arg("/?")
        .output()
        .is_ok()
    {
        return Some(PathBuf::from("rc.exe"));
    }
    let kits_bin = PathBuf::from(r"C:\Program Files (x86)\Windows Kits\10\bin");
    let entries = std::fs::read_dir(&kits_bin).ok()?;
    let mut versions: Vec<PathBuf> = entries
        .filter_map(|e| e.ok().map(|entry| entry.path()))
        .filter(|p| p.is_dir())
        .collect();
    versions.sort();
    versions.reverse();
    for ver in versions {
        for arch in ["x64", "arm64", "x86"] {
            let candidate = ver.join(arch).join("rc.exe");
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

fn embed_windows_icon() {
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let packaging_dir = manifest_dir.join("packaging");
    let rc_file = packaging_dir.join("onyxhub.rc");
    let ico_file = packaging_dir.join("onyxhub.ico");
    if !rc_file.is_file() || !ico_file.is_file() {
        println!(
            "cargo:warning=Windows icon resource files missing under packaging/; building without embedded .exe icon."
        );
        return;
    }

    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
    let target_env = env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();

    if target_env == "msvc" {
        if let Some(rc_exe) = find_windows_rc_exe() {
            let res_path = out_dir.join("onyxhub.res");
            let status = Command::new(&rc_exe)
                .arg("/nologo")
                .arg("/I")
                .arg(&packaging_dir)
                .arg("/fo")
                .arg(&res_path)
                .arg(&rc_file)
                .status();
            match status {
                Ok(st) if st.success() && res_path.is_file() => {
                    println!("cargo:rustc-link-arg-bin=onyxhub={}", res_path.display());
                    return;
                }
                Ok(st) => {
                    println!("cargo:warning=rc.exe failed to compile Windows icon resource (exit {st}).");
                }
                Err(err) => {
                    println!("cargo:warning=Could not invoke rc.exe ({err}).");
                }
            }
        } else {
            println!("cargo:warning=Windows SDK rc.exe not found; building without embedded .exe icon.");
        }
        return;
    }

    // MinGW / GNU Windows target fallback via windres.
    let obj_path = out_dir.join("onyxhub_icon.o");
    for tool in ["windres", "x86_64-w64-mingw32-windres", "llvm-windres"] {
        let Ok(st) = Command::new(tool)
            .arg("-I")
            .arg(&packaging_dir)
            .arg("-O")
            .arg("coff")
            .arg(&rc_file)
            .arg("-o")
            .arg(&obj_path)
            .status()
        else {
            continue;
        };
        if st.success() && obj_path.is_file() {
            println!("cargo:rustc-link-arg-bin=onyxhub={}", obj_path.display());
            return;
        }
    }
    println!("cargo:warning=No Windows resource compiler (rc.exe / windres) found; building without embedded .exe icon.");
}

use std::env;
use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=assets/app.rc");
    println!("cargo:rerun-if-changed=assets/duck-icon.ico");

    let target_os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if target_os != "windows" {
        return;
    }

    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());
    let assets_dir = manifest_dir.join("assets");
    let rc_path = assets_dir.join("app.rc");
    let ico_path = assets_dir.join("duck-icon.ico");
    if !rc_path.exists() || !ico_path.exists() {
        return;
    }

    let target_env = env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
    if target_env == "gnu" {
        let obj_path = out_dir.join("app_res.o");
        let windres_candidates = [
            PathBuf::from("windres"),
            env::var_os("LOCALAPPDATA")
                .map(|p| PathBuf::from(p).join("winlibs\\mingw64\\bin\\windres.exe"))
                .unwrap_or_default(),
        ];

        for windres in windres_candidates {
            if windres.as_os_str().is_empty() {
                continue;
            }
            if let Ok(status) = Command::new(&windres)
                .arg("-I")
                .arg(&assets_dir)
                .arg(&rc_path)
                .arg("-O")
                .arg("coff")
                .arg("-o")
                .arg(&obj_path)
                .status()
            {
                if status.success() {
                    println!("cargo:rustc-link-arg-bin=desktop={}", obj_path.display());
                    return;
                }
            }
        }
        println!("cargo:warning=windres não encontrado; ícone do executável Windows não embutido.");
    } else if target_env == "msvc" {
        let res_path = out_dir.join("app_res.res");
        if let Ok(status) = Command::new("rc.exe")
            .arg("/nologo")
            .arg("/I")
            .arg(&assets_dir)
            .arg("/fo")
            .arg(&res_path)
            .arg(&rc_path)
            .status()
        {
            if status.success() {
                println!("cargo:rustc-link-arg-bin=desktop={}", res_path.display());
                return;
            }
        }
        println!("cargo:warning=rc.exe não encontrado; ícone do executável Windows não embutido.");
    }
}

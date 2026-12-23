//! Build checks and resources for the executable:
//!
//! * windows-gnullvm only: finds the import libraries made by
//!   `tools/make-import-libs.ps1` and stops with that command if one is missing.
//! * Windows: embeds the icon when a resource compiler can be found.

use std::env;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Keep in step with `-Libraries` in `tools/make-import-libs.ps1`.
const NEEDED: [&str; 3] = ["shell32", "gdi32", "advapi32"];
const ICON: &str = "../../assets/logo/manifold.ico";

fn var(name: &str) -> String {
    env::var(name).unwrap_or_default()
}

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rerun-if-env-changed=MF_RC");
    if var("CARGO_CFG_TARGET_OS") != "windows" {
        return;
    }
    let manifest = PathBuf::from(var("CARGO_MANIFEST_DIR"));
    if var("CARGO_CFG_TARGET_ENV") == "gnu" && var("CARGO_CFG_TARGET_ABI") == "llvm" {
        import_libraries(&manifest);
    }
    icon(&manifest);
}

fn import_libraries(manifest: &Path) {
    let target = var("TARGET");
    let dir = manifest.join("../../tools/implib").join(&target);
    let mut missing = Vec::new();
    for name in NEEDED {
        let file = dir.join(format!("lib{name}.a"));
        println!("cargo::rerun-if-changed={}", file.display());
        if !file.is_file() {
            missing.push(name);
        }
    }
    if missing.is_empty() {
        println!("cargo::rustc-link-search=native={}", dir.display());
    } else {
        println!(
            "cargo::error=import libraries missing for {target}: {}. Run `rustup component add \
             llvm-tools`, then `powershell -ExecutionPolicy Bypass -File \
             tools\\make-import-libs.ps1 -Target {target}` from the repository root.",
            missing.join(", ")
        );
    }
}

/// A resource compiler and how to call it.
enum Compiler {
    /// `rc.exe` or `llvm-rc`: writes a `.res` file.
    Rc(PathBuf),
    /// GNU `windres` or `llvm-windres`: writes an object file.
    WindRes(PathBuf),
}

fn compiler() -> Option<Compiler> {
    let classify = |path: PathBuf| {
        let name = path.file_stem()?.to_string_lossy().to_lowercase();
        Some(if name.contains("windres") {
            Compiler::WindRes(path)
        } else {
            Compiler::Rc(path)
        })
    };
    if let Some(chosen) = env::var_os("MF_RC") {
        return classify(PathBuf::from(chosen));
    }
    let names = [
        "llvm-rc.exe",
        "rc.exe",
        "llvm-windres.exe",
        "x86_64-w64-mingw32-windres.exe",
        "windres.exe",
    ];
    let path = env::var_os("PATH").unwrap_or_default();
    let folders: Vec<PathBuf> = env::split_paths(&path).chain(sdk_folders()).collect();
    names
        .iter()
        .flat_map(|name| folders.iter().map(move |f| f.join(name)))
        .find(|file| file.is_file())
        .and_then(classify)
}

/// The `bin\<version>\x64` folders of an installed Windows SDK, newest first.
fn sdk_folders() -> Vec<PathBuf> {
    let Some(programs) = env::var_os("ProgramFiles(x86)") else {
        return Vec::new();
    };
    let bin = PathBuf::from(programs).join("Windows Kits/10/bin");
    let mut versions: Vec<PathBuf> = std::fs::read_dir(bin)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path().join("x64"))
        .collect();
    versions.sort();
    versions.reverse();
    versions
}

fn icon(manifest: &Path) {
    let icon = manifest.join(ICON);
    println!("cargo::rerun-if-changed={}", icon.display());
    let Some(compiler) = compiler() else {
        println!(
            "cargo::warning=no Windows resource compiler found (rc.exe, llvm-rc or windres; set \
             MF_RC): manifold.exe is built without a file icon. The window icon is unaffected."
        );
        return;
    };
    if let Err(problem) = embed(&compiler, &icon) {
        println!("cargo::warning=the executable icon was not embedded: {problem}");
    }
}

fn embed(compiler: &Compiler, icon: &Path) -> Result<(), String> {
    if !icon.is_file() {
        return Err(format!("{} does not exist", icon.display()));
    }
    let out = PathBuf::from(var("OUT_DIR"));
    let script = out.join("icon.rc");
    let quoted = icon.display().to_string().replace('\\', "/");
    std::fs::write(&script, format!("1 ICON \"{quoted}\"\n")).map_err(|e| e.to_string())?;
    let (resource, status) = match compiler {
        Compiler::Rc(tool) => {
            let resource = out.join("icon.res");
            let status = Command::new(tool)
                .arg("/fo")
                .arg(&resource)
                .arg(&script)
                .status();
            (resource, status)
        }
        Compiler::WindRes(tool) => {
            let resource = out.join("icon.o");
            let status = Command::new(tool)
                .args(["-O", "coff", "-i"])
                .arg(&script)
                .arg("-o")
                .arg(&resource)
                .status();
            (resource, status)
        }
    };
    let status = status.map_err(|e| e.to_string())?;
    if !status.success() {
        return Err(format!("the resource compiler failed ({status})"));
    }
    println!("cargo::rustc-link-arg-bins={}", resource.display());
    Ok(())
}

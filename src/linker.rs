//! Invokes the OS system linker (`ld` / `cc`) to turn our generated `.o` file into a native executable.

use std::path::Path;
use std::process::Command;

use crate::codegen::Target;

pub fn link_object(
    obj_path: &Path,
    out_path: &Path,
    target: Target,
    link_libs: &[String],
) -> Result<(), String> {
    match target {
        Target::MacosX64 => link_macos(obj_path, out_path, link_libs),
        Target::LinuxX64 => link_linux(obj_path, out_path, link_libs),
    }
}

fn link_macos(obj_path: &Path, out_path: &Path, link_libs: &[String]) -> Result<(), String> {
    let sdk_path = detect_macos_sdk();

    let mut cmd = Command::new("/usr/bin/ld");
    cmd.arg("-arch")
        .arg("x86_64")
        .arg("-platform_version")
        .arg("macos")
        .arg("15.0.0")
        .arg("15.0.0")
        .arg("-syslibroot")
        .arg(&sdk_path)
        .arg("-lSystem");

    for lib in link_libs {
        cmd.arg(format!("-l{}", lib));
    }

    let output = cmd
        .arg("-o")
        .arg(out_path)
        .arg(obj_path)
        .output()
        .map_err(|e| format!("failed to execute /usr/bin/ld: {}", e))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!("linker (ld) failed:\n{}", stderr));
    }

    Ok(())
}

fn link_linux(obj_path: &Path, out_path: &Path, link_libs: &[String]) -> Result<(), String> {
    if !cfg!(target_os = "linux") {
        return Err(
            "Cross-linking Linux ELF executables with libc requires a Linux host. \
             Use `--target linux-x64 --emit-obj` for a .o file, or `--target linux-x64 --standalone` \
             for a zero-linker static ELF executable!"
                .to_string(),
        );
    }

    let mut cmd = Command::new("cc");
    cmd.arg(obj_path);
    for lib in link_libs {
        cmd.arg(format!("-l{}", lib));
    }
    let output = cmd
        .arg("-o")
        .arg(out_path)
        .output()
        .map_err(|e| format!("failed to execute cc: {}", e))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!("linker (cc) failed:\n{}", stderr));
    }

    Ok(())
}

fn detect_macos_sdk() -> String {
    if let Ok(out) = Command::new("xcrun").arg("--show-sdk-path").output() {
        if out.status.success() {
            let path = String::from_utf8_lossy(&out.stdout).trim().to_string();
            if !path.is_empty() {
                return path;
            }
        }
    }
    "/Library/Developer/CommandLineTools/SDKs/MacOSX.sdk".to_string()
}

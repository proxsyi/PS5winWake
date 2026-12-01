//! Embeds a `requireAdministrator` manifest into `wake_ps5.exe` only (not
//! `learn_ps5_target.exe`, which never touches the Bluetooth adapter and
//! doesn't need elevation).
//!
//! Without this, double-clicking wake_ps5.exe runs as a normal standard
//! user: the raw Bluetooth vendor IOCTL it needs fails with
//! ERROR_PRIVILEGE_NOT_HELD even for an Administrator account, because
//! Windows only grants the required SeLoadDriverPrivilege to processes
//! that are actually elevated. This manifest makes Windows show the UAC
//! elevation prompt automatically on launch; `windows_privileges` then
//! enables the privilege itself (present but disabled by default even
//! when elevated).
//!
//! Only wired up for the x86_64-pc-windows-gnu release target, which is
//! the only target this project ships binaries for. The
//! x86_64-pc-windows-msvc target is used here for `cargo check` only, and
//! this host has no Windows resource compiler for that toolchain.

use std::env;
use std::path::Path;

const MANIFEST_XML: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <trustInfo xmlns="urn:schemas-microsoft-com:asm.v3">
    <security>
      <requestedPrivileges>
        <requestedExecutionLevel level="requireAdministrator" uiAccess="false" />
      </requestedPrivileges>
    </security>
  </trustInfo>
</assembly>
"#;

fn main() {
    let target = env::var("TARGET").unwrap_or_default();
    if !target.contains("windows") || !target.contains("gnu") {
        return;
    }

    let windres = if target.starts_with("x86_64") {
        "x86_64-w64-mingw32-windres"
    } else if target.starts_with("i686") {
        "i686-w64-mingw32-windres"
    } else {
        println!(
            "cargo:warning=unrecognized windows-gnu target {target}; skipping manifest embed for wake_ps5.exe"
        );
        return;
    };

    let out_dir = env::var("OUT_DIR").expect("OUT_DIR set by cargo");
    let manifest_path = Path::new(&out_dir).join("wake_ps5.manifest");
    let rc_path = Path::new(&out_dir).join("wake_ps5.rc");
    let obj_path = Path::new(&out_dir).join("wake_ps5_manifest.o");

    if std::fs::write(&manifest_path, MANIFEST_XML).is_err() {
        println!(
            "cargo:warning=couldn't write manifest file; skipping manifest embed for wake_ps5.exe"
        );
        return;
    }
    let rc_contents = format!(
        "1 24 \"{}\"\n",
        manifest_path.display().to_string().replace('\\', "\\\\")
    );
    if std::fs::write(&rc_path, rc_contents).is_err() {
        println!("cargo:warning=couldn't write .rc file; skipping manifest embed for wake_ps5.exe");
        return;
    }

    let status = std::process::Command::new(windres)
        .arg(&rc_path)
        .arg("-O")
        .arg("coff")
        .arg("-o")
        .arg(&obj_path)
        .status();

    match status {
        Ok(status) if status.success() => {
            println!("cargo:rustc-link-arg-bin=wake_ps5={}", obj_path.display());
        }
        Ok(status) => {
            println!(
                "cargo:warning={windres} exited with {status}; wake_ps5.exe will not \
                 request elevation automatically \u{2014} right-click it and choose \
                 \"Run as administrator\" instead"
            );
        }
        Err(error) => {
            println!(
                "cargo:warning={windres} not found ({error}); wake_ps5.exe will not \
                 request elevation automatically \u{2014} right-click it and choose \
                 \"Run as administrator\" instead"
            );
        }
    }
}

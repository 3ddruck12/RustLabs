use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed=RUSTLABS_OBS_ROOT");

    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let runtime = env::var("RUSTLABS_OBS_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|_| manifest_dir.join("../../obs-dist/32.1.0"));
    println!("cargo:rerun-if-changed={}", runtime.display());

    let runtime = runtime.canonicalize().unwrap_or(runtime);
    if !runtime.join("obs.dll").is_file() {
        panic!(
            "OBS runtime not found at {}. Run scripts/fetch-obs.sh or scripts/fetch-obs.ps1 first.",
            runtime.display()
        );
    }

    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
    let profile_dir = out_dir
        .ancestors()
        .find(|ancestor| ancestor.file_name().is_some_and(|name| name == "build"))
        .and_then(|build_dir| build_dir.parent())
        .map(Path::to_path_buf)
        .expect("could not locate the Cargo profile directory from OUT_DIR");

    // An installer build copies the runtime in as real files. A junction would
    // make that copy write back into obs-dist, so release bundling skips them.
    let bundle = env::var("RUSTLABS_BUNDLE").ok().as_deref() == Some("1")
        || env::var("TAURI_CONFIG")
            .ok()
            .is_some_and(|config| config.contains("obs-dist/32.1.0"));
    stage_runtime(&runtime, &profile_dir, bundle).expect("failed to stage the OBS runtime");
    let deps = profile_dir.join("deps");
    fs::create_dir_all(&deps).expect("failed to create deps directory");
    stage_binaries(&runtime, &deps).expect("failed to stage OBS binaries next to test executables");
}

fn stage_runtime(runtime: &Path, profile_dir: &Path, bundle: bool) -> std::io::Result<()> {
    if bundle {
        // Drop junctions and hard links left by a dev build. Copying the
        // runtime onto those links fails with a sharing violation, and a
        // junction would write the copy back into obs-dist.
        clear_staged_runtime(runtime, profile_dir)?;
        return Ok(());
    }
    stage_binaries(runtime, profile_dir)?;
    for name in runtime_dirs() {
        let source = runtime.join(name);
        if source.is_dir() {
            junction(&profile_dir.join(name), &source)?;
        }
    }
    Ok(())
}

fn clear_staged_runtime(runtime: &Path, profile_dir: &Path) -> std::io::Result<()> {
    for name in runtime_dirs() {
        let path = profile_dir.join(name);
        if path.exists() {
            remove_link_or_dir(&path)?;
        }
    }
    for entry in fs::read_dir(runtime)? {
        let entry = entry?;
        if !entry.file_type()?.is_file() {
            continue;
        }
        let name = entry.file_name();
        if !is_runtime_binary(&name) {
            continue;
        }
        let staged = profile_dir.join(&name);
        if staged.is_file() {
            fs::remove_file(staged)?;
        }
    }
    Ok(())
}

fn remove_link_or_dir(path: &Path) -> std::io::Result<()> {
    let metadata = fs::symlink_metadata(path)?;
    if metadata.file_type().is_symlink() {
        // A junction or symlink. remove_dir detaches it and leaves the target.
        return fs::remove_dir(path).or_else(|_| fs::remove_file(path));
    }
    if metadata.is_dir() {
        return fs::remove_dir_all(path);
    }
    fs::remove_file(path)
}

fn runtime_dirs() -> [&'static str; 7] {
    [
        "data",
        "obs-plugins",
        "platforms",
        "styles",
        "iconengines",
        "imageformats",
        "locales",
    ]
}

fn is_runtime_binary(name: &std::ffi::OsStr) -> bool {
    Path::new(name)
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| {
            matches!(
                ext.to_ascii_lowercase().as_str(),
                "dll" | "exe" | "pak" | "bin" | "dat"
            )
        })
}

fn stage_binaries(runtime: &Path, destination: &Path) -> std::io::Result<()> {
    fs::create_dir_all(destination)?;
    for entry in fs::read_dir(runtime)? {
        let entry = entry?;
        let file_type = entry.file_type()?;
        if !file_type.is_file() {
            continue;
        }
        let name = entry.file_name();
        // CEF looks for pak/bin/dat files beside libcef.dll, which is staged next to the executable.
        if !is_runtime_binary(&name) {
            continue;
        }
        let target = destination.join(&name);
        if target.exists() {
            continue;
        }
        if fs::hard_link(entry.path(), &target).is_err() {
            fs::copy(entry.path(), &target)?;
        }
    }
    Ok(())
}

fn junction(link: &Path, target: &Path) -> std::io::Result<()> {
    if link.exists() {
        return Ok(());
    }
    if let Some(parent) = link.parent() {
        fs::create_dir_all(parent)?;
    }
    let link = strip_verbatim(&std::path::absolute(link)?);
    let target = strip_verbatim(&target.canonicalize()?);
    let command = format!("mklink /J \"{}\" \"{}\"", link.display(), target.display());
    let output = Command::new("cmd").arg("/C").arg(command).output()?;
    if output.status.success() {
        return Ok(());
    }
    // Junctions need both directories on the same local volume. Copy when the
    // Cargo target directory lives somewhere a junction cannot point out of.
    copy_dir_all(&target, &link)
}

fn strip_verbatim(path: &Path) -> PathBuf {
    let text = path.to_string_lossy();
    PathBuf::from(text.strip_prefix(r"\\?\").unwrap_or(&text))
}

fn copy_dir_all(source: &Path, destination: &Path) -> std::io::Result<()> {
    fs::create_dir_all(destination)?;
    for entry in fs::read_dir(source)? {
        let entry = entry?;
        let target = destination.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_dir_all(&entry.path(), &target)?;
        } else if fs::hard_link(entry.path(), &target).is_err() {
            fs::copy(entry.path(), &target)?;
        }
    }
    Ok(())
}

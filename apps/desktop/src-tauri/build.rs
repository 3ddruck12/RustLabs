fn main() {
    #[cfg(target_os = "linux")]
    for arg in [
        "-Wl,-rpath,$ORIGIN",
        "-Wl,-rpath,$ORIGIN/..",
        "-Wl,-rpath,$ORIGIN/obs-plugins/64bit",
        "-Wl,-rpath,$ORIGIN/../lib/rustlabs-obs",
        "-Wl,-rpath,$ORIGIN/../lib",
    ] {
        println!("cargo:rustc-link-arg={arg}");
    }
    tauri_build::build()
}

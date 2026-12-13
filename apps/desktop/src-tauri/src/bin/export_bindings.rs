fn main() {
    if let Err(err) = rustlabs_desktop::export_bindings() {
        eprintln!("could not export the TypeScript bindings: {err}");
        std::process::exit(1);
    }
}

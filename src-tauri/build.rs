fn main() {
    let attributes =
        tauri_build::Attributes::new().app_manifest(tauri_build::AppManifest::new().commands(&[
            "cogx_ipc",
            "cogx_ipc_open",
            "cogx_eval_script",
        ]));
    if let Err(error) = tauri_build::try_build(attributes) {
        eprintln!("tauri build script failed: {error}");
        std::process::exit(1);
    }
}

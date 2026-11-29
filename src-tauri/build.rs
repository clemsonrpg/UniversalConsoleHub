fn main() {
    if std::env::var("PROFILE").as_deref() == Ok("release") && tauri_build::is_dev() {
        println!(
            "cargo:warning=Release build compiled WITHOUT `--features custom-protocol`: WebView will try to open devUrl (http://127.0.0.1:1420) instead of embedded `dist/` assets. Build standalone binaries with `cargo build --release --features custom-protocol` or `npm run tauri -- build`."
        );
    }
    tauri_build::build()
}

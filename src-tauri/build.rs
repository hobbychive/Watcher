fn main() {
    println!("cargo:rerun-if-env-changed=WATCHER_UPDATE_URL");
    println!("cargo:rerun-if-env-changed=WATCHER_UPDATE_PUBLIC_KEY");
    #[cfg(feature = "desktop")]
    tauri_build::build()
}

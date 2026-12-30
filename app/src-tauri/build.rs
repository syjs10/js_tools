fn main() {
    println!("cargo:rerun-if-env-changed=JSTOOLS_BUILD_ID");
    println!("cargo:rustc-env=JSTOOLS_BUILD_ID={}", std::env::var("JSTOOLS_BUILD_ID").unwrap_or_else(|_| "local".into()));
    tauri_build::build()
}

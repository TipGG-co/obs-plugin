fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    // libobs is already loaded in the process that loads the plugin, so its symbols are left for then.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        println!("cargo:rustc-link-arg=-Wl,-undefined,dynamic_lookup");
    }
}

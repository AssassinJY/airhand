fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        let finder = "src/clipfiles/macos/finder.m";
        println!("cargo:rerun-if-changed={finder}");
        cc::Build::new()
            .flag("-fobjc-arc")
            .file(finder)
            .compile("airhand_finder");
        println!("cargo:rustc-link-lib=framework=CoreServices");
        println!("cargo:rustc-link-lib=framework=AppKit");
    }
}

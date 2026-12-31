fn main() {
    #[cfg(target_os = "macos")]
    {
        println!("cargo:rerun-if-changed=src/permission_guide.m");
        cc::Build::new()
            .file("src/permission_guide.m")
            .flag("-fobjc-arc")
            .compile("permission_guide");
        println!("cargo:rustc-link-lib=framework=AVFoundation");
        println!("cargo:rustc-link-lib=framework=AppKit");
    }
    tauri_build::build();
}

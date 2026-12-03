fn main() {
    // Icon, manifest and version information (SPEC 5.6, D28).
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        println!("cargo:rerun-if-changed=res/bavel.rc");
        println!("cargo:rerun-if-changed=res/bavel.manifest");
        println!("cargo:rerun-if-changed=res/bavel.ico");
        println!("cargo:rerun-if-changed=res/bavel-off.ico");
        println!("cargo:rerun-if-changed=res/bavel-warn.ico");
        embed_resource::compile("res/bavel.rc", embed_resource::NONE)
            .manifest_optional()
            .expect("compile resources");
    }
}

fn main() {
    println!("cargo:rerun-if-changed=assets/app.manifest");
    println!("cargo:rerun-if-changed=assets/dockview.ico");
    println!("cargo:rerun-if-changed=assets/dockview.rc");

    #[cfg(target_os = "windows")]
    {
        embed_resource::compile("assets/dockview.rc", embed_resource::NONE)
            .manifest_required()
            .expect("failed to compile Windows resource (app.manifest + dockview.ico)");
    }
}

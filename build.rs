fn main() {
    println!("cargo:rerun-if-changed=rustynotes.rc");
    println!("cargo:rerun-if-changed=assets/rustynotes.ico");
    embed_resource::compile("rustynotes.rc", embed_resource::NONE)
        .manifest_required()
        .unwrap();
}

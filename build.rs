fn main() {
    println!("cargo:rerun-if-changed=rustynotes.rc");
    println!("cargo:rerun-if-changed=assets/rustynotes.ico");
    let version = env!("CARGO_PKG_VERSION");
    let macros = [
        format!("APP_VERSION={version}"),
        format!("APP_VERSION_NUM={},0", version.replace('.', ",")),
    ];
    embed_resource::compile("rustynotes.rc", macros)
        .manifest_required()
        .unwrap();
}

//! Puts the icon, the version and the manifest into the exe.
fn main() {
    println!("cargo:rerun-if-changed=res");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let part = |n: &str| std::env::var(format!("CARGO_PKG_VERSION_{n}")).unwrap_or_else(|_| "0".into());
    let version = format!("HDX_VERSION={},{},{},0", part("MAJOR"), part("MINOR"), part("PATCH"));
    embed_resource::compile("res/app.rc", [version.as_str()]).manifest_required().expect("the resources (res/app.rc)");
}

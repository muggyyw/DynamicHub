fn main() {
    println!("cargo:rerun-if-changed=app.rc");
    println!("cargo:rerun-if-changed=app.manifest");
    println!("cargo:rerun-if-changed=../../.git/logs/HEAD");
    println!("cargo:rerun-if-changed=../../assets/app.ico");
    let date = std::process::Command::new("git")
        .args(["log", "-1", "--format=%h %cs"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
        .unwrap_or_else(|| "local".into());
    println!("cargo:rustc-env=BUILD_INFO={date}");
    if std::env::var("CARGO_CFG_WINDOWS").is_ok() {
        // The version is kept in one place, Cargo.toml.
        let v = std::env::var("CARGO_PKG_VERSION").unwrap();
        let here = std::env::var("CARGO_MANIFEST_DIR").unwrap().replace('\\', "/");
        let rc = std::fs::read_to_string("app.rc").unwrap()
            .replace("1.0.0", &v)
            .replace("1,0,0,0", &format!("{},0", v.replace('.', ",")))
            .replace("../../assets/", &format!("{here}/../../assets/"))
            .replace("app.manifest", &format!("{here}/app.manifest"));
        let out = std::path::Path::new(&std::env::var("OUT_DIR").unwrap()).join("app.rc");
        std::fs::write(&out, rc).unwrap();
        embed_resource::compile(out, embed_resource::NONE).manifest_required().unwrap();
    }
}

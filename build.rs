use std::{env, path::PathBuf, process::Command};

fn main() {
    println!("cargo:rerun-if-changed=assets/ram.gresource.xml");
    println!("cargo:rerun-if-changed=assets/ram-linux.svg");
    let target = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("ram.gresource");
    let result = Command::new("glib-compile-resources")
        .args([
            "--sourcedir",
            "assets",
            "assets/ram.gresource.xml",
            "--target",
        ])
        .arg(target)
        .status()
        .expect("Install glib-compile-resources to build Evanovar RAM");
    assert!(result.success(), "Failed to compile the application icon");
}

fn main() {
    println!("cargo:rerun-if-changed=assets/lumo.ico");
    if std::env::var("TARGET").unwrap() == "x86_64-pc-windows-gnu" {
        use std::{path::PathBuf, process::Command};
        let dir = PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
        std::fs::write(dir.join("app.rc"), "1 ICON \"assets/lumo.ico\"\n").unwrap();
        let res = dir.join("icon.o");
        assert!(Command::new("x86_64-w64-mingw32-windres")
            .arg(dir.join("app.rc"))
            .args(["-O", "coff", "-o"])
            .arg(&res)
            .status()
            .unwrap()
            .success());
        println!("cargo:rustc-link-arg-bin=lumo={}", res.display());
    }
}

fn main() {
    if std::env::var("TARGET").unwrap() == "x86_64-pc-windows-gnu" {
        println!("cargo:rerun-if-changed=mingw.ld");
        println!(
            "cargo:rustc-link-arg=-Wl,-T,{}/mingw.ld",
            env!("CARGO_MANIFEST_DIR")
        );
    }
}

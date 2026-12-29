fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=src/assets/zephyr.ico");
    match std::env::var("CARGO_CFG_TARGET_OS").as_deref() {
        #[cfg(windows)]
        Ok("windows") => winresource::WindowsResource::new().set_icon("src/assets/zephyr.ico").set("ProductName", "Zephyr").set("FileDescription", "Zephyr").compile().expect("the icon can be added"),
        Ok("linux") => println!("cargo:rustc-link-arg-bins=-Wl,-rpath,$ORIGIN"),
        Ok("macos") => println!("cargo:rustc-link-arg-bins=-Wl,-rpath,@executable_path/../Frameworks"),
        _ => {}
    }
}

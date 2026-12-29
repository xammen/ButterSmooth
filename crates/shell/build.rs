//! Gives the program its icon, its manifest and what Explorer says about it.
fn main() {
    println!("cargo:rerun-if-changed=res");
    // The whole program lies on the stack once while it starts, and that nearly fills the megabyte Windows gives by itself. More of it
    // is only an address until it is used.
    let msvc = std::env::var("CARGO_CFG_TARGET_ENV").is_ok_and(|e| e == "msvc");
    println!("cargo:rustc-link-arg-bins={}", if msvc { "/STACK:4194304" } else { "-Wl,--stack,4194304" });
    // Windows looks for the libraries a program names next to the program first, and people start this one from the folder where their
    // browser puts everything. So it says that all of them are those of Windows (LOAD_LIBRARY_SEARCH_SYSTEM32). `tools/exe.mjs` checks it.
    println!("cargo:rustc-link-arg-bins={}", if msvc { "/DEPENDENTLOADFLAG:0x800" } else { "-Wl,-Xlink=-dependentloadflag:0x800" });
    let mut r = winresource::WindowsResource::new();
    r.set_icon("res/buttersmooth.ico")
        .set_manifest_file("res/buttersmooth.manifest")
        .set("ProductName", "ButterSmooth")
        .set("FileDescription", "ButterSmooth")
        .set("CompanyName", "ButterSmooth")
        .set("OriginalFilename", "ButterSmooth.exe")
        .set("InternalName", "ButterSmooth")
        .set("LegalCopyright", "fursonek and the contributors of Smooth and ButterSmooth, GPL-3.0");
    if let Err(e) = r.compile() {
        // The program works without it, for those who build without the resource compiler.
        println!("cargo:warning=no icon: {e}");
    }
}

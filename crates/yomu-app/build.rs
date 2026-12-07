fn main() {
    println!("cargo:rerun-if-changed=../../assets/icon.ico");

    #[cfg(target_os = "windows")]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("../../assets/icon.ico");
        res.set("FileDescription", "Desk Rust");
        res.set("ProductName", "Desk Rust");
        res.set("OriginalFilename", "desk_rust.exe");
        res.set(
            "LegalCopyright",
            "Copyright (c) 2026 Desk Rust Contributors",
        );
        if let Err(err) = res.compile() {
            eprintln!("cargo:warning=Failed to compile Windows resources: {err}");
        }
    }
}

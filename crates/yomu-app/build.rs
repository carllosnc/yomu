fn main() {
    println!("cargo:rerun-if-changed=../../assets/icon.ico");

    #[cfg(target_os = "windows")]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("../../assets/icon.ico");
        res.set("FileDescription", "Yomu");
        res.set("ProductName", "Yomu");
        res.set("OriginalFilename", "yomu.exe");
        res.set("LegalCopyright", "Copyright (c) 2026 Yomu Contributors");
        if let Err(err) = res.compile() {
            eprintln!("cargo:warning=Failed to compile Windows resources: {err}");
        }
    }
}

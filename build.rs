fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    #[cfg(windows)]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/icon.ico")
            .set("ProductName", "RustKanKan")
            .set("FileDescription", "RustKanKan 看图")
            .set("CompanyName", "大佬AI论坛")
            .set("LegalCopyright", "Copyright (c) 2026 大佬AI论坛");
        if let Err(e) = res.compile() {
            println!("cargo:warning=程序图标未能写入：{e}");
        }
    }
}

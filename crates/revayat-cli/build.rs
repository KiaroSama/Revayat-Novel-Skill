fn main() -> std::io::Result<()> {
    #[cfg(windows)]
    {
        println!("cargo:rerun-if-changed=assets/Logo.ico");
        winresource::WindowsResource::new()
            .set_icon("assets/Logo.ico")
            .set("CompanyName", "Kiaro Sama")
            .set("ProductName", "Revayat Novel")
            .set("FileDescription", "Revayat Novel")
            .set("Comments", env!("CARGO_PKG_REPOSITORY"))
            .compile()?;
    }
    Ok(())
}

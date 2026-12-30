fn main() {
    const PRODUCT: &str = "框个图";
    println!("cargo:rustc-env=HIGLO_PRODUCT_NAME={PRODUCT}");
    println!("cargo:rerun-if-changed=design/assets/HigloCapture.ico");
    println!("cargo:rerun-if-changed=build.rs");
    winresource::WindowsResource::new()
        .set_icon("design/assets/HigloCapture.ico")
        .set("ProductName", PRODUCT)
        .set("FileDescription", &format!("{PRODUCT} · 截图与标注"))
        .set("OriginalFilename", "HigloCapture.exe")
        .compile()
        .expect("Windows SDK resource compiler");
}

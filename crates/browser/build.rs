fn main() {
    println!("cargo:rerun-if-changed=assets");
    let mut resource = winresource::WindowsResource::new();
    resource.set_icon("assets/dust.ico");
    resource.set("ProductName", "Dust");
    resource.set("FileDescription", "Dust");
    resource.set_manifest_file("assets/browser.manifest");
    resource.compile().expect("the Windows resources should compile");
}

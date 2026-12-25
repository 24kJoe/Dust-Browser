fn main() {
    println!("cargo:rerun-if-changed=assets");
    let mut resource = winresource::WindowsResource::new();
    resource.set_icon("assets/browser.ico");
    resource.set("ProductName", "Browser");
    resource.set("FileDescription", "Browser");
    resource.set_manifest_file("assets/browser.manifest");
    resource.compile().expect("the Windows resources should compile");
}

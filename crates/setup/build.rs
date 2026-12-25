fn main() {
    println!("cargo:rerun-if-changed=../browser/assets");
    let mut resource = winresource::WindowsResource::new();
    resource.set_icon("../browser/assets/dust.ico");
    resource.set("ProductName", "Dust");
    resource.set("FileDescription", "Dust Setup");
    // Without this Windows would ask for an administrator, only because of the name.
    resource.set_manifest_file("../browser/assets/browser.manifest");
    resource.compile().expect("the Windows resources should compile");
}

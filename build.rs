//! Windows only: embeds the icon and version info into the .exe (replaces app.rc.in).

fn main() {
    println!("cargo:rerun-if-changed=resources/icons/app.ico");
    println!("cargo:rerun-if-changed=build.rs");

    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let mut resource = winresource::WindowsResource::new();
    resource
        .set_icon("resources/icons/app.ico")
        .set("FileDescription", "Simple Injector")
        .set("InternalName", "SimpleInjector")
        .set("OriginalFilename", "SimpleInjector.exe")
        .set("ProductName", "Simple Injector");
    if let Err(error) = resource.compile() {
        println!("cargo:warning=could not embed the Windows resources: {error}");
    }
}

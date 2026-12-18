//! On Windows, embed the application icon and version details in the
//! executable, so Explorer, the taskbar and the installer's shortcuts show
//! noirMail's icon. Other platforms take their icon from the package.

fn main() {
    println!("cargo:rerun-if-changed=../packaging/windows/noirmail.ico");
    #[cfg(windows)]
    {
        let mut resource = winresource::WindowsResource::new();
        resource.set_icon("../packaging/windows/noirmail.ico");
        resource.set("ProductName", "noirMail");
        resource.set("FileDescription", "noirMail");
        resource
            .compile()
            .expect("embed the Windows icon and version resource");
    }
}

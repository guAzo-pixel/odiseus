//! What Windows reads of the program: that it needs the administrator, and who it is.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=odiseus.ico");
    for name in ["SIZE", "SHA256", "URL"] {
        println!("cargo:rerun-if-env-changed=ODISEUS_IMAGE_{name}");
    }
    let is = |name: &str, what: &str| std::env::var(name).is_ok_and(|v| v == what);
    if !is("CARGO_CFG_TARGET_OS", "windows") {
        return;
    }
    if is("CARGO_CFG_TARGET_ENV", "msvc") {
        // Its libraries come only from Windows, and not from the folder of the downloads.
        println!("cargo:rustc-link-arg-bins=/DEPENDENTLOADFLAG:0x800");
    }
    let mut about = winresource::WindowsResource::new();
    about
        .set_icon("odiseus.ico")
        .set("ProductName", "Odiseus")
        .set("FileDescription", "Odiseus")
        .set("LegalCopyright", "AGPL-3.0-or-later");
    // Tests and trials do not ask for it.
    let level = if is("PROFILE", "release") {
        "requireAdministrator"
    } else {
        "asInvoker"
    };
    about.set_manifest(&format!(
        r#"<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
<trustInfo xmlns="urn:schemas-microsoft-com:asm.v3"><security><requestedPrivileges>
<requestedExecutionLevel level="{level}" uiAccess="false"/>
</requestedPrivileges></security></trustInfo>
<compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1"><application>
<supportedOS Id="{{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}}"/>
</application></compatibility>
</assembly>"#
    ));
    if let Err(e) = about.compile() {
        // Without it, it would open without permission and fail later.
        panic!("the resources of the program: {e}");
    }
}

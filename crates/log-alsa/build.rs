// Example custom build script.
fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("linux") {
        return;
    }

    let file = "src/alsa_error_handler.c";
    // Tell Cargo that if the given file changes, to rerun this build script.
    println!("cargo::rerun-if-changed={file}");
    // Use the `cc` crate to build a C file and statically link it.
    cc::Build::new().file(file).compile("alsa_error_handler");
}

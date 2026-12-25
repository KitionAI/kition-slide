//! Puts the files the kit brings (`resources.lock.json`) beside the program built here, so a test, or
//! a person who starts it, has them with no host. No file is compiled in.
fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    kition_resources::place_beside_program(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."));
}

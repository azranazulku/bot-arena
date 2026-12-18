//! Lets the linker find the linker script, which is shared with the C SDK.

fn main() {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../c");
    println!("cargo:rustc-link-search={dir}");
    println!("cargo:rerun-if-changed={dir}/link.ld");
}

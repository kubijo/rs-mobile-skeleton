//! Generates the Swift and Kotlin bindings.
//!
//! Kept in the workspace rather than installed, so the generator and the core cannot end up on
//! different versions of `UniFFI`.

fn main() {
    uniffi::uniffi_bindgen_main();
}

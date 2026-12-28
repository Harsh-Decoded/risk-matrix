//! The migrations are compiled in, and a new file among them is no change that cargo would notice by itself.
fn main() {
    println!("cargo:rerun-if-changed=../../../migrations");
}

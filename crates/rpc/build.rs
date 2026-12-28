// protox compiles the .proto files in Rust, so no protoc program is needed.
fn main() -> Result<(), Box<dyn std::error::Error>> {
    println!("cargo:rerun-if-changed=proto");
    let files =
        protox::compile(["node/v1/node.proto", "positions/v1/positions.proto", "prices/v1/prices.proto"], ["proto"])?;
    tonic_prost_build::configure().compile_fds(files)?;
    Ok(())
}

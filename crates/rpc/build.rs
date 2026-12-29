// protox compiles the .proto files in Rust, so no protoc program is needed.
fn main() -> Result<(), Box<dyn std::error::Error>> {
    println!("cargo:rerun-if-changed=proto");
    let files = [
        "live/v1/live.proto",
        "margins/v1/margins.proto",
        "node/v1/node.proto",
        "positions/v1/positions.proto",
        "prices/v1/prices.proto",
    ];
    let files = protox::compile(files, ["proto"])?;
    tonic_prost_build::configure().compile_fds(files)?;
    Ok(())
}

// protox compiles the .proto files in Rust, so no protoc program is needed.
fn main() -> Result<(), Box<dyn std::error::Error>> {
    println!("cargo:rerun-if-changed=proto");
    let files = [
        "live/v1/live.proto",
        "margins/v1/margins.proto",
        "node/v1/node.proto",
        "positions/v1/positions.proto",
        "prices/v1/prices.proto",
        "scenarios/v1/scenarios.proto",
    ];
    let files = protox::compile(files, ["proto"])?;
    // the web program passes live figures on to the browsers as JSON
    tonic_prost_build::configure()
        .type_attribute(".live.v1", "#[derive(serde::Serialize)]")
        .type_attribute(".live.v1.Position", "#[serde(into = \"super::PositionLine\")]")
        // pages ask for these by themselves
        .field_attribute(".live.v1.Update.alerts", "#[serde(skip)]")
        .field_attribute(".live.v1.Update.bans", "#[serde(skip)]")
        .field_attribute(".live.v1.Update.index_options", "#[serde(skip)]")
        .compile_fds(files)?;
    Ok(())
}

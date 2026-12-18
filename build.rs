use std::error::Error;

fn main() -> Result<(), Box<dyn Error>> {
    // Find the vendored Protocol Buffers compiler.
    let protoc_path = protoc_bin_vendored::protoc_bin_path()?;

    // Tell the Protobuf generator which compiler to use.
    let mut config = tonic_prost_build::Config::new();
    config.protoc_executable(protoc_path);

    // Generate Rust messages and gRPC client/server code.
    tonic_prost_build::configure().compile_with_config(
        config,
        &["proto/monitoring.proto"],
        &["proto"],
    )?;

    println!("cargo:rerun-if-changed=proto/monitoring.proto");

    Ok(())
}

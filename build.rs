fn main() -> Result<(), Box<dyn std::error::Error>> {
    tonic_build::compile_protos("detee-shared/proto/manager_protobuf.proto")?;

    Ok(())
}

use std::path::{Path, PathBuf};

/// Collect all proto files recursively from the given directory.
/// Returns a sorted list of all `.proto` files found.
/// And emit `cargo:rerun-if-changed` instructions for each `.proto` file found.
///
/// We need to do this as `tonic_prost_build` does not emit those instructions,
/// and we need to explicitly pass every file to be compiled instead of a directory.
fn collect_proto_files(directory: &Path) -> std::io::Result<Vec<PathBuf>> {
    let mut files = Vec::new();

    for entry in std::fs::read_dir(directory)? {
        let path = entry?.path();
        if path.is_dir() {
            files.extend(collect_proto_files(&path)?);
        } else if path
            .extension()
            .is_some_and(|extension| extension == "proto")
        {
            println!("cargo::rerun-if-changed={}", path.display());
            files.push(path);
        }
    }

    files.sort();
    Ok(files)
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let include_dir = PathBuf::from("proto");

    // Watching the directory detects newly added and removed proto files.
    println!("cargo::rerun-if-changed={}", include_dir.display());
    let files = collect_proto_files(&include_dir)?;

    tonic_prost_build::configure().compile_protos(&files, &[include_dir])?;

    Ok(())
}

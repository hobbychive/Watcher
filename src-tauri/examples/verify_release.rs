//! Verify the exact bytes and signed version of locally built Tauri updates.
//! This command only reads the public key, artifacts and their .sig sidecars.
use base64::{engine::general_purpose::STANDARD, Engine};
use minisign_verify::{PublicKey, Signature};
use std::{
    error::Error,
    fs,
    path::{Path, PathBuf},
};

fn decode(path: &Path) -> Result<String, Box<dyn Error>> {
    Ok(String::from_utf8(
        STANDARD.decode(fs::read_to_string(path)?.trim())?,
    )?)
}

fn verify(key: &PublicKey, artifact: &Path) -> Result<(), Box<dyn Error>> {
    let mut sidecar = artifact.as_os_str().to_owned();
    sidecar.push(".sig");
    let sig = Signature::decode(&decode(Path::new(&sidecar))?)?;
    let bytes = fs::read(artifact)?;
    key.verify(&bytes, &sig, true)?;
    let comment = sig.trusted_comment();
    let version = comment.split('\t').find_map(|f| f.strip_prefix("version:"));
    if version != Some(env!("CARGO_PKG_VERSION")) {
        return Err("Missing or incorrect signed release version".into());
    }
    let name = artifact
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or("Invalid file name")?;
    if !comment
        .split('\t')
        .any(|f| f.strip_prefix("file:") == Some(name))
    {
        return Err("Incorrect signed release filename".into());
    }
    println!(
        "Verified {name} v{} ({} bytes)",
        env!("CARGO_PKG_VERSION"),
        bytes.len()
    );
    Ok(())
}

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    if args.len() < 2 {
        return Err("Usage: verify_release PUBLIC_KEY ARTIFACT...".into());
    }
    let key = PublicKey::decode(&decode(&args[0])?)?;
    for artifact in &args[1..] {
        verify(&key, artifact)?;
    }
    Ok(())
}

use flate2::Compression;
use flate2::write::GzEncoder;
use std::env;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process;

fn main() {
    println!("cargo:rerun-if-env-changed=PARSELTongue_BUNDLE_CBM_PATH");
    println!("cargo:rerun-if-env-changed=PARSELTongue_BUNDLE_RA_PATH");

    if env::var_os("CARGO_FEATURE_BUNDLE_VENDOR_BINS").is_none() {
        return;
    }

    if let Err(err) = bundle_companions() {
        eprintln!("parseltongue bundle-vendor-bins build error: {err}");
        process::exit(1);
    }
}

fn bundle_companions() -> Result<(), String> {
    let out_dir = PathBuf::from(
        env::var_os("OUT_DIR").ok_or_else(|| "OUT_DIR is not set by Cargo".to_string())?,
    );

    let cbm_src = required_binary_path("PARSELTongue_BUNDLE_CBM_PATH")?;
    let ra_src = required_binary_path("PARSELTongue_BUNDLE_RA_PATH")?;

    println!("cargo:rerun-if-changed={}", cbm_src.display());
    println!("cargo:rerun-if-changed={}", ra_src.display());

    let cbm_hash = compress_and_hash(&cbm_src, &out_dir.join("cbm.bin.gz"))?;
    let ra_hash = compress_and_hash(&ra_src, &out_dir.join("ra.bin.gz"))?;

    let manifest = format!(
        "pub const EMBEDDED_CBM_GZ: &[u8] = include_bytes!(concat!(env!(\"OUT_DIR\"), \"/cbm.bin.gz\"));\n\
         pub const EMBEDDED_CBM_HASH: &str = \"{cbm_hash:016x}\";\n\
         pub const EMBEDDED_RA_GZ: &[u8] = include_bytes!(concat!(env!(\"OUT_DIR\"), \"/ra.bin.gz\"));\n\
         pub const EMBEDDED_RA_HASH: &str = \"{ra_hash:016x}\";\n"
    );

    fs::write(out_dir.join("embedded_companions.rs"), manifest)
        .map_err(|e| format!("failed writing embedded_companions.rs: {e}"))?;
    Ok(())
}

fn required_binary_path(env_key: &str) -> Result<PathBuf, String> {
    let raw = env::var_os(env_key).ok_or_else(|| {
        format!("{env_key} must be set when compiling with `--features bundle-vendor-bins`")
    })?;
    let path = PathBuf::from(raw);
    if !path.is_file() {
        return Err(format!(
            "{env_key} points to non-existent file: {}",
            path.display()
        ));
    }
    Ok(path)
}

fn compress_and_hash(src: &Path, dst: &Path) -> Result<u64, String> {
    let mut input =
        File::open(src).map_err(|e| format!("failed opening {}: {e}", src.display()))?;
    let out_file =
        File::create(dst).map_err(|e| format!("failed creating {}: {e}", dst.display()))?;
    let mut encoder = GzEncoder::new(out_file, Compression::fast());

    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    let mut buf = vec![0u8; 256 * 1024];
    loop {
        let n = input
            .read(&mut buf)
            .map_err(|e| format!("failed reading {}: {e}", src.display()))?;
        if n == 0 {
            break;
        }
        for &b in &buf[..n] {
            hash ^= u64::from(b);
            hash = hash.wrapping_mul(0x0100_0000_01b3);
        }
        encoder
            .write_all(&buf[..n])
            .map_err(|e| format!("failed compressing {}: {e}", dst.display()))?;
    }

    encoder
        .finish()
        .map_err(|e: io::Error| format!("failed finalizing {}: {e}", dst.display()))?;
    Ok(hash)
}

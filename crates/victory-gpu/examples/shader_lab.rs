//! Small DXC lab for host-owned HLSL experiments.
//!
//! Usage on Windows:
//! shader_lab <source.hlsl> <entry> <profile> <output-directory>
//!
//! The compiler is selected by VICTORY_DXC; the validator may be selected by
//! VICTORY_DXIL_VALIDATOR. No PATH or global installation is changed.

use std::error::Error;
use std::path::{Path, PathBuf};
use std::process::Command;

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args_os().skip(1);
    let source = PathBuf::from(args.next().ok_or("missing HLSL source")?);
    let entry = args.next().ok_or("missing entry point")?;
    let profile = args.next().ok_or("missing shader profile")?;
    let output = PathBuf::from(args.next().ok_or("missing output directory")?);
    let dxc = std::env::var_os("VICTORY_DXC").ok_or("VICTORY_DXC is not set")?;
    let validator = std::env::var_os("VICTORY_DXIL_VALIDATOR")
        .map(PathBuf::from)
        .or_else(|| Path::new(&dxc).parent().map(|p| p.join("dxv.exe")));
    std::fs::create_dir_all(&output)?;

    let stem = source
        .file_stem()
        .and_then(|name| name.to_str())
        .ok_or("source has no UTF-8 stem")?;
    let mut reports = Vec::new();
    for (label, optimization) in [("o0", "-O0"), ("o3", "-O3")] {
        let dxil = output.join(format!("{stem}-{label}.dxil"));
        let assembly = output.join(format!("{stem}-{label}.txt"));
        let status = Command::new(&dxc)
            .args(["-nologo", "-T"])
            .arg(&profile)
            .args(["-E"])
            .arg(&entry)
            .arg(optimization)
            .args(["-Fo"])
            .arg(&dxil)
            .args(["-Fc"])
            .arg(&assembly)
            .arg(&source)
            .status()?;
        if !status.success() {
            return Err(format!("DXC failed for {label}").into());
        }
        if let Some(validator) = validator.as_ref().filter(|path| path.is_file()) {
            let status = Command::new(validator).arg(&dxil).status()?;
            if !status.success() {
                return Err(format!("DXIL validation failed for {label}").into());
            }
        }
        let bytes = std::fs::read(&dxil)?;
        let text = std::fs::read_to_string(&assembly)?;
        let instructions = text
            .lines()
            .filter(|line| line.starts_with("  %") || line.starts_with("  call"))
            .count();
        let hash = blake3::hash(&bytes).to_hex().to_string();
        println!(
            "{label}: bytes={} blake3={hash} instructions={instructions} dxil={} assembly={}",
            bytes.len(),
            dxil.display(),
            assembly.display()
        );
        reports.push(bytes);
    }
    let differing = reports[0]
        .iter()
        .zip(&reports[1])
        .filter(|(a, b)| a != b)
        .count()
        + reports[0].len().abs_diff(reports[1].len());
    println!("bytecode differences between O0 and O3: {differing}");
    Ok(())
}

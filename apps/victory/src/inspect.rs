use std::collections::BTreeMap;
use std::path::Path;

use anyhow::{Context, Result};
use victory_core::i18n::tr;
use victory_pe::implib::ImportLibrary;
use victory_pe::{ImageInfo, layout};

pub fn run(file: &Path, list_imports: bool, list_exports: bool) -> Result<()> {
    let data = std::fs::read(file).with_context(|| format!("reading {}", file.display()))?;
    let info = ImageInfo::parse(&data).with_context(|| format!("parsing {}", file.display()))?;

    println!("{}", tr!("inspect-file", "path" => file.to_string_lossy()));
    println!("{}", tr!("inspect-file-size", "length" => data.len()));
    println!("blake3         {}", blake3::hash(&data).to_hex());
    if let Some(cv) = &info.codeview {
        println!("{}", tr!("inspect-pdb", "path" => cv.pdb_path.as_str(), "key" => cv.symbol_key()));
    }
    println!("{}", tr!("inspect-kind", "kind" => if info.is_dll() { "dll" } else { "exe" }));
    println!("{}", tr!("inspect-subsystem", "code" => info.subsystem, "name" => info.subsystem_name()));
    println!("{}", tr!("inspect-image-base", "address" => format!("{:#x}", info.image_base), "length" => format!("{:#x}", info.size_of_image)));
    println!("{}", tr!("inspect-entry", "address" => format!("{:#x}", info.entry_rva)));
    println!("{}", tr!("inspect-stack", "reserved" => format!("{:#x}", info.stack_reserve), "committed" => format!("{:#x}", info.stack_commit)));
    println!("{}", tr!("inspect-dll-flags", "flags" => format!("{:#06x}{}", info.dll_characteristics, dll_flags(info.dll_characteristics))));
    println!("{}", tr!("inspect-tables", "relocations" => yes(info.has_relocations), "exceptions" => yes(info.has_exception_table),
        "config" => yes(info.has_load_config)));
    if let Some(tls) = &info.tls {
        println!("{}", tr!("inspect-tls", "callbacks" => tls.callback_rvas.len()));
    }

    println!("\n{}", tr!("inspect-sections"));
    for s in &info.sections {
        println!(
            "  {:<8} rva {:#010x} vsize {:#010x} raw {:#010x} flags {:#010x}",
            s.name.trim_end_matches('\0'),
            s.rva,
            s.virtual_size,
            s.file_size,
            s.characteristics
        );
    }

    println!("\n{}", tr!("inspect-imports", "functions" => info.import_count(), "libraries" => info.imports.len()));
    for m in &info.imports {
        println!("  {:<48} {:>5}", m.dll, m.entries.len());
        if list_imports {
            for e in &m.entries {
                println!("      {}", e.symbol);
            }
        }
    }
    if !info.delay_imports.is_empty() {
        println!("\n{}", tr!("inspect-delay-imports"));
        for m in &info.delay_imports {
            println!("  {:<48} {:>5}", m.dll, m.entries.len());
            if list_imports {
                for e in &m.entries {
                    println!("      {}", e.symbol);
                }
            }
        }
    }

    println!("\n{}", tr!("inspect-exports", "count" => info.exports.len()));
    if list_exports {
        for e in &info.exports {
            let ordinal = tr!("inspect-by-ordinal");
            let name = e.name.as_deref().unwrap_or(&ordinal);
            match (&e.rva, &e.forward) {
                (_, Some(fwd)) => println!("  {:>5}  {name} -> {fwd}", e.ordinal),
                (Some(rva), _) => println!("  {:>5}  {name}  {rva:#x}", e.ordinal),
                _ => println!("  {:>5}  {name}", e.ordinal),
            }
        }
    }
    Ok(())
}

pub fn lib_exports(lib: &Path, list: bool) -> Result<()> {
    let data = std::fs::read(lib).with_context(|| format!("reading {}", lib.display()))?;
    let parsed =
        ImportLibrary::parse(&data).with_context(|| format!("parsing {}", lib.display()))?;
    let mut by_dll: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for i in &parsed.imports {
        by_dll
            .entry(i.dll.to_ascii_lowercase())
            .or_default()
            .push(i.export.to_string());
    }
    println!("{}", tr!("inspect-library-exports", "exports" => parsed.imports.len(), "libraries" => by_dll.len(),
        "other" => parsed.other_members));
    for (dll, names) in &by_dll {
        println!("{dll:<60} {:>5}", names.len());
        if list {
            for n in names {
                println!("    {n}");
            }
        }
    }
    Ok(())
}

fn yes(b: bool) -> String {
    if b { tr!("inspect-yes") } else { tr!("inspect-no") }
}

fn dll_flags(v: u16) -> String {
    use layout::dll_flags::*;
    let names = [
        (HIGH_ENTROPY_VA, "high-entropy-va"),
        (DYNAMIC_BASE, "dynamic-base"),
        (FORCE_INTEGRITY, "force-integrity"),
        (NX_COMPAT, "nx"),
        (APPCONTAINER, "appcontainer"),
        (GUARD_CF, "cfg"),
    ];
    let set: Vec<_> = names
        .iter()
        .filter(|(f, _)| v & f != 0)
        .map(|(_, n)| *n)
        .collect();
    if set.is_empty() {
        String::new()
    } else {
        format!("  ({})", set.join(", "))
    }
}

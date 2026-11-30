//! Decode-checks the dump `apps/victory`'s `cave_dump` test writes:
//! every cave's bytes against its expected insn lines, and every retail
//! site's bytes against the cave insn range that replays it.
//!
//! Usage: cave-decode <dump-file>
//! Exit 0 when everything matches, 1 on any mismatch.

use iced_x86::{Decoder, DecoderOptions, Formatter, IntelFormatter, OpKind};
use std::collections::HashMap;
use std::process::ExitCode;

/// The retail image's preferred base: site RVAs are decoded at
/// `PREFERRED_BASE + rva`, which is also the VA the caves were built for
/// (`TEST_BASE == PREFERRED_BASE`), so rip-relative operands compare equal.
const PREFERRED_BASE: u64 = 0x1_4000_0000;

struct Cave {
    name: String,
    va: u64,
    bytes: Vec<u8>,
    expect: Vec<String>,
}

struct Site {
    name: String,
    rva: u64,
    bytes: Vec<u8>,
}

struct Mirror {
    site: String,
    cave: String,
    start: usize,
    end: usize,
}

/// Lowercases, drops memory-size decorations, rewrites hex literals as
/// decimal (so `638h`, `0638h` and `1592` are the same) and removes all
/// whitespace, so `mov rax, [rbx+638h]` and iced's
/// `mov rax, qword ptr [rbx+638h]` compare equal. Direct branches are
/// reduced to their mnemonic before this runs.
fn norm(text: &str) -> String {
    let mut s = text.to_lowercase();
    for p in [
        " near ",
        " short ",
        "xmmword ptr ",
        "ymmword ptr ",
        "zmmword ptr ",
        "oword ptr ",
        "tbyte ptr ",
        "fword ptr ",
        "qword ptr ",
        "dword ptr ",
        "word ptr ",
        "byte ptr ",
        " ptr ",
    ] {
        s = s.replace(p, " ");
    }
    // Canonicalize hex literals to decimal, so `638h`, `0638h` and `1592`
    // compare equal and iced's small-number formatting can't matter. A
    // literal is a run of >= 2 hex digits before `h`; a single hex digit
    // before `h` is a high-byte register (`ah`..`dh`), never a literal
    // iced or the dump would write.
    let mut out = String::with_capacity(s.len());
    let b = s.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'h' {
            let ob = out.as_bytes();
            let mut j = ob.len();
            while j > 0 && ob[j - 1].is_ascii_hexdigit() {
                j -= 1;
            }
            if ob.len() - j >= 2 {
                let v = u64::from_str_radix(&out[j..], 16);
                if let Ok(v) = v {
                    out.truncate(j);
                    out.push_str(&v.to_string());
                    i += 1;
                    continue;
                }
            }
        }
        out.push(b[i] as char);
        i += 1;
    }
    out.chars().filter(|c| !c.is_whitespace()).collect()
}

/// Decodes `bytes` at `va` and returns one normalized line per insn.
/// Direct branches (jmp/jcc/call rel) reduce to their mnemonic; the dump's
/// expected lines are written the same way.
fn decode_lines(va: u64, bytes: &[u8]) -> Vec<String> {
    let mut decoder = Decoder::with_ip(64, bytes, va, DecoderOptions::NONE);
    let mut formatter = IntelFormatter::new();
    let mut lines = Vec::new();
    while decoder.can_decode() {
        let insn = decoder.decode();
        let mut s = String::new();
        formatter.format(&insn, &mut s);
        let text = if insn.op_count() > 0
            && matches!(insn.op_kind(0), OpKind::NearBranch16 | OpKind::NearBranch32 | OpKind::NearBranch64)
        {
            // A direct branch is its mnemonic; the target is position-
            // dependent and the dump's expected lines omit it.
            s.split([' ', ',']).next().unwrap().to_string()
        } else {
            s
        };
        lines.push(norm(&text));
    }
    lines
}

fn parse_hex_bytes(text: &str) -> Vec<u8> {
    text.split_whitespace()
        .map(|t| u8::from_str_radix(t, 16).expect("bad hex byte in dump"))
        .collect()
}

fn parse(path: &str) -> (Vec<Cave>, Vec<Site>, Vec<Mirror>) {
    let text = std::fs::read_to_string(path).expect("cannot read dump");
    let lines: Vec<&str> = text.lines().collect();
    let mut caves = Vec::new();
    let mut sites = Vec::new();
    let mut mirrors = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        let line = lines[i].trim();
        i += 1;
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut f = line.split_whitespace();
        match f.next() {
            Some("cave") | Some("site") => {
                let kind = line.split_whitespace().next().unwrap();
                let name = f.next().expect("block name").to_string();
                let addr = u64::from_str_radix(f.next().expect("block address"), 16).expect("bad address");
                assert_eq!(lines[i].split_whitespace().next(), Some("bytes"), "expected bytes in {name}");
                let bytes = parse_hex_bytes(lines[i].trim_start_matches("bytes"));
                i += 1;
                let mut expect = Vec::new();
                if lines[i].trim() == "expect" {
                    i += 1;
                    while lines[i].trim() != "end" {
                        let l = lines[i].trim();
                        if !l.is_empty() {
                            expect.push(norm(l));
                        }
                        i += 1;
                    }
                }
                assert_eq!(lines[i].trim(), "end", "unterminated {name}");
                i += 1;
                if kind == "cave" {
                    caves.push(Cave { name, va: addr, bytes, expect });
                } else {
                    sites.push(Site { name, rva: addr, bytes });
                }
            }
            Some("mirror") => {
                let site = f.next().expect("mirror site").to_string();
                let cave = f.next().expect("mirror cave").to_string();
                let start = f.next().expect("mirror start").parse().expect("bad mirror start");
                let end = f.next().expect("mirror end").parse().expect("bad mirror end");
                mirrors.push(Mirror { site, cave, start, end });
            }
            other => panic!("bad dump line {other:?}"),
        }
    }
    (caves, sites, mirrors)
}

fn main() -> ExitCode {
    let path = std::env::args().nth(1).expect("usage: cave-decode <dump-file>");
    let (caves, sites, mirrors) = parse(&path);

    let cave_lines: HashMap<&str, Vec<String>> = caves
        .iter()
        .map(|c| (c.name.as_str(), decode_lines(c.va, &c.bytes)))
        .collect();
    let site_lines: HashMap<&str, Vec<String>> = sites
        .iter()
        .map(|s| (s.name.as_str(), decode_lines(PREFERRED_BASE + s.rva, &s.bytes)))
        .collect();

    let mut bad = 0usize;
    for c in &caves {
        let got = &cave_lines[c.name.as_str()];
        if *got == c.expect {
            continue;
        }
        bad += 1;
        if got.len() != c.expect.len() {
            println!(
                "mismatch {}: {} decoded insns, {} expected",
                c.name,
                got.len(),
                c.expect.len()
            );
        }
        for (i, (g, w)) in got.iter().zip(c.expect.iter()).enumerate() {
            if g != w {
                println!("mismatch {} line {}: decoded '{g}' expected '{w}'", c.name, i);
            }
        }
        for (i, w) in c.expect.iter().enumerate().skip(got.len()) {
            println!("mismatch {} line {}: missing, expected '{w}'", c.name, i);
        }
        for (i, g) in got.iter().enumerate().skip(c.expect.len()) {
            println!("mismatch {} line {}: extra '{g}'", c.name, i);
        }
    }

    for m in &mirrors {
        let Some(site) = site_lines.get(m.site.as_str()) else {
            println!("mismatch mirror {} -> {}: unknown site", m.site, m.cave);
            bad += 1;
            continue;
        };
        let Some(cave) = cave_lines.get(m.cave.as_str()) else {
            println!("mismatch mirror {} -> {}: unknown cave", m.site, m.cave);
            bad += 1;
            continue;
        };
        if m.end > m.start && m.end <= cave.len()
            && site.as_slice() == &cave[m.start..m.end] {
                continue;
            }
        bad += 1;
        println!(
            "mismatch mirror {} -> {}[{}..{}]: site decodes to {} insns, cave range has {}",
            m.site,
            m.cave,
            m.start,
            m.end,
            site.len(),
            m.end.saturating_sub(m.start)
        );
        for (i, (g, w)) in site.iter().zip(cave.iter().skip(m.start)).take(m.end.saturating_sub(m.start)).enumerate() {
            if g != w {
                println!("  mirror line {}: site '{g}' cave '{w}'", m.start + i);
            }
        }
    }

    if bad == 0 {
        println!("ok: {} caves, {} sites, {} mirrors", caves.len(), sites.len(), mirrors.len());
        ExitCode::SUCCESS
    } else {
        println!("{bad} mismatches");
        ExitCode::FAILURE
    }
}

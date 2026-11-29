//! Native programs that the console compiler stores in a `VPCS` part, which a
//! container carries in place of `DXIL` (with `ISG1` and `OSG1` and nothing
//! else). The title has 869 such containers, 272 vertex and 597 pixel
//! programs, small ones (352 to 7,488 bytes); before this reader every draw
//! using them was dropped (`no DXIL part`). Layout as observed in all 869
//! (offsets from "VPP1"; 2026-11-29):
//!
//! ```text
//! +0x00 "VPP1"  u16 stage (1 vertex, 2 pixel), u16 VGPRs allocated
//! +0x08 u32 user SGPRs
//! +0x0c VS: u32 parameter exports; PS: u32 SPI_PS_INPUT_ADDR
//! +0x10 VS: u32 not decoded (0-12); PS: u32 DB_SHADER_CONTROL
//! +0x14 VS: u32 input elements; PS: u32 SPI_SHADER_COL_FORMAT
//! +0x18 PS: u32 inputs, +0x1c the same count again (VS: both 0)
//! +0x20 u32 table bytes, +0x24 u32 code bytes, +0x28 u32 metadata bytes,
//!       +0x2c u32 0; then the table, the code and the metadata, which end
//!       the part
//! table VS: 48 B per input element, as D3D12's: name (32 B, NUL padded),
//!           u32 semantic index, u32 DXGI format, u32 input slot, u32
//!           aligned byte offset
//!       PS: u32 SPI_PS_INPUT_CNTL per input (bits 0-5 the attribute,
//!           bit 10 flat)
//! code  GFX10, wave64 (no program writes EXEC by halves), after the console
//!       compiler's `v_nop` hash words; s_code_end padding after s_endpgm
//! meta  the loose program metadata of version 2 ([`loose_metadata`]): the
//!       resources the code reads, by root parameter
//! ```
//!
//! Signature rows are simple in all of them: no two elements share a
//! register, and the elements without a system value are rows 0 up, in
//! order. Pixel input n (`v_interp` attribute n) is the nth such input row,
//! vertex parameter n (`exp param<n>`) the nth such output row.
//!
//! Pixel programs export colour as two f16 values per dword (`exp compr`,
//! colour format FP16_ABGR) and carry no export patch for the 32-bit format;
//! the lowering widens the halves (`emit::lower`). Other compressed formats
//! (UNORM16, SNORM16, UINT16, SINT16) are refused.
//!
//! Vertex programs fetch their own vertices: `s[0:1]` is the address of the
//! vertex buffer descriptors (16 B per input slot), and typed or raw buffer
//! loads indexed by the vertex id read the elements. The host has input
//! elements where the console has loads, so [`fetch_inputs`] gives each
//! element VGPRs past the program's own as an input (the shape a fetch
//! shader leaves, [`StageIo::Vs`]) and replaces each load with moves from
//! those, dropping the instructions that only form the descriptors. The
//! code is laid out again for that, branch offsets moved; programs that
//! address their own code (`s_getpc_b64` and the like) are refused.

use crate::ShaderError::{self, Malformed, Unsupported};
use crate::dxbc::{u16_at, u32_at};
use crate::gfx10::{self, Encoding, Fields, NULL, Operand};
use crate::ir::Reg;
use crate::native::{
    HwStage, NativeProgram, PsInput, StageIo, Usage, VsInput, VsOutput, loose_metadata,
};

const MAGIC: &[u8; 4] = b"VPP1";
const HEADER: usize = 0x30;
const STAGE_VS: u16 = 1;
const STAGE_PS: u16 = 2;
const ELEMENT_BYTES: usize = 48;
const METADATA_VERSION: u32 = 2;
const FLAT: u32 = 1 << 10;
/// Inline constant 0 as a source operand.
const ZERO: u8 = 128;
/// Vertex buffer descriptor size.
const DESCRIPTOR_BYTES: i32 = 16;

/// The program of a `VPCS` part; `isg1` and `osg1` are the container's
/// signature parts.
pub fn vpp1_program(
    part: &[u8],
    isg1: Option<&[u8]>,
    osg1: Option<&[u8]>,
) -> Result<NativeProgram, ShaderError> {
    if part.get(..4) != Some(MAGIC) {
        return Err(Malformed("VPCS part lacks VPP1 magic"));
    }
    let word = |i: usize| u32_at(part, 4 * i);
    let stage = u16_at(part, 4)?;
    let vgprs = u16_at(part, 6)?;
    if vgprs > 256 {
        return Err(Malformed("implausible VPP1 VGPR count"));
    }
    let (table, code, meta) = (word(8)? as usize, word(9)? as usize, word(10)? as usize);
    if word(11)? != 0 {
        return Err(Malformed("unknown VPP1 header word"));
    }
    if HEADER.checked_add(table).and_then(|n| n.checked_add(code)).and_then(|n| n.checked_add(meta))
        != Some(part.len())
    {
        return Err(Malformed("VPP1 sizes disagree with the part"));
    }
    let table = &part[HEADER..HEADER + table];
    let code = &part[HEADER + table.len()..HEADER + table.len() + code];
    let meta = loose_metadata(&part[part.len() - meta..])?;
    if meta.version != METADATA_VERSION {
        return Err(Malformed("unknown VPP1 metadata version"));
    }
    let inputs = signature(isg1.unwrap_or(&[]))?;
    let outputs = signature(osg1.unwrap_or(&[]))?;
    let (io, code, vgprs) = match stage {
        STAGE_PS => (ps_io(part, table, &inputs)?, code.to_vec(), vgprs),
        STAGE_VS => {
            let elements = elements(table, word(5)? as usize)?;
            if word(6)? != 0 || word(7)? != 0 {
                return Err(Malformed("VPP1 vertex program with pixel input counts"));
            }
            let params: Vec<VsOutput> = generic(&outputs)
                .enumerate()
                .map(|(n, row)| VsOutput {
                    usage: Usage::Generic,
                    row: row.register,
                    param: n as u8,
                    fp16: false,
                    pack2: false,
                })
                .collect();
            if params.len() != word(3)? as usize {
                return Err(Malformed("VPP1 parameter count disagrees with OSG1"));
            }
            let (code, inputs, vgprs) = fetch_inputs(code, &elements, &inputs, vgprs)?;
            (
                StageIo::Vs {
                    inputs,
                    outputs: params,
                },
                code,
                vgprs,
            )
        }
        _ => {
            return Err(Unsupported {
                offset: 0,
                what: "a VPP1 program of another stage",
            });
        }
    };
    Ok(NativeProgram {
        stage: if stage == STAGE_PS { HwStage::Ps } else { HwStage::Vs },
        wave64: true,
        vgprs,
        layout: meta.layout,
        used: meta.used,
        io,
        code,
    })
}

fn ps_io(part: &[u8], table: &[u8], rows: &[Row]) -> Result<StageIo, ShaderError> {
    let count = u32_at(part, 0x18)? as usize;
    if u32_at(part, 0x1c)? as usize != count || table.len() != 4 * count {
        return Err(Malformed("VPP1 pixel input counts disagree"));
    }
    let formats = u32_at(part, 0x14)?;
    if (0..8).any(|mrt| matches!(formats >> (4 * mrt) & 0xF, 5..=8)) {
        return Err(Unsupported {
            offset: 0,
            what: "a 16-bit integer or normalised colour format",
        });
    }
    let generic: Vec<&Row> = generic(rows).collect();
    if generic.len() != count {
        return Err(Malformed("VPP1 pixel inputs disagree with ISG1"));
    }
    let inputs = generic
        .iter()
        .enumerate()
        .map(|(n, row)| {
            let cntl = u32_at(table, 4 * n)?;
            Ok(PsInput {
                usage: Usage::Generic,
                row: row.register,
                mask: row.mask & 0xF,
                attr: n as u8,
                flat: cntl & FLAT != 0,
                fp16: false,
                pack2: false,
                row2: 0,
            })
        })
        .collect::<Result<_, ShaderError>>()?;
    Ok(StageIo::Ps {
        inputs,
        input_addr: u32_at(part, 0x0c)?,
        db_shader_control: u32_at(part, 0x10)?,
        patches: Vec::new(),
    })
}

/// A signature element, as far as it is read here.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Row {
    name: Vec<u8>,
    index: u32,
    system: u32,
    register: u8,
    mask: u8,
}

fn signature(part: &[u8]) -> Result<Vec<Row>, ShaderError> {
    if part.is_empty() {
        return Ok(Vec::new());
    }
    let count = u32_at(part, 0)? as usize;
    let base = u32_at(part, 4)? as usize;
    (0..count)
        .map(|i| {
            let at = base + 32 * i;
            let name_at = u32_at(part, at + 4)? as usize;
            let name = part
                .get(name_at..)
                .and_then(|s| s.split(|&b| b == 0).next())
                .ok_or(Malformed("signature name out of bounds"))?;
            let system = u32_at(part, at + 12)?;
            // System values without a register (SV_Depth) are never rows here.
            let register = match u32_at(part, at + 20)? {
                u32::MAX if system != 0 => u8::MAX,
                r => u8::try_from(r).map_err(|_| Malformed("signature register"))?,
            };
            Ok(Row {
                name: name.to_ascii_uppercase(),
                index: u32_at(part, at + 8)?,
                system,
                register,
                mask: *part.get(at + 24).ok_or(Malformed("truncated"))?,
            })
        })
        .collect()
}

/// The rows without a system value, which must be rows 0 up in order.
fn generic(rows: &[Row]) -> impl Iterator<Item = &Row> {
    rows.iter().filter(|r| r.system == 0)
}

/// A vertex input element of the table.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Element {
    name: Vec<u8>,
    index: u32,
    format: Format,
    slot: u32,
    offset: u32,
}

fn elements(table: &[u8], count: usize) -> Result<Vec<Element>, ShaderError> {
    if table.len() != ELEMENT_BYTES * count {
        return Err(Malformed("VPP1 input table size disagrees"));
    }
    table
        .chunks_exact(ELEMENT_BYTES)
        .map(|e| {
            let name = e[..32].split(|&b| b == 0).next().unwrap_or(&[]);
            Ok(Element {
                name: name.to_ascii_uppercase(),
                index: u32_at(e, 32)?,
                format: Format::from_dxgi(u32_at(e, 36)?).ok_or(Unsupported {
                    offset: 0,
                    what: "a vertex input format",
                })?,
                slot: u32_at(e, 40)?,
                offset: u32_at(e, 44)?,
            })
        })
        .collect()
}

/// How the channels of a vertex element are stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Numeric {
    Float,
    Unorm,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Format {
    channels: u8,
    /// Bytes per channel.
    bytes: u8,
    numeric: Numeric,
}

impl Format {
    /// The DXGI formats the title's vertex inputs use, and their kin.
    fn from_dxgi(dxgi: u32) -> Option<Self> {
        use Numeric::*;
        let (channels, bytes, numeric) = match dxgi {
            2 => (4, 4, Float),  // R32G32B32A32_FLOAT
            6 => (3, 4, Float),  // R32G32B32_FLOAT
            16 => (2, 4, Float), // R32G32_FLOAT
            41 => (1, 4, Float), // R32_FLOAT
            10 => (4, 2, Float), // R16G16B16A16_FLOAT
            34 => (2, 2, Float), // R16G16_FLOAT
            54 => (1, 2, Float), // R16_FLOAT
            28 => (4, 1, Unorm), // R8G8B8A8_UNORM
            49 => (2, 1, Unorm), // R8G8_UNORM
            61 => (1, 1, Unorm), // R8_UNORM
            _ => return None,
        };
        Some(Format {
            channels,
            bytes,
            numeric,
        })
    }

    /// Whether a typed load of GFX10 buffer format `ufmt` reads channels of
    /// this element as the input assembler converts them: the same width
    /// and conversion (numbers as in `emit::lower`'s `buffer_format`).
    fn typed_load_matches(self, ufmt: u8) -> bool {
        let codes: &[u8] = match (self.bytes, self.numeric) {
            (1, Numeric::Unorm) => &[1, 14, 56],  // 8, 8_8, 8_8_8_8 UNORM
            (2, Numeric::Float) => &[13, 29, 71], // 16, 16_16, 16_16_16_16 FLOAT
            (4, Numeric::Float) => &[22, 64, 74, 77],
            _ => &[],
        };
        codes.contains(&ufmt)
    }
}

/// Where a descriptor SGPR's value came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tag {
    /// The low and high halves of the vertex buffer table address.
    Lo,
    Hi,
    /// Dword `dword` of the descriptor of input slot `slot`.
    Descriptor { slot: u32, dword: u8 },
}

/// What the rewrite does with an instruction.
enum Edit {
    Keep,
    Drop,
    /// `v_mov_b32 dst + k, src + k` for k below `count`.
    Moves { dst: u16, src: u16, count: u8 },
}

/// The vertex program `code` with each vertex fetch replaced by moves from
/// input VGPRs placed past its `vgprs` (four per element), with those
/// inputs and the new VGPR count.
fn fetch_inputs(
    code: &[u8],
    elements: &[Element],
    isg1: &[Row],
    vgprs: u16,
) -> Result<(Vec<u8>, Vec<VsInput>, u16), ShaderError> {
    if elements.is_empty() {
        return Ok((code.to_vec(), Vec::new(), vgprs));
    }
    let unsupported = |offset, what| Unsupported { offset, what };
    let base = vgprs.next_multiple_of(4);
    let total = base + 4 * elements.len() as u16;
    if total > 256 {
        return Err(unsupported(0, "vertex inputs past VGPR 255"));
    }
    let insts = gfx10::decode(code)?;
    let mut tags: [Option<Tag>; 128] = [None; 128];
    tags[0] = Some(Tag::Lo);
    tags[1] = Some(Tag::Hi);
    // Set when a dropped instruction wrote SCC, until a kept one does.
    let mut scc_dropped = false;
    let mut used = vec![0u8; elements.len()];
    let mut edits = Vec::with_capacity(insts.len());
    for inst in &insts {
        let name = inst.name().unwrap_or("");
        if name.contains("pc_b64") || name.starts_with("s_call") || name.starts_with("s_subvector") {
            return Err(unsupported(inst.offset, "a vertex program addressing its own code"));
        }
        let fields = inst.fields(true);
        // What the instruction reads: the tags before it.
        let before = tags;
        let tag = |code: u8| before.get(usize::from(code)).copied().flatten();
        let edit = match (&fields, name) {
            (
                Fields::Sop {
                    dst: Some(Operand::Scalar { code: d, dwords }),
                    src,
                    ..
                },
                "s_mov_b32" | "s_mov_b64",
            ) if matches!(src.first(), Some(Operand::Scalar { code, .. })
                if (0..*dwords).all(|k| tag(code + k).is_some())) =>
            {
                let Some(Operand::Scalar { code: s, .. }) = src.first() else {
                    unreachable!()
                };
                for k in 0..*dwords {
                    tags[usize::from(d + k)] = tag(s + k);
                }
                Edit::Drop
            }
            (
                Fields::Sop {
                    dst: Some(Operand::Scalar { code: d, dwords: 1 }),
                    src,
                    ..
                },
                // The high half's top bits masked off.
                "s_bfe_u32" | "s_and_b32",
            ) if matches!(src[..], [Operand::Scalar { code, .. }, Operand::Literal(_) | Operand::Const(_)]
                if tag(code) == Some(Tag::Hi)) =>
            {
                tags[usize::from(*d)] = Some(Tag::Hi);
                scc_dropped = true;
                Edit::Drop
            }
            (
                Fields::Smem {
                    data: Some(Operand::Scalar { code: d, dwords }),
                    base: Operand::Scalar { code: b, .. },
                    offset,
                    soffset: Operand::Scalar { code: NULL, .. },
                    ..
                },
                _,
            ) if name.starts_with("s_load_dword")
                && tag(*b) == Some(Tag::Lo)
                && tag(b + 1) == Some(Tag::Hi) =>
            {
                if *offset < 0 || offset % DESCRIPTOR_BYTES != 0 || dwords % 4 != 0 {
                    return Err(unsupported(inst.offset, "a vertex buffer descriptor load"));
                }
                for k in 0..*dwords {
                    tags[usize::from(d + k)] = Some(Tag::Descriptor {
                        slot: (offset / DESCRIPTOR_BYTES) as u32 + u32::from(k / 4),
                        dword: k % 4,
                    });
                }
                Edit::Drop
            }
            (
                Fields::Buffer {
                    data: Some(Operand::Vector { reg, dwords }),
                    rsrc: Operand::Scalar { code: r, .. },
                    soffset,
                    offset,
                    offen: false,
                    idxen: true,
                    format,
                    lds: false,
                    tfe: false,
                    ..
                },
                _,
            ) if matches!(tag(*r), Some(Tag::Descriptor { dword: 0, .. })) => {
                let Some(Tag::Descriptor { slot, .. }) = tag(*r) else { unreachable!() };
                let whole = (0..4u8).all(|k| tag(r + k) == Some(Tag::Descriptor { slot, dword: k }));
                let no_offset = matches!(soffset, Operand::Const(ZERO) | Operand::Scalar { code: NULL, .. });
                let load = name.starts_with("tbuffer_load_format_") || name.starts_with("buffer_load_dword");
                if !(whole && no_offset && load) {
                    return Err(unsupported(inst.offset, "a vertex fetch of this form"));
                }
                let byte = u32::from(*offset);
                let (e, element) = elements
                    .iter()
                    .enumerate()
                    .find(|(_, e)| {
                        e.slot == slot
                            && byte >= e.offset
                            && byte < e.offset + u32::from(e.format.channels * e.format.bytes)
                    })
                    .ok_or(unsupported(inst.offset, "a vertex fetch of no input element"))?;
                let f = element.format;
                let matches = match format {
                    Some(ufmt) => f.typed_load_matches(*ufmt),
                    // Raw dwords are the input's bits only for 32-bit channels.
                    None => f.bytes == 4 && f.numeric == Numeric::Float,
                };
                let within = byte - element.offset;
                let first = (within / u32::from(f.bytes)) as u8;
                if !matches
                    || within % u32::from(f.bytes) != 0
                    || first + dwords > f.channels
                {
                    return Err(unsupported(inst.offset, "a vertex fetch unlike its input element"));
                }
                used[e] |= ((1u8 << dwords) - 1) << first;
                Edit::Moves {
                    dst: *reg,
                    src: base + 4 * e as u16 + u16::from(first),
                    count: *dwords,
                }
            }
            _ => {
                if let Some((reads, writes)) = crate::ir::machine_effects(inst, true, total) {
                    for r in &reads {
                        match *r {
                            Reg::S(s) if tag(s).is_some() => {
                                return Err(unsupported(
                                    inst.offset,
                                    "a vertex buffer descriptor read other than a fetch",
                                ));
                            }
                            Reg::Scc if scc_dropped => {
                                return Err(unsupported(inst.offset, "SCC of a dropped instruction"));
                            }
                            _ => {}
                        }
                    }
                    for w in &writes {
                        match *w {
                            Reg::S(s) if usize::from(s) < tags.len() => tags[usize::from(s)] = None,
                            Reg::Scc => scc_dropped = false,
                            _ => {}
                        }
                    }
                } else if !matches!(fields, Fields::Sopp { .. })
                    // The compiler's hash words.
                    && name != "v_nop"
                    && tags.iter().any(Option::is_some)
                {
                    return Err(unsupported(inst.offset, "an instruction beside a vertex fetch"));
                }
                Edit::Keep
            }
        };
        edits.push(edit);
    }
    let mut inputs = Vec::new();
    for (e, element) in elements.iter().enumerate() {
        if used[e] == 0 {
            continue;
        }
        let row = isg1
            .iter()
            .find(|r| r.system == 0 && r.name == element.name && r.index == element.index)
            .ok_or(Malformed("a VPP1 input element ISG1 does not name"))?;
        let mask = row.mask & ((1u8 << element.format.channels) - 1);
        if used[e] & !mask != 0 {
            return Err(Unsupported {
                offset: 0,
                what: "a vertex fetch of channels the signature leaves out",
            });
        }
        inputs.push(VsInput {
            usage: Usage::Generic,
            row: row.register,
            mask,
            vgpr: (base + 4 * e as u16) as u8,
        });
    }
    Ok((relayout(&insts, &edits)?, inputs, total))
}

/// `v_mov_b32 vdst, vsrc` (VOP1).
fn v_mov(dst: u16, src: u16) -> u32 {
    0x7E00_0200 | u32::from(dst) << 17 | (0x100 + u32::from(src))
}

/// The instructions again with `edits` applied, branch offsets moved to
/// where their targets went. Code no instruction reaches (the padding after
/// s_endpgm) is left out.
fn relayout(insts: &[gfx10::Instruction], edits: &[Edit]) -> Result<Vec<u8>, ShaderError> {
    let size = |inst: &gfx10::Instruction, edit: &Edit| match edit {
        Edit::Keep => inst.words.len(),
        Edit::Drop => 0,
        Edit::Moves { count, .. } => usize::from(*count),
    };
    let mut at = std::collections::BTreeMap::new();
    let mut next = 0usize;
    for (inst, edit) in insts.iter().zip(edits) {
        at.insert(inst.offset, next);
        next += 4 * size(inst, edit);
    }
    let mut out = Vec::with_capacity(next);
    for (inst, edit) in insts.iter().zip(edits) {
        match edit {
            Edit::Drop => {}
            Edit::Moves { dst, src, count } => {
                for k in 0..u16::from(*count) {
                    out.extend(v_mov(dst + k, src + k).to_le_bytes());
                }
            }
            Edit::Keep => {
                let mut words = inst.words.clone();
                let name = inst.name().unwrap_or("");
                if inst.encoding == Encoding::Sopp
                    && (name == "s_branch" || name.starts_with("s_cbranch_"))
                {
                    let from = inst.offset as i64 + 4;
                    let target = (from + 4 * i64::from(words[0] as u16 as i16)) as usize;
                    // A dropped target goes to what follows it.
                    let new_target = *at
                        .range(target..)
                        .next()
                        .map(|(_, n)| n)
                        .ok_or(Malformed("a branch past the code"))?;
                    let delta = (new_target as i64 - (out.len() as i64 + 4)) / 4;
                    let delta = i16::try_from(delta).map_err(|_| Unsupported {
                        offset: inst.offset,
                        what: "a branch out of reach after the rewrite",
                    })?;
                    words[0] = words[0] & 0xFFFF_0000 | u32::from(delta as u16);
                }
                for w in words {
                    out.extend(w.to_le_bytes());
                }
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const S_ENDPGM: u32 = 0xBF81_0000;
    const S_CODE_END: u32 = 0xBF9F_0000;

    fn words(code: &[u32]) -> Vec<u8> {
        code.iter().flat_map(|w| w.to_le_bytes()).collect()
    }

    /// A signature part of (name, index, system value, register, mask) rows.
    fn sig(rows: &[(&str, u32, u32, u32, u8)]) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend((rows.len() as u32).to_le_bytes());
        out.extend(8u32.to_le_bytes());
        let names_at = 8 + 32 * rows.len();
        let mut names = Vec::new();
        for &(name, index, system, register, mask) in rows {
            let name_at = (names_at + names.len()) as u32;
            names.extend(name.as_bytes());
            names.push(0);
            for v in [0, name_at, index, system, 3, register] {
                out.extend(v.to_le_bytes());
            }
            out.extend([mask, 0, 0, 0]);
            out.extend(0u32.to_le_bytes());
        }
        out.extend(names);
        out
    }

    /// Loose metadata v2 with one table record (a CBV at user data 8) and the
    /// hash record.
    fn meta() -> Vec<u8> {
        let mut records = Vec::new();
        let mut cbv = [0u8; 32];
        cbv[0] = 0x41;
        cbv[4] = 2; // CBV
        cbv[5] = 3; // table
        cbv[20] = 4;
        cbv[21] = 8;
        records.extend(cbv);
        let mut hash = [0u8; 32];
        hash[0] = 0x43;
        records.extend(hash);
        let mut out = Vec::new();
        out.extend(METADATA_VERSION.to_le_bytes());
        out.extend(((0x10 + records.len() - 0xc) as u32).to_le_bytes());
        out.extend(0u32.to_le_bytes());
        out.extend([0x40, 0x84, 1, 0]);
        out.extend(records);
        out
    }

    fn part(stage: u16, vgprs: u16, w: [u32; 5], table: &[u8], code: &[u8]) -> Vec<u8> {
        let meta = meta();
        let mut out = MAGIC.to_vec();
        out.extend(stage.to_le_bytes());
        out.extend(vgprs.to_le_bytes());
        out.extend(12u32.to_le_bytes());
        for v in w {
            out.extend(v.to_le_bytes());
        }
        for v in [table.len(), code.len(), meta.len(), 0] {
            out.extend((v as u32).to_le_bytes());
        }
        out.extend(table);
        out.extend(code);
        out.extend(meta);
        out
    }

    fn element(name: &str, dxgi: u32, offset: u32) -> Vec<u8> {
        let mut e = vec![0u8; ELEMENT_BYTES];
        e[..name.len()].copy_from_slice(name.as_bytes());
        for (i, v) in [0, dxgi, 0, offset].into_iter().enumerate() {
            e[32 + 4 * i..36 + 4 * i].copy_from_slice(&v.to_le_bytes());
        }
        e
    }

    #[test]
    fn reads_a_pixel_program() {
        let code = words(&[
            0xC808_0000, // v_interp_p1_f32 v2, v0, attr0.x
            0xC809_0001, // v_interp_p2_f32 v2, v1, attr0.x
            0xF800_1C0F, 0x8080_0202, // exp mrt0 v2, v2, v2, v2 done compr vm
            S_ENDPGM,
            S_CODE_END,
        ]);
        let table = words(&[0, 1 | FLAT]);
        let bytes = part(STAGE_PS, 8, [2, 0x10, 4, 2, 2], &table, &code);
        let isg1 = sig(&[
            ("TEXCOORD", 0, 0, 0, 0xF),
            ("TEXCOORD", 1, 0, 1, 0x3),
            ("SV_Position", 0, 1, 2, 0xF),
        ]);
        let p = vpp1_program(&bytes, Some(&isg1), Some(&sig(&[("SV_Target", 0, 64, 0, 0xF)])))
            .unwrap();
        assert_eq!((p.stage, p.wave64, p.vgprs), (HwStage::Ps, true, 8));
        assert_eq!(p.code, code);
        assert_eq!(p.layout.len(), 1);
        assert_eq!((p.layout[0].user_data, p.used.len()), (8, 1));
        let StageIo::Ps {
            inputs,
            input_addr,
            db_shader_control,
            patches,
        } = p.io
        else {
            panic!("{:?}", p.io)
        };
        assert_eq!((input_addr, db_shader_control, patches.len()), (2, 0x10, 0));
        assert_eq!(inputs.len(), 2);
        assert_eq!((inputs[0].row, inputs[0].attr, inputs[0].flat), (0, 0, false));
        assert_eq!((inputs[1].row, inputs[1].attr, inputs[1].mask, inputs[1].flat), (1, 1, 3, true));
    }

    #[test]
    fn refuses_bad_headers() {
        let code = words(&[S_ENDPGM]);
        let good = part(STAGE_PS, 8, [2, 0x10, 4, 0, 0], &[], &code);
        assert!(vpp1_program(&good, None, None).is_ok());
        let mut bad = good.clone();
        bad[0] = b'X';
        assert!(vpp1_program(&bad, None, None).is_err());
        assert!(vpp1_program(&good[..good.len() - 1], None, None).is_err());
        // A UNORM16 colour format.
        let unorm16 = part(STAGE_PS, 8, [2, 0x10, 5, 0, 0], &[], &code);
        assert!(matches!(vpp1_program(&unorm16, None, None), Err(Unsupported { .. })));
        // A pixel input count ISG1 disagrees with.
        let one = part(STAGE_PS, 8, [2, 0x10, 4, 1, 1], &[0; 4], &code);
        assert!(vpp1_program(&one, None, None).is_err());
        let compute = part(3, 8, [0; 5], &[], &code);
        assert!(matches!(vpp1_program(&compute, None, None), Err(Unsupported { .. })));
    }

    /// A vertex program fetching COLOR (RGBA8 UNORM at 0) with a typed load
    /// and POSITION (two floats at 4) with a raw one, from the descriptor
    /// of slot 0 that `s[0:1]` addresses, then exporting both.
    fn vertex_code() -> Vec<u32> {
        vec![
            0xBE8C_0400, // s_mov_b64 s[12:13], s[0:1]
            0x938D_FF0D, 0x0008_0000, // s_bfe_u32 s13, s13, 0x80000
            0xF408_0306, 0xFA00_0000, // s_load_dwordx4 s[12:15], s[12:13], null
            0x4A00_0002, // v_add_nc_u32 v0, s2, v0
            0xBF8C_C07F, // s_waitcnt lgkmcnt(0)
            0xBF82_0000, // s_branch +0 (to the next instruction)
            0xE9C3_2000, 0x8003_0400, // tbuffer_load_format_xyzw v[4:7], v0, s[12:15], 0 idxen format 8_8_8_8_UNORM
            0xE034_2004, 0x8003_0000, // buffer_load_dwordx2 v[0:1], v0, s[12:15], 0 idxen offset:4
            0xBF8C_3F70, // s_waitcnt vmcnt(0)
            0x7E04_0280, // v_mov_b32 v2, 0
            0x7E06_02F2, // v_mov_b32 v3, 1.0
            0xF800_08CF, 0x0302_0100, // exp pos0 v0, v1, v2, v3 done
            0xF800_020F, 0x0706_0504, // exp param0 v4, v5, v6, v7
            S_ENDPGM,
            S_CODE_END,
            S_CODE_END,
        ]
    }

    fn vertex_part(code: &[u32]) -> Vec<u8> {
        let mut table = element("COLOR", 28, 0);
        table.extend(element("POSITION", 16, 4));
        part(STAGE_VS, 8, [1, 0, 2, 0, 0], &table, &words(code))
    }

    fn vertex_sigs() -> (Vec<u8>, Vec<u8>) {
        (
            sig(&[("COLOR", 0, 0, 0, 0xF), ("POSITION", 0, 0, 1, 0x3)]),
            sig(&[("TEXCOORD", 0, 0, 0, 0xF), ("SV_Position", 0, 1, 1, 0xF)]),
        )
    }

    #[test]
    fn turns_vertex_fetches_into_inputs() {
        let (isg1, osg1) = vertex_sigs();
        let p = vpp1_program(&vertex_part(&vertex_code()), Some(&isg1), Some(&osg1)).unwrap();
        assert_eq!((p.stage, p.vgprs), (HwStage::Vs, 16));
        let StageIo::Vs { inputs, outputs } = &p.io else {
            panic!("{:?}", p.io)
        };
        assert_eq!(
            inputs,
            &[
                VsInput { usage: Usage::Generic, row: 0, mask: 0xF, vgpr: 8 },
                VsInput { usage: Usage::Generic, row: 1, mask: 0x3, vgpr: 12 },
            ]
        );
        assert_eq!(
            outputs,
            &[VsOutput { usage: Usage::Generic, row: 0, param: 0, fp16: false, pack2: false }]
        );
        let expected = words(&[
            0x4A00_0002, // v_add_nc_u32 v0, s2, v0
            0xBF8C_C07F,
            0xBF82_0000, // the branch still lands on the next instruction
            v_mov(4, 8),
            v_mov(5, 9),
            v_mov(6, 10),
            v_mov(7, 11),
            v_mov(0, 12),
            v_mov(1, 13),
            0xBF8C_3F70,
            0x7E04_0280,
            0x7E06_02F2,
            0xF800_08CF, 0x0302_0100,
            0xF800_020F, 0x0706_0504,
            S_ENDPGM,
        ]);
        assert_eq!(p.code, expected);
        // What the rewrite leaves decodes and builds.
        crate::ir::build(&p.code, true, p.vgprs).unwrap();
    }

    #[test]
    fn passes_the_hash_words_before_the_fetches() {
        // v_nop with a made-up hash in its fields and literal.
        let mut code = vec![0xD580_0012, 0x03FF_3456, 0x789A_BCDE];
        code.extend(vertex_code());
        let (isg1, osg1) = vertex_sigs();
        let p = vpp1_program(&vertex_part(&code), Some(&isg1), Some(&osg1)).unwrap();
        assert_eq!(p.code[..12], words(&code[..3])[..]);
        assert!(matches!(&p.io, StageIo::Vs { inputs, .. } if inputs.len() == 2));
    }

    #[test]
    fn takes_a_depth_output_without_a_register() {
        let code = words(&[S_ENDPGM]);
        let bytes = part(STAGE_PS, 8, [2, 0x11, 4, 0, 0], &[], &code);
        let osg1 = sig(&[("SV_Target", 0, 64, 0, 0xF), ("SV_Depth", 0, 65, u32::MAX, 1)]);
        assert!(vpp1_program(&bytes, None, Some(&osg1)).is_ok());
        let bad = sig(&[("TEXCOORD", 0, 0, u32::MAX, 0xF)]);
        assert!(vpp1_program(&bytes, Some(&bad), None).is_err());
    }

    #[test]
    fn moves_branches_over_rewritten_fetches() {
        let mut code = vertex_code();
        // s_cbranch_execz over the two fetches to the s_waitcnt vmcnt(0).
        code[7] = 0xBF88_0004;
        let (isg1, osg1) = vertex_sigs();
        let p = vpp1_program(&vertex_part(&code), Some(&isg1), Some(&osg1)).unwrap();
        let insts = gfx10::decode(&p.code).unwrap();
        let branch = insts.iter().find(|i| i.name() == Some("s_cbranch_execz")).unwrap();
        let target = branch.offset + 4 + 4 * usize::from(branch.words[0] as u16);
        let landed = insts.iter().find(|i| i.offset == target).unwrap();
        assert_eq!(landed.words, [0xBF8C_3F70]);
    }

    #[test]
    fn refuses_fetches_it_cannot_express() {
        let (isg1, osg1) = vertex_sigs();
        // The descriptor read by something other than a fetch.
        let mut code = vertex_code();
        code[6] = 0x7E0E_020C; // v_mov_b32 v7, s12
        assert!(matches!(
            vpp1_program(&vertex_part(&code), Some(&isg1), Some(&osg1)),
            Err(Unsupported { .. })
        ));
        // A typed load of another format (32_FLOAT) for the RGBA8 element.
        let mut code = vertex_code();
        code[8] = 0xE9C3_2000 & !(0x7F << 19) | 22 << 19;
        assert!(matches!(
            vpp1_program(&vertex_part(&code), Some(&isg1), Some(&osg1)),
            Err(Unsupported { .. })
        ));
        // A fetch at an offset no element covers.
        let mut code = vertex_code();
        code[10] = 0xE034_2000 | 0x40;
        assert!(matches!(
            vpp1_program(&vertex_part(&code), Some(&isg1), Some(&osg1)),
            Err(Unsupported { .. })
        ));
        // Code that reads its own address.
        let mut code = vertex_code();
        code[6] = 0xBE80_1F00; // s_getpc_b64 s[0:1]
        assert!(vpp1_program(&vertex_part(&code), Some(&isg1), Some(&osg1)).is_err());
    }

    #[test]
    fn keeps_a_vertex_program_without_inputs() {
        let code = words(&[0xF800_08CF, 0x0000_0000, S_ENDPGM, S_CODE_END]);
        let bytes = part(STAGE_VS, 8, [0, 0, 0, 0, 0], &[], &code);
        let osg1 = sig(&[("SV_Position", 0, 1, 0, 0xF)]);
        let p = vpp1_program(&bytes, None, Some(&osg1)).unwrap();
        assert_eq!(p.code, code);
        assert_eq!(p.io, StageIo::Vs { inputs: vec![], outputs: vec![] });
    }
}

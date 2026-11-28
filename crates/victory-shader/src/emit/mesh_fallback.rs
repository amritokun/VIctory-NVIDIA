//! Mesh programs on hosts without mesh shaders (Pascal, RDNA1 and older).
//!
//! The mesh program runs as a compute shader with the same thread group
//! ([`translate_mesh_as_compute`]): what the mesh shader would export, it
//! stores into a buffer, one record per group ([`super::SLOT_MESH_OUT`]),
//! every primitive of the group culled first. A plain triangle-list draw of
//! three vertices per primitive slot then draws the records with the vertex
//! shader made here ([`mesh_fallback_vs`]): vertex `v` is corner `v % 3` of
//! primitive slot `v / 3`, whose index names the vertex of its group it
//! reads. A culled slot names vertex 0 three times, a triangle without
//! area, as the mesh shader's culled primitives are.
//!
//! The vertex shader's outputs are the pixel shader's inputs, register for
//! register, each taken from the mesh output of the same semantic (vertex
//! or per-primitive), so it links with the pixel shader the title made for
//! the mesh stage. A per-primitive output is the same at all three corners,
//! so the pixel shader's constant input reads it whatever the provoking
//! vertex. The position and any clip and cull distances follow in rows of
//! their own when the pixel shader does not read them.

use super::bitcode::{Attr, Bin, Cast, Term, V};
use super::container::SigElement;
use super::shader::{MESH_OUT_HEADER, MeshOutLayout, SLOT_MESH_OUT, Shader};
use crate::ShaderError;
use crate::dxbc::{Container, FourCC};
use crate::native::HwStage;

use super::HostShader;

/// Translates a console container's mesh program as a compute shader whose
/// outputs go to the [`SLOT_MESH_OUT`] buffer (see the module notes). The
/// container carries its [`MeshOutLayout`] ([`MeshOutLayout::of`]).
pub fn translate_mesh_as_compute(container: &[u8]) -> Result<HostShader, ShaderError> {
    let shader = super::lower::with_mesh_as_compute(|| super::translate(container))?;
    if shader.stage != HwStage::Ms || MeshOutLayout::of(&shader.dxil).is_none() {
        return Err(ShaderError::Unsupported {
            offset: 0,
            what: "a mesh fallback for a program that is not a mesh program",
        });
    }
    Ok(shader)
}

/// Where one vertex shader output comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Source {
    /// Element `n` of the mesh stage's vertex outputs.
    Vertex(usize),
    /// Element `n` of its per-primitive outputs.
    Primitive(usize),
    /// Nothing the mesh stage writes: zeros.
    Zero,
}

/// Semantic kinds a vertex shader outputs: arbitrary, position, clip and
/// cull distances. The pixel shader's other inputs (primitive id, front
/// face, barycentrics, ...) are the rasteriser's.
fn passed(kind: u8) -> bool {
    matches!(kind, 0 | 3 | 6 | 7)
}

/// The vertex shader that draws the records of the mesh-as-compute shader
/// `cs` (its DXIL container, as [`translate_mesh_as_compute`] made it) for
/// the pixel shader `ps` (its translated container, if the pipeline has
/// one). It reads the records through the root SRV [`SLOT_MESH_OUT`] and
/// nothing else.
pub fn mesh_fallback_vs(cs: &[u8], ps: Option<&[u8]>) -> Result<HostShader, ShaderError> {
    let layout = MeshOutLayout::of(cs).ok_or(ShaderError::Malformed(
        "a mesh fallback compute shader without its layout",
    ))?;
    let ps_inputs = match ps {
        Some(ps) => {
            let c = Container::parse(ps)?;
            match c.part(FourCC::ISG1) {
                Some(part) => super::signature(part.data)?,
                None => Vec::new(),
            }
        }
        None => Vec::new(),
    };
    Ok(HostShader {
        stage: HwStage::Vs,
        dxil: build(&layout, &ps_inputs)?,
        user_data: Vec::new(),
        samplers: Vec::new(),
        static_samplers: Vec::new(),
        root_cbvs: Vec::new(),
        root_srvs: vec![SLOT_MESH_OUT],
        root_uavs: Vec::new(),
        root_indexed_views: Vec::new(),
    })
}

/// The vertex shader's outputs: the pixel shader's inputs it can give,
/// then the position, clip and cull distances not among them.
fn outputs(layout: &MeshOutLayout, ps_inputs: &[SigElement]) -> Vec<(SigElement, Source)> {
    let find = |e: &SigElement| -> Source {
        let same = |o: &SigElement| {
            o.kind == e.kind
                && o.index == e.index
                && (e.kind != 0 || o.name.eq_ignore_ascii_case(&e.name))
        };
        if let Some(n) = layout.outputs.iter().position(same) {
            Source::Vertex(n)
        } else if let Some(n) = layout.prims.iter().position(same) {
            Source::Primitive(n)
        } else {
            Source::Zero
        }
    };
    let mut out: Vec<(SigElement, Source)> = Vec::new();
    for e in ps_inputs
        .iter()
        .filter(|e| passed(e.kind) && e.row.is_some())
    {
        let mut o = e.clone();
        o.usage = (1 << o.cols) - 1;
        o.half = false;
        out.push((o, find(e)));
    }
    // The position, clip and cull distances the pixel shader does not
    // read: rows past its inputs, one element a row.
    let mut row = out
        .iter()
        .filter_map(|(e, _)| e.row)
        .max()
        .map_or(0, |r| r + 1);
    for (n, e) in layout.outputs.iter().enumerate() {
        if !matches!(e.kind, 3 | 6 | 7) || out.iter().any(|(_, s)| *s == Source::Vertex(n)) {
            continue;
        }
        let mut o = e.clone();
        o.row = Some(row);
        o.col = 0;
        o.usage = (1 << o.cols) - 1;
        o.half = false;
        o.interp = if e.kind == 3 { 4 } else { 2 };
        row += 1;
        out.push((o, Source::Vertex(n)));
    }
    out
}

fn build(layout: &MeshOutLayout, ps_inputs: &[SigElement]) -> Result<Vec<u8>, ShaderError> {
    let unsupported = |what| ShaderError::Unsupported { offset: 0, what };
    if layout.primitives == 0 {
        return Err(unsupported(
            "a mesh fallback for a program without primitives",
        ));
    }
    let outs = outputs(layout, ps_inputs);
    if !outs.iter().any(|(e, _)| e.kind == 3) {
        return Err(unsupported(
            "a mesh fallback for a program without a position",
        ));
    }
    if outs.iter().any(|(e, _)| e.row.is_some_and(|r| r >= 32)) {
        return Err(unsupported("a mesh fallback with more than 32 output rows"));
    }
    let mut s = Shader::new(false);
    s.inputs = vec![SigElement {
        name: "SV_VertexID".into(),
        index: 0,
        kind: 1,
        comp: 5,
        interp: 0,
        row: Some(0),
        col: 0,
        cols: 1,
        usage: 1,
        half: false,
    }];
    s.outputs = outs.iter().map(|(e, _)| e.clone()).collect();
    let b = s.entry;
    let k = |s: &mut Shader, n: u32| s.m.i32(n);
    let i32t = s.t.i32;
    let undef = s.m.undef(i32t);
    let (zero, col0) = (k(&mut s, 0), s.m.i8(0));
    let vertex = s.op(
        b,
        "loadInput.i32",
        Attr::ReadNone,
        i32t,
        4,
        &[zero, zero, col0, undef],
    );
    let handle = s.root_srv_handle(SLOT_MESH_OUT);

    // Corner `vertex % 3` of primitive slot `vertex / 3`: slot `p` of group
    // `g`, the record of the group from the buffer's header on.
    let three = k(&mut s, 3);
    let slot = s.m.bin(b, Bin::UDiv, vertex, three);
    let corner = s.m.bin(b, Bin::URem, vertex, three);
    let per_group = k(&mut s, layout.primitives);
    let group = s.m.bin(b, Bin::UDiv, slot, per_group);
    let prim = s.m.bin(b, Bin::URem, slot, per_group);
    let bytes = k(&mut s, layout.group_bytes());
    let record = s.m.bin(b, Bin::Mul, group, bytes);
    let header = k(&mut s, MESH_OUT_HEADER + layout.primitives_at());
    let prims = s.m.bin(b, Bin::Add, record, header);
    let prim_bytes = k(&mut s, 4 * layout.primitive_dwords());
    let at = s.m.bin(b, Bin::Mul, prim, prim_bytes);
    let primitive = s.m.bin(b, Bin::Add, prims, at);
    let four = k(&mut s, 4);
    let at = s.m.bin(b, Bin::Mul, corner, four);
    let at = s.m.bin(b, Bin::Add, primitive, at);
    let index = load(&mut s, handle, at);
    let index = s.m.cast(b, Cast::Bitcast, index, i32t);
    let header = k(&mut s, MESH_OUT_HEADER);
    let vertices = s.m.bin(b, Bin::Add, record, header);
    let vertex_bytes = k(&mut s, 4 * layout.vertex_dwords());
    let at = s.m.bin(b, Bin::Mul, index, vertex_bytes);
    let vertex = s.m.bin(b, Bin::Add, vertices, at);

    for (id, (e, source)) in outs.iter().enumerate() {
        let float = e.comp == 9;
        for col in 0..e.cols {
            let from = match *source {
                Source::Vertex(n) if col < layout.outputs[n].cols => {
                    Some((vertex, layout.element_dword(false, n)))
                }
                Source::Primitive(n) if col < layout.prims[n].cols => {
                    Some((primitive, 3 + layout.element_dword(true, n)))
                }
                _ => None,
            };
            let value = match from {
                Some((base, dword)) => {
                    let offset = k(&mut s, 4 * (dword + u32::from(col)));
                    let at = s.m.bin(b, Bin::Add, base, offset);
                    let f = load(&mut s, handle, at);
                    if float {
                        f
                    } else {
                        s.m.cast(b, Cast::Bitcast, f, i32t)
                    }
                }
                None if float => s.m.f32(0),
                None => zero,
            };
            let name = if float {
                "storeOutput.f32"
            } else {
                "storeOutput.i32"
            };
            let args = [k(&mut s, id as u32), zero, s.m.i8(col), value];
            let void = s.t.void;
            s.op(b, name, Attr::NoUnwind, void, 5, &args);
        }
    }
    s.m.terminate(b, Term::Ret);
    Ok(s.finish())
}

/// The dword at byte `at` of the raw buffer `handle`, as a float.
fn load(s: &mut Shader, handle: V, at: V) -> V {
    let b = s.entry;
    let i32t = s.t.i32;
    let undef = s.m.undef(i32t);
    let (mask, align) = (s.m.i8(1), s.m.i32(4));
    let res = s.t.res_ret;
    let r = s.op(
        b,
        "rawBufferLoad.f32",
        Attr::ReadOnly,
        res,
        139,
        &[handle, at, undef, mask, align],
    );
    s.m.extract(b, r, 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn element(name: &str, kind: u8, comp: u8, row: u32, cols: u8) -> SigElement {
        SigElement {
            name: name.into(),
            index: 0,
            kind,
            comp,
            interp: if kind == 3 { 4 } else { 2 },
            row: Some(row),
            col: 0,
            cols,
            usage: (1 << cols) - 1,
            half: false,
        }
    }

    fn layout() -> MeshOutLayout {
        MeshOutLayout {
            vertices: 64,
            primitives: 126,
            outputs: vec![
                element("SV_Position", 3, 9, 0, 4),
                element("TEXCOORD", 0, 9, 1, 2),
                element("SV_ClipDistance", 6, 9, 2, 1),
            ],
            prims: vec![element("MATERIAL", 0, 5, 3, 1)],
        }
    }

    #[test]
    fn record_layout() {
        let l = layout();
        assert_eq!(l.vertex_dwords(), 7);
        assert_eq!(l.primitive_dwords(), 4);
        assert_eq!(l.primitives_at(), 64 * 7 * 4);
        assert_eq!(l.group_bytes(), 64 * 7 * 4 + 126 * 4 * 4);
        assert_eq!(l.element_dword(false, 2), 6);
        assert_eq!(l.element_dword(true, 0), 0);
    }

    #[test]
    fn layout_part_round_trips() {
        let l = layout();
        let part = l.to_part();
        let c = super::super::container::build(&[(b"PRIV", &part)]);
        assert_eq!(MeshOutLayout::of(&c), Some(l));
    }

    #[test]
    fn outputs_follow_the_pixel_inputs() {
        let l = layout();
        // The pixel shader reads the texture coordinate at row 0 and the
        // material at row 1 (registers of its own), not the position.
        let mut uv = element("texcoord", 0, 9, 0, 2);
        uv.interp = 2;
        let mut material = element("MATERIAL", 0, 5, 1, 1);
        material.interp = 1;
        let missing = element("COLOR", 0, 9, 2, 4);
        let front = element("SV_IsFrontFace", 13, 5, 3, 1);
        let outs = outputs(&l, &[uv, material, missing, front]);
        let got: Vec<(&str, Option<u32>, Source)> = outs
            .iter()
            .map(|(e, s)| (e.name.as_str(), e.row, *s))
            .collect();
        assert_eq!(
            got,
            vec![
                ("texcoord", Some(0), Source::Vertex(1)),
                ("MATERIAL", Some(1), Source::Primitive(0)),
                ("COLOR", Some(2), Source::Zero),
                ("SV_Position", Some(3), Source::Vertex(0)),
                ("SV_ClipDistance", Some(4), Source::Vertex(2)),
            ]
        );
    }

    #[test]
    fn vertex_shader_builds() {
        let l = layout();
        let part = l.to_part();
        let cs = super::super::container::build(&[(b"PRIV", &part)]);
        let vs = mesh_fallback_vs(&cs, None).unwrap();
        assert_eq!(vs.root_srvs, [SLOT_MESH_OUT]);
        let c = Container::parse(&vs.dxil).unwrap();
        let outs = super::super::signature(c.part(FourCC::OSG1).unwrap().data).unwrap();
        assert!(outs.iter().any(|e| e.kind == 3));
        assert!(c.part(FourCC::DXIL).is_some());
    }
}

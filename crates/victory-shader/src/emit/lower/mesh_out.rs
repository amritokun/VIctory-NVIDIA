//! Mesh programs lowered as compute shaders, for hosts without mesh shaders
//! (`super::super::mesh_fallback`).

use super::super::bitcode::{Bin, V, pred};
use super::super::shader::{MeshOutLayout, SLOT_MESH_OUT, USER_MESH_FIRST_GROUP, USER_MESH_RECORD_BASE};
use super::{Attr, Lower, Val, Why};
use crate::native::RootType;

thread_local! {
    /// See [`with_mesh_as_compute`].
    static MESH_AS_COMPUTE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Runs `f` with mesh programs lowered as compute shaders, for hosts without
/// mesh shaders: the same thread group and code, the outputs stored into
/// the [`SLOT_MESH_OUT`] buffer by the layout the container's
/// [`MeshOutLayout`] part names instead of exported (the shader's
/// `shader::MESH_OUT_PART`), the group numbered from the user-data word
/// [`USER_MESH_FIRST_GROUP`] on and its records from the word
/// [`USER_MESH_RECORD_BASE`] on. Lane n writes vertex n and primitive n, as in the mesh shader,
/// and every primitive of the group starts culled (indices 0, no area).
pub(crate) fn with_mesh_as_compute<R>(f: impl FnOnce() -> R) -> R {
    MESH_AS_COMPUTE.with(|on| on.set(true));
    let r = f();
    MESH_AS_COMPUTE.with(|on| on.set(false));
    r
}

pub(super) fn mesh_as_compute() -> bool {
    MESH_AS_COMPUTE.with(std::cell::Cell::get)
}

/// A mesh program lowered as a compute shader ([`with_mesh_as_compute`]):
/// its output buffer and where its group's record begins in it.
pub(super) struct MeshOut {
    pub(super) layout: MeshOutLayout,
    /// The [`SLOT_MESH_OUT`] handle.
    pub(super) handle: V,
    /// The byte offset of the group's record.
    pub(super) record: V,
    /// The number of the title's group the dispatch's group 0 stands for.
    pub(super) first_group: V,
}

impl Lower<'_> {
    /// Mesh as compute ([`with_mesh_as_compute`]): the output buffer, the
    /// group's record in it, and every primitive of the group culled. The
    /// counts are the declared maxima, capped at the lanes: lane n writes
    /// only vertex n and primitive n, and the mesh shader's primitives past
    /// the lanes are culled ones (`mesh_prologue`), as are those that name
    /// a vertex no lane writes (`emit_indices`).
    pub(super) fn mesh_out_prologue(
        &mut self,
        mut mesh: super::super::shader::Mesh,
        threads: u32,
    ) -> Result<(), Why> {
        mesh.max_vertices = mesh.max_vertices.min(threads);
        mesh.max_primitives = mesh.max_primitives.min(threads);
        self.s.mesh = Some(mesh);
        let layout = MeshOutLayout {
            vertices: mesh.max_vertices,
            primitives: mesh.max_primitives,
            outputs: self.s.outputs.clone(),
            prims: self.s.prims.clone(),
        };
        let e = self.s.entry;
        let handle = self.s.root_uav_handle(SLOT_MESH_OUT);
        let zero = self.s.m.i32(0);
        let first_group = self.host_word(RootType::Other(USER_MESH_FIRST_GROUP), 0, 0);
        let Val::I32(group) = self.compute_id("groupId.i32", 94, 0) else {
            unreachable!()
        };
        let base = self.host_word(RootType::Other(USER_MESH_RECORD_BASE), 0, 0);
        let slot = self.s.m.bin(e, Bin::Add, group, base);
        let bytes = self.s.m.i32(layout.group_bytes());
        let record = self.s.m.bin(e, Bin::Mul, slot, bytes);
        let primitives = layout.primitives;
        self.mesh_out = Some(MeshOut {
            layout,
            handle,
            record,
            first_group,
        });
        let flat = self.mesh_thread();
        let guard = (threads > primitives).then(|| {
            let p = self.s.m.i32(primitives);
            self.s.m.cmp(e, pred::IULT, flat, p)
        });
        let at = self.begin_guarded(guard);
        self.mesh_out_indices([zero; 3]);
        self.end_guarded(at, &[]);
        Ok(())
    }

    /// Mesh as compute: the byte offset of dword `dword` of the lane's
    /// vertex (`prim` false) or of the lane's primitive (`prim` true, its
    /// indices first).
    fn mesh_out_at(&mut self, prim: bool, dword: u32) -> V {
        let mo = self.mesh_out.as_ref().expect("mesh as compute");
        let (stride, start) = if prim {
            (mo.layout.primitive_dwords(), mo.layout.primitives_at())
        } else {
            (mo.layout.vertex_dwords(), 0)
        };
        let record = mo.record;
        let flat = self.mesh_thread();
        let c = self.cur;
        let stride = self.s.m.i32(4 * stride);
        let at = self.s.m.bin(c, Bin::Mul, flat, stride);
        let fixed = self.s.m.i32(start + 4 * dword);
        let at = self.s.m.bin(c, Bin::Add, at, fixed);
        self.s.m.bin(c, Bin::Add, at, record)
    }

    /// Mesh as compute: up to four dwords stored from byte `at` of the
    /// output buffer.
    fn mesh_out_store(&mut self, at: V, values: &[V]) {
        let handle = self.mesh_out.as_ref().expect("mesh as compute").handle;
        let i32t = self.s.t.i32;
        let iu = self.s.m.undef(i32t);
        let mut v = [iu; 4];
        v[..values.len()].copy_from_slice(values);
        let mask = self.s.m.i8((1u8 << values.len()) - 1);
        let align = self.s.m.i32(4);
        let void = self.s.t.void;
        self.s.op(
            self.cur,
            "rawBufferStore.i32",
            Attr::NoUnwind,
            void,
            140,
            &[handle, at, iu, v[0], v[1], v[2], v[3], mask, align],
        );
    }

    /// Mesh as compute: the lane's primitive's three vertex indices.
    pub(super) fn mesh_out_indices(&mut self, indices: [V; 3]) {
        let at = self.mesh_out_at(true, 0);
        self.mesh_out_store(at, &indices);
    }

    /// Mesh as compute: channel `col` of output element `id` (a vertex
    /// output, or a per-primitive one with `prim`), as its 32 bits.
    pub(super) fn mesh_out_value(&mut self, prim: bool, id: usize, col: u8, bits: V) {
        let mo = self.mesh_out.as_ref().expect("mesh as compute");
        let dword = mo.layout.element_dword(prim, id) + u32::from(col) + if prim { 3 } else { 0 };
        let at = self.mesh_out_at(prim, dword);
        self.mesh_out_store(at, &[bits]);
        let els = if prim {
            &mut self.s.prims
        } else {
            &mut self.s.outputs
        };
        els[id].usage |= 1 << col;
    }
}

//! Many small reads of a card-steps level, gathered by a native helper
//! (`VICTORY_CARD_GATHER=1`, off otherwise). A root SRV per source and an
//! immutable table of jobs replace the read-side `CopyBufferRegion` calls;
//! the existing intermediate buffer, copy-outs and dependency levels stay.
//! This is a command-recording experiment, not a change to memory coherence.

use super::*;
use std::sync::atomic::{AtomicU64, Ordering};

/// Enough read commands removed to amortise the helper's dispatch and jobs.
/// Several sources share a level; judge the number per source on average.
pub(super) const MIN_JOBS_PER_SOURCE: usize = 32;
const JOB_BYTES: usize = 12;
const ADDRESS_END: u64 = 1 << 32;

pub(super) fn on() -> bool {
    crate::asked_for!("VICTORY_CARD_GATHER")
}

const SOURCE: &str = r#"
#define RS "RootConstants(num32BitConstants=1, b0), SRV(t0), SRV(t1), UAV(u0)"
cbuffer Batch : register(b0) { uint first_job; };
ByteAddressBuffer source : register(t0);
ByteAddressBuffer jobs : register(t1);
RWByteAddressBuffer output : register(u0);
[RootSignature(RS)]
[numthreads(64, 1, 1)]
void main(uint3 group : SV_GroupID, uint thread : SV_GroupIndex) {
    uint3 job = jobs.Load3((first_job + group.x) * 12u);
    for (uint at = thread * 4u; at < job.z; at += 256u) {
        output.Store(job.y + at, source.Load(job.x + at));
    }
}
"#;

struct Pipeline {
    root: ID3D12RootSignature,
    pso: ID3D12PipelineState,
}

// SAFETY: immutable D3D12 objects are free-threaded.
unsafe impl Send for Pipeline {}
// SAFETY: as above.
unsafe impl Sync for Pipeline {}

fn make(device: &ID3D12Device) -> windows::core::Result<Pipeline> {
    let code = crate::hlsl::compile_compute("card-steps gather", SOURCE)?;
    // SAFETY: compiled bytecode with its own root signature.
    unsafe {
        let root: ID3D12RootSignature = device.CreateRootSignature(0, &code)?;
        let pso = device.CreateComputePipelineState(&D3D12_COMPUTE_PIPELINE_STATE_DESC {
            pRootSignature: std::mem::transmute_copy(&root),
            CS: D3D12_SHADER_BYTECODE { pShaderBytecode: code.as_ptr().cast(), BytecodeLength: code.len() },
            ..Default::default()
        })?;
        Ok(Pipeline { root, pso })
    }
}

fn pipeline() -> Option<&'static Pipeline> {
    static MADE: OnceLock<Option<Pipeline>> = OnceLock::new();
    MADE.get_or_init(|| {
        let host = host()?;
        match make(&host.device) {
            Ok(pipeline) => Some(pipeline),
            Err(e) => {
                tracing::warn!(error = %e, "VICTORY_CARD_GATHER: no native gather helper; card steps use copies");
                None
            }
        }
    }).as_ref()
}

#[derive(Clone, Copy)]
struct Buffer {
    id: usize,
    width: u64,
    readable: bool,
    writable: bool,
}

fn buffer(resource: &ID3D12Resource) -> Buffer {
    // SAFETY: a live resource; a descriptor is plain data.
    let desc = unsafe { resource.GetDesc() };
    let is_buffer = desc.Dimension == D3D12_RESOURCE_DIMENSION_BUFFER;
    Buffer {
        id: resource.as_raw() as usize,
        width: desc.Width,
        readable: is_buffer && desc.Flags & D3D12_RESOURCE_FLAG_DENY_SHADER_RESOURCE == D3D12_RESOURCE_FLAG_NONE,
        writable: is_buffer && desc.Flags & D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS != D3D12_RESOURCE_FLAG_NONE,
    }
}

#[derive(Clone, Copy)]
struct Read {
    source: usize,
    offset: u64,
    at: u64,
    len: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Job {
    source: u32,
    at: u32,
    len: u32,
}

#[derive(Debug, PartialEq, Eq)]
struct Group {
    source: usize,
    first: u32,
    count: u32,
}

#[derive(Debug, PartialEq, Eq)]
struct Plan {
    jobs: Vec<Job>,
    groups: Vec<Group>,
    bytes: u64,
}

/// A whole level is eligible, or no gather is recorded. Unlike the ordered
/// copy commands, parallel stores must not overlap, even across sources.
fn plan(reads: &[Read], sources: &[Buffer], between: Buffer, min_jobs: usize) -> Option<Plan> {
    if reads.is_empty() || !between.writable {
        return None;
    }
    let mut jobs = vec![Vec::new(); sources.len()];
    let mut destinations = Vec::with_capacity(reads.len());
    let mut bytes = 0u64;
    for r in reads {
        let source = sources.get(r.source)?;
        let end = r.offset.checked_add(r.len)?;
        let out_end = r.at.checked_add(r.len)?;
        if !source.readable || source.id == between.id || r.len == 0
            || !r.offset.is_multiple_of(4) || !r.at.is_multiple_of(4) || !r.len.is_multiple_of(4)
            || end > source.width || end > ADDRESS_END || out_end > between.width || out_end > BETWEEN
        {
            return None;
        }
        jobs[r.source].push(Job { source: u32::try_from(r.offset).ok()?, at: u32::try_from(r.at).ok()?, len: u32::try_from(r.len).ok()? });
        destinations.push((r.at, out_end));
        bytes = bytes.checked_add(r.len)?;
    }
    destinations.sort_unstable();
    if destinations.windows(2).any(|w| w[0].1 > w[1].0) {
        return None;
    }
    let groups = jobs.iter().filter(|j| !j.is_empty()).count();
    if reads.len() < min_jobs.max(1).checked_mul(groups)?
        || reads.len().checked_mul(JOB_BYTES)? > u32::MAX as usize
    {
        return None;
    }
    let mut out = Plan { jobs: Vec::with_capacity(reads.len()), groups: Vec::with_capacity(groups), bytes };
    for (source, mut jobs) in jobs.into_iter().enumerate().filter(|(_, j)| !j.is_empty()) {
        out.groups.push(Group { source, first: u32::try_from(out.jobs.len()).ok()?, count: u32::try_from(jobs.len()).ok()? });
        out.jobs.append(&mut jobs);
    }
    Some(out)
}

pub(super) struct Prepared {
    pipeline: &'static Pipeline,
    plan: Plan,
    sources: Vec<ID3D12Resource>,
    jobs: u64,
}

/// A level needs this many or fewer distinct sources to meet the average
/// jobs/source threshold. Division also rejects products that would overflow
/// the checked multiplication in `plan` without computing that product.
fn source_budget(reads: usize, min_jobs: usize) -> usize {
    reads / min_jobs.max(1)
}

#[cfg(test)]
thread_local! {
    /// The former full collector, for same-process admission measurements.
    static TEST_LATE_SOURCE_ADMISSION: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

#[cfg(test)]
fn with_late_source_admission<R>(late: bool, f: impl FnOnce() -> R) -> R {
    struct Restore(bool);
    impl Drop for Restore {
        fn drop(&mut self) { TEST_LATE_SOURCE_ADMISSION.set(self.0); }
    }
    let _restore = Restore(TEST_LATE_SOURCE_ADMISSION.replace(late));
    f()
}

fn collect_sources(
    reads: &[(&ID3D12Resource, u64, u64, u64)],
    min_jobs: usize,
) -> Option<(Vec<ID3D12Resource>, Vec<Read>)> {
    let mut sources: Vec<ID3D12Resource> = Vec::new();
    let mut ranges = Vec::with_capacity(reads.len());
    #[cfg(test)]
    if TEST_LATE_SOURCE_ADMISSION.get() {
        // Keep the former collector only in tests. Accepted-path controls
        // measure the new bound as well as savings on refused levels.
        for &(source, offset, at, len) in reads {
            let index = sources.iter().position(|s| s.as_raw() == source.as_raw()).unwrap_or_else(|| {
                sources.push(source.clone());
                sources.len() - 1
            });
            ranges.push(Read { source: index, offset, at, len });
        }
        return Some((sources, ranges));
    }
    let most_sources = source_budget(reads.len(), min_jobs);
    for &(source, offset, at, len) in reads {
        let index = match sources.iter().position(|s| s.as_raw() == source.as_raw()) {
            Some(index) => index,
            None => {
                // Later reads can only add sources: once this budget is
                // exceeded, plan() must refuse the whole level anyway.
                if sources.len() == most_sources {
                    return None;
                }
                sources.push(source.clone());
                sources.len() - 1
            }
        };
        ranges.push(Read { source: index, offset, at, len });
    }
    Some((sources, ranges))
}

/// Checks every read, makes the helper and writes a fresh immutable jobs
/// table before the first barrier. A failure leaves the copy path intact.
pub(super) fn prepare(
    list: &HostList,
    between: &ID3D12Resource,
    reads: &[(&ID3D12Resource, u64, u64, u64)],
    min_jobs: usize,
) -> Option<Prepared> {
    if reads.len() < min_jobs.max(1) {
        return None;
    }
    let (sources, ranges) = collect_sources(reads, min_jobs)?;
    let buffers: Vec<_> = sources.iter().map(buffer).collect();
    let plan = plan(&ranges, &buffers, buffer(between), min_jobs)?;
    let pipeline = pipeline()?;
    // scratch_held allocates a new span for every level and holds the chunk
    // until Own.list is reset, after its flight has landed. No later level
    // or submission can overwrite jobs that the card has not read yet.
    let (_, jobs, data) = list.scratch_held((plan.jobs.len() * JOB_BYTES) as u64)?;
    for (i, job) in plan.jobs.iter().enumerate() {
        // SAFETY: this newly allocated span has exactly these jobs' bytes,
        // and only this preparation writes it before the GPU reads it.
        unsafe { data.add(i * JOB_BYTES).cast::<[u32; 3]>().write_unaligned([job.source, job.at, job.len]) };
    }
    for source in &sources {
        list.keep(source);
    }
    Some(Prepared { pipeline, plan, sources, jobs })
}

impl Prepared {
    /// Sources are shader-readable, the intermediate buffer is a UAV; the
    /// caller transitions it before running any of the original copy-outs.
    pub(super) fn record(&self, list: &ID3D12GraphicsCommandList, between: &ID3D12Resource) {
        let mut dispatches = 0u64;
        // SAFETY: open direct list, live buffers, checked disjoint jobs in
        // range; the immutable upload lives until the list is reset.
        unsafe {
            list.SetComputeRootSignature(&self.pipeline.root);
            list.SetPipelineState(&self.pipeline.pso);
            list.SetComputeRootShaderResourceView(2, self.jobs);
            list.SetComputeRootUnorderedAccessView(3, between.GetGPUVirtualAddress());
            for group in &self.plan.groups {
                list.SetComputeRootShaderResourceView(1, self.sources[group.source].GetGPUVirtualAddress());
                for (first, count) in dispatch_parts(group) {
                    list.SetComputeRoot32BitConstant(0, first, 0);
                    list.Dispatch(count, 1, 1);
                    dispatches += 1;
                }
            }
        }
        GATHERED[0].fetch_add(self.plan.jobs.len() as u64, Ordering::Relaxed);
        GATHERED[1].fetch_add(self.plan.bytes, Ordering::Relaxed);
        GATHERED[2].fetch_add(dispatches, Ordering::Relaxed);
    }
}

/// Job indices remain absolute when a source exceeds one dispatch's limit.
fn dispatch_parts(group: &Group) -> impl Iterator<Item = (u32, u32)> + '_ {
    const MOST: u32 = D3D12_CS_DISPATCH_MAX_THREAD_GROUPS_PER_DIMENSION;
    (0..group.count).step_by(MOST as usize).map(move |done| (group.first + done, (group.count - done).min(MOST)))
}

/// Jobs, bytes, dispatches and read-side copy commands since the last line.
static GATHERED: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];

pub(super) fn copied(jobs: usize) {
    GATHERED[3].fetch_add(jobs as u64, Ordering::Relaxed);
}

pub(super) fn log(frames: f64) {
    let n = GATHERED.each_ref().map(|n| n.swap(0, Ordering::Relaxed) as f64 / frames);
    if n[0] == 0.0 && n[3] == 0.0 {
        return;
    }
    tracing::info!(
        "card-steps native gather per frame (VICTORY_CARD_GATHER={}): {:.1} jobs, {:.1} KB in {:.1} dispatches; {:.1} read-side copy commands (off, below threshold or refused)",
        u8::from(on()), n[0], n[1] / 1024.0, n[2], n[3],
    );
}

#[cfg(test)]
mod bench;

#[cfg(test)]
mod tests {
    use super::*;

    fn source(id: usize, width: u64) -> Buffer {
        Buffer { id, width, readable: true, writable: false }
    }

    fn between() -> Buffer {
        Buffer { id: 99, width: BETWEEN, readable: true, writable: true }
    }

    fn read(source: usize, offset: u64, at: u64, len: u64) -> Read {
        Read { source, offset, at, len }
    }

    #[test]
    fn source_budget_matches_checked_average_threshold_at_usize_boundaries() {
        let cases = [0, 1, 2, 31, 32, 33, 63, 64, 65,
            usize::MAX / 2, usize::MAX / 2 + 1, usize::MAX - 1, usize::MAX];
        for reads in cases {
            for min_jobs in cases {
                let budget = source_budget(reads, min_jobs);
                let counts = [0, 1, 2, 3, budget.saturating_sub(1), budget, budget.saturating_add(1), usize::MAX];
                for groups in counts {
                    let late = reads != 0 && min_jobs.max(1).checked_mul(groups).is_some_and(|needed| reads >= needed);
                    let early = reads != 0 && groups <= budget;
                    assert_eq!(early, late, "reads={reads} min_jobs={min_jobs} groups={groups}");
                }
            }
        }
    }

    #[test]
    fn source_threshold_is_an_average_even_with_an_uneven_distribution() {
        let mut reads: Vec<_> = (0..64).map(|i| read(usize::from(i == 63), 0, i * 4, 4)).collect();
        let sources = [source(1, 4), source(2, 4)];
        assert_eq!(source_budget(reads.len(), 32), 2);
        assert!(plan(&reads, &sources, between(), 32).is_some(), "63 jobs plus one job still averages 32");
        reads.remove(0);
        assert_eq!(source_budget(reads.len(), 32), 1);
        assert!(plan(&reads, &sources, between(), 32).is_none());
        for min_jobs in [0, 1] {
            assert_eq!(source_budget(1, min_jobs), 1);
            assert!(plan(&[read(0, 0, 0, 4)], &sources, between(), min_jobs).is_some());
        }
    }

    #[test]
    fn gather_plan_groups_sources_without_changing_bytes_or_destinations() {
        let reads = [read(1, 60, 0, 4), read(0, 4, 256, 12), read(1, 0, 512, 16)];
        let p = plan(&reads, &[source(1, 16), source(2, 64)], between(), 1).unwrap();
        assert_eq!(p.bytes, 32);
        assert_eq!(p.groups, [Group { source: 0, first: 0, count: 1 }, Group { source: 1, first: 1, count: 2 }]);
        assert_eq!(p.jobs, [Job { source: 4, at: 256, len: 12 }, Job { source: 60, at: 0, len: 4 }, Job { source: 0, at: 512, len: 16 }]);
    }

    #[test]
    fn gather_plan_requires_enough_jobs_per_source_and_keeps_end_bounds() {
        let mut reads: Vec<_> = (0..64).map(|i| read(i % 2, i as u64 * 4, i as u64 * 256, 4)).collect();
        let sources = [source(1, 256), source(2, 256)];
        assert!(plan(&reads, &sources, between(), MIN_JOBS_PER_SOURCE).is_some());
        reads.pop();
        assert!(plan(&reads, &sources, between(), MIN_JOBS_PER_SOURCE).is_none());
        let last = read(0, ADDRESS_END - 4, BETWEEN - 4, 4);
        assert!(plan(&[last], &[source(1, ADDRESS_END)], between(), 1).is_some());
        assert!(plan(&[read(0, ADDRESS_END - 4, 0, 8)], &[source(1, ADDRESS_END + 4)], between(), 1).is_none());
        assert!(plan(&[read(0, 0, BETWEEN - 4, 8)], &[source(1, 8)], between(), 1).is_none());
        assert!(plan(&[read(0, u64::MAX - 3, 0, 8)], &[source(1, u64::MAX)], between(), 1).is_none());
    }

    #[test]
    fn gather_plan_refuses_whole_level_for_unaligned_overlapping_or_unsuitable_buffers() {
        let good = read(0, 0, 0, 16);
        let sources = [source(1, 4096), source(2, 4096)];
        for bad in [read(0, 1, 256, 4), read(0, 0, 257, 4), read(0, 0, 256, 7), read(1, 0, 12, 16), read(0, 0, 256, 0), read(2, 0, 256, 4)] {
            assert!(plan(&[good, bad], &sources, between(), 1).is_none());
        }
        let mut denied = source(1, 4096);
        denied.readable = false;
        assert!(plan(&[good], &[denied], between(), 1).is_none());
        assert!(plan(&[good], &[source(99, 4096)], between(), 1).is_none());
        let mut output = between();
        output.writable = false;
        assert!(plan(&[good], &sources, output, 1).is_none());
        assert!(plan(&[], &sources, between(), 1).is_none());
        assert!(plan(&[good], &sources, between(), usize::MAX).is_none());
    }

    #[test]
    fn gather_dispatches_split_at_the_group_limit_with_absolute_job_offsets() {
        let most = D3D12_CS_DISPATCH_MAX_THREAD_GROUPS_PER_DIMENSION;
        let group = Group { source: 0, first: 7, count: most + 2 };
        assert_eq!(dispatch_parts(&group).collect::<Vec<_>>(), [(7, most), (7 + most, 2)]);
    }

    /// Both paths swap ranges between resources before another level reads
    /// them; a final unaligned level must copy. Check the whole intermediate
    /// buffer and destinations, including their padding and exact end bytes.
    #[test]
    fn native_card_gather_matches_copy_for_multiple_sources_and_unaligned_fallback() {
        let Some(host) = host() else {
            return;
        };
        for native in [false, true] {
            let (a, a_data) = host.shared_buffer(4096).unwrap();
            let (b, b_data) = host.shared_buffer(4096).unwrap();
            let (out, out_data) = host.shared_buffer(1024).unwrap();
            // SAFETY: the mappings' full sizes, with no work using them yet.
            let (a_bytes, b_bytes, out_bytes) = unsafe {
                (std::slice::from_raw_parts_mut(a_data, 4096), std::slice::from_raw_parts_mut(b_data, 4096), std::slice::from_raw_parts_mut(out_data, 1024))
            };
            for i in 0..4096 {
                a_bytes[i] = (i as u8).wrapping_mul(7) ^ (i >> 8) as u8 ^ 0x31;
                b_bytes[i] = (i as u8).wrapping_mul(13) ^ 0x87;
            }
            out_bytes.fill(0xa5);
            let (mut want_a, mut want_b, mut want_out) = (a_bytes.to_vec(), b_bytes.to_vec(), out_bytes.to_vec());
            let mut want_between = vec![0x5c; BETWEEN as usize];
            let own = host.own_list().unwrap();
            let (init, init_data) = host.upload_buffer(BETWEEN).unwrap();
            let (back, back_data) = host.shared_buffer(BETWEEN).unwrap();
            // SAFETY: upload and intermediate buffers both hold BETWEEN
            // bytes; restore COMMON before the first recorded level.
            unsafe {
                std::ptr::write_bytes(init_data, 0x5c, BETWEEN as usize);
                own.list.list.CopyBufferRegion(&own.between, 0, &init, 0, BETWEEN);
                crate::barstat::rb(&own.list.list, &[transition(&own.between, D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_COMMON)]);
            }
            own.list.keep(&init);

            let last = BETWEEN - 32;
            assert_eq!(record_with_gather(
                true, &own.list, &own.between,
                &[(&a, 32, 0, 32), (&b, 64, 256, 32), (&a, 4064, last, 32), (&a, 1024, 2048, 516)],
                &[(&a, 32, 256, 32), (&b, 64, 0, 32), (&out, 0, last, 32), (&b, 2048, 2048, 516)],
                native, 1,
            ), native);
            want_between[..32].copy_from_slice(&a_bytes[32..64]);
            want_between[256..288].copy_from_slice(&b_bytes[64..96]);
            want_between[last as usize..].copy_from_slice(&a_bytes[4064..4096]);
            want_between[2048..2564].copy_from_slice(&a_bytes[1024..1540]);
            want_a[32..64].copy_from_slice(&b_bytes[64..96]);
            want_b[64..96].copy_from_slice(&a_bytes[32..64]);
            want_b[2048..2564].copy_from_slice(&a_bytes[1024..1540]);
            want_out[..32].copy_from_slice(&a_bytes[4064..4096]);

            assert_eq!(record_with_gather(
                false, &own.list, &own.between,
                &[(&a, 32, 512, 32), (&b, 64, 768, 32)],
                &[(&out, 256, 512, 32), (&out, 512, 768, 32)], native, 1,
            ), native);
            want_between[512..544].copy_from_slice(&want_a[32..64]);
            want_between[768..800].copy_from_slice(&want_b[64..96]);
            want_out[256..288].copy_from_slice(&want_a[32..64]);
            want_out[512..544].copy_from_slice(&want_b[64..96]);

            assert!(!record_with_gather(
                false, &own.list, &own.between,
                &[(&a, 33, 1024, 7), (&b, 77, 1280, 7)],
                &[(&out, 777, 1024, 7), (&a, 1077, 1280, 7)], native, 1,
            ), "unaligned reads must retain byte-exact copy semantics");
            want_between[1024..1031].copy_from_slice(&want_a[33..40]);
            want_between[1280..1287].copy_from_slice(&want_b[77..84]);
            want_out[777..784].copy_from_slice(&want_a[33..40]);
            want_a[1077..1084].copy_from_slice(&want_b[77..84]);

            // Ordered copy reads may overlap in the intermediate buffer;
            // parallel UAV stores must refuse that whole level instead.
            assert!(!record_with_gather(
                false, &own.list, &own.between,
                &[(&a, 32, 1536, 16), (&b, 64, 1544, 16)],
                &[(&out, 840, 1536, 24)], native, 1,
            ), "overlapping intermediate writes must retain ordered copies");
            want_between[1536..1552].copy_from_slice(&want_a[32..48]);
            want_between[1544..1560].copy_from_slice(&want_b[64..80]);
            want_out[840..864].copy_from_slice(&want_between[1536..1560]);
            // SAFETY: all levels left between readable as a copy source;
            // back is a live mapped buffer of the same size.
            unsafe { own.list.list.CopyBufferRegion(&back, 0, &own.between, 0, BETWEEN) };
            own.list.close();
            host.execute(&[&own.list]);
            assert_eq!(host.log_messages(), None);
            assert_eq!(a_bytes, &want_a[..], "source/destination a, native={native}");
            assert_eq!(b_bytes, &want_b[..], "source/destination b, native={native}");
            assert_eq!(out_bytes, &want_out[..], "copy-outs and their sentinels, native={native}");
            // SAFETY: the GPU has finished writing this full mapping.
            assert_eq!(unsafe { std::slice::from_raw_parts(back_data, BETWEEN as usize) }, &want_between[..], "intermediate bytes and sentinels, native={native}");
            POOL.lock().unwrap().push(own);
        }
    }
}

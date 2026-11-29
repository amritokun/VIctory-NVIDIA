//! Copy-on-write input for the memory manager's private RT arenas. The low CPU
//! allocation is the last published CPU version (not a mirror of GPU writes).
//! Recording only edits pending chunks. Submission alone publishes them and
//! uploads through the ordinary fenced, immutable send path.
use super::*;
const CHUNK: usize = 4096;
static LIVE: AtomicUsize = AtomicUsize::new(0);
static HIGH: AtomicUsize = AtomicUsize::new(0);
pub(super) fn peak() -> usize { HIGH.load(Ordering::Relaxed) }
#[derive(Default)]
struct Pending { chunks: BTreeMap<usize, Box<[u8]>>, force: Vec<(usize,usize)> }
#[derive(Default)]
pub(super) struct Edits(Mutex<Pending>);
impl Edits {
    pub(super) fn empty(&self) -> bool {
        let p=self.0.lock().unwrap_or_else(|e|e.into_inner());
        p.chunks.is_empty() && p.force.is_empty()
    }
    pub(super) fn force(&self, from:usize,to:usize) {
        let mut p=self.0.lock().unwrap_or_else(|e|e.into_inner());
        push_dirty_runs(&mut p.force, [(from,to)]);
    }
}
impl Drop for Edits { fn drop(&mut self) { LIVE.fetch_sub(self.0.get_mut().unwrap_or_else(|e|e.into_inner()).chunks.len()*CHUNK, Ordering::Relaxed); } }
impl Shadow {
    pub(crate) fn sparse_arena(&self)->bool { self.arena_edits.is_some() }
    pub(crate) fn edit_arena(&self, at:usize, bytes:&[u8])->usize {
        let mut pending=self.arena_edits.as_ref().unwrap().0.lock().unwrap_or_else(|e|e.into_inner());
        let base=at/CHUNK*CHUNK; let off=at-base;
        assert!(off+bytes.len()<=CHUNK && base+CHUNK<=self.len as usize);
        // SAFETY: the private arena is live, and its only writer holds this lock.
        let published=unsafe{std::slice::from_raw_parts(self.data.add(base),CHUNK)};
        let current=pending.chunks.get(&base).map_or(published,|b|&**b);
        if &current[off..off+bytes.len()]==bytes { return 0; }
        let chunk=pending.chunks.entry(base).or_insert_with(||{
            let n=LIVE.fetch_add(CHUNK,Ordering::Relaxed)+CHUNK; HIGH.fetch_max(n,Ordering::Relaxed); published.into()
        });
        chunk[off..off+bytes.len()].copy_from_slice(bytes); bytes.len()
    }
    pub(super) fn publish_arena_edits(&self,address:usize,len:usize)->usize {
        let (lo,hi)=self.inside(address,len);
        if hi<=lo { return 0; }
        let mut pending=self.arena_edits.as_ref().unwrap().0.lock().unwrap_or_else(|e|e.into_inner());
        let mut runs=Vec::new();
        for (&base, data) in pending.chunks.range(lo/CHUNK*CHUNK..hi) {
            let a=lo.max(base); let b=hi.min(base+CHUNK);
            // SAFETY: this is an exclusively CPU-owned arena. This lock excludes
            // pending writers; the submission thread finishes all refreshes before staging.
            let dest=unsafe{std::slice::from_raw_parts_mut(self.data.add(a),b-a)};
            let src=&data[a-base..b-base];
            for (off,n) in word_runs(a,src,dest) {
                dest[off..off+n].copy_from_slice(&src[off..off+n]);runs.push((a+off,a+off+n));
            }
        }
        let count=pending.chunks.len();pending.chunks.retain(|&base,_| base<lo || base+CHUNK>hi);
        LIVE.fetch_sub((count-pending.chunks.len())*CHUNK,Ordering::Relaxed);
        for (a,b) in std::mem::take(&mut pending.force) {
            if b<=lo || a>=hi {pending.force.push((a,b));continue}
            runs.push((a.max(lo),b.min(hi))); if a<lo {pending.force.push((a,lo))} if b>hi {pending.force.push((hi,b))}
        }
        let runs=joined(runs);let count=runs.iter().map(|(a,b)|b-a).sum(); self.card_changed_runs(runs.into_iter());count
    }
}

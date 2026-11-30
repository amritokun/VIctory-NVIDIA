//! A readers-writer lock for what many threads read at once and few write.
//!
//! One `RwLock`'s count of readers is written by every reader, taking it and
//! letting it go: with a dozen threads reading all the time, its cache line
//! passes from core to core and each look waits for it. Here a reading thread
//! takes a lock of its own, on a line of its own, and a writer takes them all.

use std::cell::UnsafeCell;
use std::ops::{Deref, DerefMut};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{RwLock, RwLockReadGuard, RwLockWriteGuard, TryLockError};

/// Locks in a [`ManyReaders`] with [`sharded`] on: well more than the threads
/// that read all the time (threads past it share).
const LOCKS: usize = 32;

/// `VICTORY_VIEWS_SHARDED=1` (off by default): a lock for each reading thread.
/// Off, there is one lock, as before. For the descriptors' views, whose lock
/// cost the 12 threads that translate lists about 13 ms a frame of their time
/// (trace of 2026-11-29; no writer seen in it).
fn sharded() -> bool {
    // (Tests take the many locks: one is `std::sync::RwLock`.)
    if cfg!(test) {
        return true;
    }
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_VIEWS_SHARDED").is_some_and(|v| v == "1"))
}

/// How many of the locks are in use: the same for the program's whole run.
fn in_use() -> usize {
    if sharded() { LOCKS } else { 1 }
}

/// The lock this thread reads under.
fn own() -> usize {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    thread_local! {
        static OWN: usize = NEXT.fetch_add(1, Ordering::Relaxed);
    }
    // (A thread on its way out reads under the first.)
    OWN.try_with(|&own| own).unwrap_or(0) % in_use()
}

#[repr(align(128))]
struct Line(RwLock<()>);

pub(crate) struct ManyReaders<T> {
    locks: [Line; LOCKS],
    value: UnsafeCell<T>,
}

// SAFETY: as `RwLock<T>`: `value` is read only with one of the locks in use
// held to read, and written only with every lock in use held to write.
unsafe impl<T: Send + Sync> Sync for ManyReaders<T> {}

/// The value, to read.
pub(crate) struct Reading<'a, T> {
    _held: RwLockReadGuard<'a, ()>,
    value: &'a T,
}

impl<T> Deref for Reading<'_, T> {
    type Target = T;
    fn deref(&self) -> &T {
        self.value
    }
}

/// The value, to write.
pub(crate) struct Writing<'a, T> {
    _held: [Option<RwLockWriteGuard<'a, ()>>; LOCKS],
    value: &'a mut T,
}

impl<T> Deref for Writing<'_, T> {
    type Target = T;
    fn deref(&self) -> &T {
        self.value
    }
}

impl<T> DerefMut for Writing<'_, T> {
    fn deref_mut(&mut self) -> &mut T {
        self.value
    }
}

/// A lock taken at once, a poisoned one too (the value is not asked whether a
/// holder panicked); `None` if it would have to be waited for.
fn at_once<G>(tried: Result<G, TryLockError<G>>) -> Option<G> {
    match tried {
        Ok(held) => Some(held),
        Err(TryLockError::Poisoned(e)) => Some(e.into_inner()),
        Err(TryLockError::WouldBlock) => None,
    }
}

impl<T> ManyReaders<T> {
    pub(crate) const fn new(value: T) -> Self {
        ManyReaders { locks: [const { Line(RwLock::new(())) }; LOCKS], value: UnsafeCell::new(value) }
    }

    /// To read, if no writer has to be waited for.
    pub(crate) fn try_read(&self) -> Option<Reading<'_, T>> {
        let held = at_once(self.locks[own()].0.try_read())?;
        // SAFETY: held to read: no writer has all the locks.
        Some(Reading { _held: held, value: unsafe { &*self.value.get() } })
    }

    pub(crate) fn read(&self) -> Reading<'_, T> {
        let held = self.locks[own()].0.read().unwrap_or_else(|e| e.into_inner());
        // SAFETY: as above.
        Reading { _held: held, value: unsafe { &*self.value.get() } }
    }

    /// To write, if nothing has to be waited for.
    pub(crate) fn try_write(&self) -> Option<Writing<'_, T>> {
        let mut held: [Option<RwLockWriteGuard<'_, ()>>; LOCKS] = std::array::from_fn(|_| None);
        for (lock, place) in self.locks.iter().zip(&mut held).take(in_use()) {
            // (Those taken are let go with `held`.)
            *place = Some(at_once(lock.0.try_write())?);
        }
        // SAFETY: every lock in use is held to write.
        Some(Writing { _held: held, value: unsafe { &mut *self.value.get() } })
    }

    pub(crate) fn write(&self) -> Writing<'_, T> {
        let mut held: [Option<RwLockWriteGuard<'_, ()>>; LOCKS] = std::array::from_fn(|_| None);
        // In the order of the array, as every writer takes them: two writers
        // cannot hold one each and wait for the other's.
        for (lock, place) in self.locks.iter().zip(&mut held).take(in_use()) {
            *place = Some(lock.0.write().unwrap_or_else(|e| e.into_inner()));
        }
        // SAFETY: as above.
        Writing { _held: held, value: unsafe { &mut *self.value.get() } }
    }
}

#[cfg(test)]
mod tests {
    use super::ManyReaders;

    /// A writer's change is whole for every reader, whichever lock it takes.
    #[test]
    fn readers_see_whole_writes() {
        static PAIR: ManyReaders<(u64, u64)> = ManyReaders::new((0, 0));
        std::thread::scope(|scope| {
            for _ in 0..20 {
                scope.spawn(|| {
                    for _ in 0..20_000 {
                        let pair = PAIR.read();
                        assert_eq!(pair.0, pair.1);
                    }
                });
            }
            for _ in 0..2 {
                scope.spawn(|| {
                    for _ in 0..2_000 {
                        let mut pair = PAIR.write();
                        pair.0 += 1;
                        std::hint::spin_loop();
                        pair.1 += 1;
                    }
                });
            }
        });
        assert_eq!(*PAIR.read(), (4_000, 4_000));
    }
}

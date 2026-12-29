//! What a panorama's blend is reckoned to want (`merge::pano::wants`)
//! against what it holds, counted by the allocator from the frames'
//! placing to the file: made-up frames turned about the lens, laid on a
//! cylinder. The reckoning refuses a panorama the machine has not the
//! memory for, so it may not be under what is held, nor far over it.
//! Beside it the same with an allocator that keeps what it is given back
//! (`wants_kept`), as the Mac's seems to, which the count makes a model
//! of. A binary of its own, since the count is the whole process's.

use std::alloc::{GlobalAlloc, Layout, System};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use greycard_core::merge::Noise;
use greycard_core::merge::testing::{mosaic_of, turned, write_dng_shot};
use greycard_edit::Edit;
use greycard_engine::merge::Step;
use greycard_engine::merge::pano::{Options, pano};
use greycard_engine::walk::NoModels;

/// Blocks from this size are the model's to keep: a frame here is a
/// hundred and sixtieth of 102 MP, and a megabyte there is this.
const LARGE: usize = 8 << 10;

/// An allocator that keeps every large block it is given back, and hands
/// one out again only for a request of over half its size: the free
/// blocks' sizes, and the bytes it has had of the system. A freed block
/// is taken for the size it was last asked at.
struct Keeping {
    free: [usize; 1 << 14],
    count: usize,
    had: usize,
}

static KEEPING: Mutex<Keeping> = Mutex::new(Keeping {
    free: [0; 1 << 14],
    count: 0,
    had: 0,
});

/// The model's lock, whatever a test that failed under it left. It
/// allocates nothing.
fn keeping() -> MutexGuard<'static, Keeping> {
    KEEPING.lock().unwrap_or_else(PoisonError::into_inner)
}

fn asked(size: usize) {
    if size < LARGE {
        return;
    }
    let mut k = keeping();
    let best = (0..k.count)
        .filter(|&i| k.free[i] >= size && k.free[i] - size < size)
        .min_by_key(|&i| k.free[i]);
    match best {
        Some(i) => {
            k.count -= 1;
            k.free[i] = k.free[k.count];
        }
        None => k.had += size,
    }
}

fn given_back(size: usize) {
    if size < LARGE {
        return;
    }
    let mut k = keeping();
    let at = k.count;
    // Past the table's end a block is lost, and the next is had anew: the
    // count is then over, never under.
    if at < k.free.len() {
        k.free[at] = size;
        k.count += 1;
    }
}

/// Every byte the process has live, and the most it has had since the
/// mark was last reset.
struct Counting;

static LIVE: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);

fn grown(by: usize) {
    let now = LIVE.fetch_add(by, Ordering::SeqCst) + by;
    PEAK.fetch_max(now, Ordering::SeqCst);
}

/// The merge's try of the allocator is not the blend's, and larger than
/// all of it at this size.
fn counted(layout: &Layout) -> bool {
    layout.size() != greycard_ai::ram::PROBE
}

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        // SAFETY: the caller's contract, passed on.
        let p = unsafe { System.alloc(layout) };
        if !p.is_null() && counted(&layout) {
            grown(layout.size());
            asked(layout.size());
        }
        p
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        // SAFETY: the caller's contract, passed on.
        let p = unsafe { System.alloc_zeroed(layout) };
        if !p.is_null() && counted(&layout) {
            grown(layout.size());
            asked(layout.size());
        }
        p
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // SAFETY: the caller's contract, passed on.
        unsafe { System.dealloc(ptr, layout) };
        if counted(&layout) {
            LIVE.fetch_sub(layout.size(), Ordering::SeqCst);
            given_back(layout.size());
        }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        // SAFETY: the caller's contract, passed on.
        let p = unsafe { System.realloc(ptr, layout, new_size) };
        if !p.is_null() {
            // Moved: the new block is had before the old one goes.
            asked(new_size);
            given_back(layout.size());
            if new_size >= layout.size() {
                grown(new_size - layout.size());
            } else {
                LIVE.fetch_sub(layout.size() - new_size, Ordering::SeqCst);
            }
        }
        p
    }
}

#[global_allocator]
static COUNTING: Counting = Counting;

const W: usize = 960;
const H: usize = 640;
/// 30 mm on a full-frame sensor 960 pixels wide.
const FOCAL: f64 = 800.0;

fn lenses() -> Arc<greycard_lens::Database> {
    let mut db = greycard_lens::Database::default();
    db.read_xml(
        "<lensdatabase version=\"2\"><camera><maker>Synthetic</maker><model>Pano</model>\
         <mount>None</mount><cropfactor>1</cropfactor></camera></lensdatabase>",
    )
    .unwrap();
    Arc::new(db)
}

/// What the blend of `n` frames `step` radians apart is reckoned to want
/// and what it held, each over what was held when they were placed: the
/// most live at once, and what the model that keeps had by the end.
struct Merged {
    wants: u64,
    held: u64,
    wants_kept: u64,
    kept: u64,
}

fn merged(n: usize, step: f64) -> Merged {
    let dir: PathBuf =
        std::env::temp_dir().join(format!("greycard-pano-memory-{n}-{}", std::process::id()));
    greycard_core::testing::remove_dir_retry(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let files: Vec<PathBuf> = (0..n)
        .map(|k| {
            let path = dir.join(format!("IMG_{k}.dng"));
            let yaw = (k as f64 - (n - 1) as f64 / 2.0) * step;
            let samples = mosaic_of(W, H, 1.0, Noise::ASSUMED, 40 + k as u64, |x, y, c| {
                turned(x, y, c, W, H, FOCAL, yaw)
            });
            write_dng_shot(&path, samples, (W, H), (1, 100), 100, "Pano", Some(30));
            path
        })
        .collect();
    // As a process of its own: the merge before left nothing to reuse.
    keeping().count = 0;
    let before = AtomicUsize::new(0);
    let had_before = AtomicUsize::new(0);
    let report = pano(
        &files,
        &Edit::default(),
        &Options {
            lenses: Some(lenses()),
            ..Options::default()
        },
        &mut NoModels,
        &|s: Step| {
            if s == Step::Placing {
                let live = LIVE.load(Ordering::SeqCst);
                before.store(live, Ordering::SeqCst);
                PEAK.store(live, Ordering::SeqCst);
                had_before.store(keeping().had, Ordering::SeqCst);
            }
        },
    )
    .unwrap();
    let held = PEAK.load(Ordering::SeqCst) - before.load(Ordering::SeqCst);
    let kept = keeping().had - had_before.load(Ordering::SeqCst);
    greycard_core::testing::remove_dir_retry(&dir);
    Merged {
        wants: report.wants_bytes,
        held: held as u64,
        wants_kept: report.wants_kept_bytes,
        kept: kept as u64,
    }
}

/// Few frames and many, a little overlap and nearly all of it: what is
/// held is within what was reckoned, and more than two thirds of it.
/// With an allocator that keeps what it is given back more is held than
/// the plain reckoning has, and it is within its own, and more than half
/// of that.
#[test]
fn a_blend_holds_what_it_is_reckoned_to() {
    for (n, step) in [(2, 0.45), (7, 0.45), (5, 0.12), (12, 0.45), (9, 0.3)] {
        let Merged {
            wants,
            held,
            wants_kept,
            kept,
        } = merged(n, step);
        println!(
            "{n} frames {step} apart: reckoned {:.1} MB, held {:.1} MB",
            wants as f64 / 1e6,
            held as f64 / 1e6
        );
        println!(
            "  kept what it frees: reckoned {:.1} MB, held {:.1} MB",
            wants_kept as f64 / 1e6,
            kept as f64 / 1e6
        );
        assert!(
            held <= wants,
            "{n} at {step}: {held} held, {wants} reckoned"
        );
        assert!(
            3 * held > 2 * wants,
            "{n} at {step}: {held} held, {wants} reckoned"
        );
        assert!(
            kept <= wants_kept && 2 * kept > wants_kept,
            "{n} at {step}: {kept} kept, {wants_kept} reckoned"
        );
        assert!(kept > held, "{n} at {step}: {kept} kept, {held} live");
    }
}

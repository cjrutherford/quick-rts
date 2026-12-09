//! Performance budgets, asserted in CI (D15).
//!
//! # Why these budgets are byte counts and ratios, not milliseconds
//!
//! The obvious version of this file asserts "frame time under 16 ms". That gate
//! would be noise. CI runners are shared and variable, a busy one fails it, and
//! a gate that fails for reasons outside the code gets muted within a week --
//! at which point it protects nothing while continuing to look like protection.
//!
//! So the budgets here are chosen to be **machine-independent**:
//!
//! * **Allocation bytes per frame** -- exact and reproducible. A renderer that
//!   allocates a fresh buffer per frame looks fine at 100 units and falls over at
//!   1000. This one already caught 2 MB/frame of avoidable churn.
//! * **Readback bytes per frame** -- exact. One frame is `WIDTH * HEIGHT * 4`.
//!   A larger figure means the copy path started doing extra work.
//! * **Frame-time scaling** -- cost at 1000 units divided by cost at 100. An
//!   accidental O(n^2) blows this up on any machine; a uniformly slow machine
//!   scales both sides equally and stays inside it.
//! * **A generous absolute frame-time ceiling** purely as a tripwire for a
//!   return to blocking on the GPU, which costs milliseconds rather than
//!   microseconds.
//!
//! # What the numbers mean
//!
//! Unless a real GPU is present these are produced on Mesa lavapipe, a *software*
//! rasteriser. They are pessimistic and comparative, not performance figures for
//! the shipped build. The budgets are set with headroom for that.

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use native::game::{GameState, UnitKind};
use native::renderer::Renderer;

const WIDTH: u32 = 768;
const HEIGHT: u32 = 576;

/// Bytes in one tightly-packed RGBA frame. The readback budget is expressed in
/// these.
const FRAME_BYTES: usize = (WIDTH * HEIGHT * 4) as usize;

// ---------------------------------------------------------------------------
// Budgets
// ---------------------------------------------------------------------------

/// Ceiling on allocations per frame through the display path.
///
/// Measured at 372 KB/frame on lavapipe, which is mostly wgpu's own encoder and
/// instance-buffer bookkeeping. Before the readback pool reused its buffers this
/// was 2,052,580 -- so the ceiling is set to catch a return to per-frame frame
/// buffer churn while leaving room for driver differences.
const MAX_ALLOC_BYTES_PER_FRAME: u64 = {
    let one_frame = (WIDTH * HEIGHT * 4) as u64;
    // Four fifths of one frame buffer.
    //
    // The churn this exists to catch is allocating a frame buffer *per frame* --
    // it measured 2,052,580 B/frame, more than one 1.77 MB frame, before the
    // readback pool learned to reuse its buffers. So the ceiling has to sit above
    // the honest baseline and below a whole frame buffer, and stay there as the
    // grid grows.
    //
    // Why it moved at all: the baseline is dominated by terrain, not units. At
    // 20x20 it was 372 KB. At 64x64 it is ~1.13 MB at 100 units and ~1.36 MB at
    // 1000 -- 900 extra units move it by 230 KB, because one vertex per cell per
    // frame is what costs, and a 64x64 grid has ten times the cells a 20x20 one
    // did. That is resolution, not a regression, and a fixed byte ceiling failed
    // on the resolution change instead of on a real defect.
    one_frame * 4 / 5
};

/// One frame of readback, plus a quarter for slack. A second copy per frame would
/// land at 2x and trip this.
const MAX_READBACK_BYTES_PER_FRAME: usize = FRAME_BYTES + FRAME_BYTES / 4;

/// Cost at 1000 units must not exceed this multiple of the cost at 100.
///
/// Linear scaling predicts ~10x for a 10x unit increase; the cap allows 8x of
/// headroom below that so a genuinely linear renderer never fails, while an
/// accidental O(n^2) (which predicts ~100x) cannot pass.
const MAX_SCALING_1000_OVER_100: f64 = 25.0;

/// Tripwire for a return to blocking on the GPU (hardware adapters).
const MAX_MICROS_PER_FRAME: f64 = 20_000.0;
/// Software rasterisers (Mesa lavapipe in headless CI) execute fragment shaders
/// on the runner's CPU threads, so a 2-vCPU CI runner legitimately lands around
/// 45–80 ms/frame under back-pressure while still staying non-blocking.
const MAX_MICROS_PER_FRAME_SOFTWARE: f64 = 150_000.0;

/// Frames to measure. Enough to average out scheduling noise, few enough to keep
/// the suite fast.
const MEASURE_FRAMES: usize = 40;

// ---------------------------------------------------------------------------
// Allocation counting
// ---------------------------------------------------------------------------

/// Counts bytes allocated through the global allocator.
///
/// Installed for this test binary only, so it cannot perturb any other suite.
struct CountingAllocator;

static ALLOCATED: AtomicU64 = AtomicU64::new(0);
static COUNTING: AtomicU64 = AtomicU64::new(0);

unsafe impl GlobalAlloc for CountingAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if COUNTING.load(Ordering::Relaxed) == 1 {
            ALLOCATED.fetch_add(layout.size() as u64, Ordering::Relaxed);
        }
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        if COUNTING.load(Ordering::Relaxed) == 1 {
            ALLOCATED.fetch_add(new_size as u64, Ordering::Relaxed);
        }
        unsafe { System.realloc(ptr, layout, new_size) }
    }
}

#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;

fn allocated_bytes_per_frame<R>(frames: usize, mut body: impl FnMut() -> R) -> (u64, R) {
    ALLOCATED.store(0, Ordering::Relaxed);
    COUNTING.store(1, Ordering::Relaxed);
    let out = body();
    COUNTING.store(0, Ordering::Relaxed);
    (ALLOCATED.load(Ordering::Relaxed) / frames as u64, out)
}

// ---------------------------------------------------------------------------
// Measurement
// ---------------------------------------------------------------------------

/// One row of the published comparison table.
struct Row {
    units: usize,
    micros_per_frame: f64,
    alloc_bytes_per_frame: u64,
    readback_bytes_per_frame: usize,
    software_adapter: bool,
}

fn build_scene(units: usize) -> GameState {
    let mut game = GameState::new();
    game.load_campaign_mission(0);
    game.clear_units();
    for i in 0..units {
        let a = i as f32 * 0.37;
        game.spawn_unit_archetype(
            native::game::Faction::Vanguard,
            UnitKind::Infantry,
            a.cos() * 0.8,
            a.sin() * 0.8,
        );
    }
    game
}

fn measure(units: usize) -> Option<Row> {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .ok()?;

    rt.block_on(async move {
        let renderer = match Renderer::new(WIDTH, HEIGHT).await {
            Ok(r) => r,
            Err(e) => {
                if required() {
                    panic!("{units} units: QUICK_RTS_REQUIRE_GPU=1 but no adapter ({e:?})");
                }
                eprintln!("SKIP {units} units: no adapter ({e:?})");
                return None;
            }
        };

        let game = build_scene(units);

        // Warm up: the first frames pay for pipeline creation and the first
        // readback, which would otherwise dominate the average.
        let mut scratch = Vec::with_capacity(FRAME_BYTES);
        for _ in 0..8 {
            renderer.render_into(&game, &mut scratch);
        }

        let mut readback_total = 0usize;
        let mut landed = 0usize;
        let (alloc_per_frame, elapsed) = allocated_bytes_per_frame(MEASURE_FRAMES, || {
            let started = Instant::now();
            for _ in 0..MEASURE_FRAMES {
                renderer.render_into(&game, &mut scratch);
                // `scratch` is cleared by render_into, so its length is the
                // frame size that was actually produced.
                readback_total += scratch.len();
                if !scratch.is_empty() {
                    landed += 1;
                }
            }
            started.elapsed()
        });

        let micros = elapsed.as_secs_f64() * 1e6 / MEASURE_FRAMES as f64;
        Some(Row {
            units,
            micros_per_frame: micros,
            alloc_bytes_per_frame: alloc_per_frame,
            readback_bytes_per_frame: readback_total / MEASURE_FRAMES,
            software_adapter: renderer.is_software_adapter(),
        })
    })
}

fn required() -> bool {
    std::env::var("QUICK_RTS_REQUIRE_GPU").is_ok_and(|v| v == "1")
}

/// Prints the comparison table CI publishes on every run.
///
/// The table exists so a regression is visible as a *number*, not just as a red
/// cross. A gate that only says "failed" leaves the reader to guess whether it
/// was the code, the runner, or the budget.
fn publish(rows: &[Row]) {
    println!("\n### Frame budget\n");
    println!("| Units | Frame time | Alloc / frame | Readback / frame | Budget |");
    println!("|------:|-----------:|--------------:|-----------------:|-------:|");
    for r in rows {
        println!(
            "| {} | {:.0} µs | {} B | {} B | {} B |",
            r.units,
            r.micros_per_frame,
            r.alloc_bytes_per_frame,
            r.readback_bytes_per_frame,
            MAX_ALLOC_BYTES_PER_FRAME
        );
    }
    println!(
        "\nOne RGBA frame is {FRAME_BYTES} B. Software rasteriser unless a real GPU is present.\n"
    );
}

fn all_rows() -> Option<Vec<Row>> {
    let mut rows = Vec::new();
    for units in [100, 400, 1000] {
        rows.push(measure(units)?);
    }
    publish(&rows);
    Some(rows)
}

// ---------------------------------------------------------------------------
// The budgets
// ---------------------------------------------------------------------------

/// The gate. One measurement, every budget checked against it.
///
/// Deliberately a single test rather than one test per budget. Rust runs tests in
/// parallel threads, and five tests each building a renderer and rendering 120
/// frames on the same software device inflate one another's timings and
/// allocations -- the first version of this file measured 372 KB/frame when run
/// alone and 1.05 MB/frame when run beside its siblings. A budget must be
/// measured under the same conditions every time, so it is measured once.
///
/// All budgets are reported before any assertion, so a failure still shows the
/// whole picture rather than only the first thing that broke.
#[test]
fn frame_budgets_hold() {
    let Some(rows) = all_rows() else {
        return;
    };

    let at = |units: usize| rows.iter().find(|r| r.units == units).expect("row present");

    let mut failures: Vec<String> = Vec::new();

    // 1. Allocation ceiling.
    for r in &rows {
        if r.alloc_bytes_per_frame > MAX_ALLOC_BYTES_PER_FRAME {
            failures.push(format!(
                "{} units allocated {} B/frame, over the {} B ceiling. One frame \
                 buffer is 1.77 MB, so this is the churn the budget exists to catch.",
                r.units, r.alloc_bytes_per_frame, MAX_ALLOC_BYTES_PER_FRAME
            ));
        }
    }

    // 2. Readback is exactly one frame, and never more.
    for r in &rows {
        if r.readback_bytes_per_frame != FRAME_BYTES {
            failures.push(format!(
                "{} units read back {} B/frame, expected exactly {FRAME_BYTES}. A \
                 short read is a row-padding mistake; a long one means the pipeline \
                 is copying more than the display needs.",
                r.units, r.readback_bytes_per_frame
            ));
        }
        if r.readback_bytes_per_frame > MAX_READBACK_BYTES_PER_FRAME {
            failures.push(format!(
                "{} units read back {} B/frame, over the {MAX_READBACK_BYTES_PER_FRAME} B cap",
                r.units, r.readback_bytes_per_frame
            ));
        }
    }

    // 3. Scaling must stay far away from quadratic.
    let ratio = at(1000).micros_per_frame / at(100).micros_per_frame;
    if ratio > MAX_SCALING_1000_OVER_100 {
        failures.push(format!(
            "1000 units cost {ratio:.1}x what 100 units cost. Linear scaling \
             predicts about 10x; approaching 100x means the per-unit path has \
             become superlinear."
        ));
    }

    // 4. Tripwire for a return to blocking on the GPU.
    for r in &rows {
        let cap = if r.software_adapter {
            MAX_MICROS_PER_FRAME_SOFTWARE
        } else {
            MAX_MICROS_PER_FRAME
        };
        if r.micros_per_frame >= cap {
            failures.push(format!(
                "{} units took {:.0} us/frame (cap {:.0} us). Sub-millisecond is \
                 normal on hardware; several times the cap means the CPU is blocking \
                 on the GPU again.",
                r.units, r.micros_per_frame, cap
            ));
        }
    }

    println!("scaling 1000/100 = {ratio:.2}x (cap {MAX_SCALING_1000_OVER_100}x)");

    assert!(
        failures.is_empty(),
        "frame budget exceeded:\n  - {}",
        failures.join("\n  - ")
    );
}

#[test]
fn an_empty_readback_means_busy_not_broken() {
    // The behavioural change D1 introduced, pinned so a later reader does not
    // mistake it for a fault and "fix" it by blocking.
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("runtime");
    rt.block_on(async {
        let Ok(renderer) = Renderer::new(WIDTH, HEIGHT).await else {
            return;
        };
        let game = build_scene(100);

        let mut buf = Vec::new();
        renderer.render_into(&game, &mut buf);
        let first = buf.len();
        if !renderer.is_software_adapter() {
            assert_eq!(
                first, 0,
                "the very first readback cannot have landed yet; a non-empty first \\
                 frame means this has gone back to blocking"
            );
        } else {
            // CPU software Vulkan (Mesa lavapipe) may complete `vkQueueSubmit`
            // synchronously before our non-blocking `Maintain::Poll` runs.
            assert!(
                first == 0 || first == FRAME_BYTES,
                "unexpected partial readback on first frame: {first} bytes"
            );
        }

        let mut landed = first == FRAME_BYTES;
        if !landed {
            for _ in 0..64 {
                renderer.render_into(&game, &mut buf);
                if buf.len() == FRAME_BYTES {
                    landed = true;
                    break;
                }
                std::thread::sleep(Duration::from_micros(200));
            }
        }
        assert!(
            landed,
            "no frame ever arrived; the async readback never completes"
        );
    });
}

# One renderer everywhere — design and plan

**Status:** Step 1 **built and run**. It did **not** succeed — see below.

## The problem

There are two renderers. Not one renderer with two backends — two renderers.

| Platform | Renderer | Status |
|---|---|---|
| Desktop | Rust/wgpu → texture → `copy_texture_to_buffer` → map → Flutter `PixelSurface` | Live |
| Web | `app/lib/src/ui/canvas/rts_canvas_painter.dart` — a second renderer written in Dart | Live |

`web_api.rs` stubs the Rust renderer out entirely on web:

```rust
pub fn create_renderer(_width: u32, _height: u32) -> bool { false }
pub fn render_frame_to_bytes() -> Vec<u8> { Vec::new() }
```

The Dart painter has drifted from the Rust one, which is the normal fate of a
duplicated renderer:

- units are `drawCircle`, not the per-kind meshes from `meshes.rs`
- terrain uses its own `_terrainColor` elevation bands
- it knows nothing about water, biomes, or ground mottling
- it re-derives selection rings and waypoint dots separately

This is also why the screenshots looked unchanged after the art work: they are
captured in a browser, so they render through the Dart painter.

Three smaller duplications of the same kind were already found and fixed —
the terrain palette (WGSL + Dart), the camera tilt (Rust + Dart), and the minimap
palette (Dart) — each needing a parity test to stop it drifting again. A parity
test is evidence of a duplication, not a resolution of it.

## What already happened (kept, not thrown away)

- `native/src/terrain.rs` — one palette, consumed by the renderer and the minimap.
- `native/src/meshes.rs` — 14 procedural meshes with computed normals.
- The tilted projection, with the Dart painter mirroring it *for now*.
- `appearance_grid_json()` — the shared terrain colours, used by the minimap.

All of this is renderer-side and survives the migration. What disappears is the
Dart painter and the parity shims that exist only because of the split.

## Why this is not a small change

The web facade is synchronous end to end — `web_engine_web.dart` has two
`callMethodVarArgs` calls and no async variant. But:

- `Renderer::new` is `async` (it awaits `request_adapter`)
- readback is deliberately non-blocking: it polls and returns the newest ready
  frame rather than waiting

So there is currently **no way to call the renderer from Dart on web**. The
plumbing does not exist and has to be built before anything else can move.

As of this commit `wasm-bindgen-futures` has been added as a direct,
`wasm32`-only dependency (it was already in the lock file via `wasm-bindgen`, so
no new download). Native builds are unaffected and both targets compile.

## Step 1 — measurement spike (throwaway) — DONE

**Goal: answer one question with a number.** Does the Rust renderer produce a
correct frame in a browser, and how long does it take?

Deliberately throwaway. Nothing is wired into the app, so this cannot break it.

1. Add an async construction path in `web_api.rs` under `cfg(target_arch =
   "wasm32")`: `spawn_local` the `Renderer::new` future, store the renderer.
2. Add an async readback: submit the copy, `map_async` into a shared oneshot,
   drive `device.poll(Maintain::Poll)` from a yielding task, resolve with the
   pixels.
3. Expose one `#[wasm_bindgen] pub async fn spike_frame() -> Vec<u8>`.
4. Drive it from `tools/verify_web.mjs` and record: does a frame come back, how
   many bytes, and how long.

**If this does not produce a correct frame, stop.** Every later step depends on
it, and the answer changes the architecture.

**Answer: yes.** A correct frame comes back in 72 ms. Step 2 is unblocked.

### Result: the browser was never the problem, and neither was `Renderer::new`

**Step 1 succeeded.** The Rust/wgpu renderer builds and reads back a real frame in
Chrome on the RX 6600 XT:

| Measurement | Value |
|---|---|
| Adapter | `BrowserWebGpu`, hardware |
| Constructed | yes, all five stages |
| First frame latency | **72 ms** (includes shader compilation) |
| Frame size | **1,769,472 bytes** = 768 x 576 x 4, exact |
| Distinct colours | **175** — real terrain, water, units, shading |
| Browser checks | all passed, zero console errors |

Reproduced in `tools/verify_web.mjs`, which drives the raw wasm exports on
`window.__quickRtsEngine` and reports the byte count and colour histogram. It is
wired into `./rts verify web`, so this cannot silently regress.

### Three real bugs, all of them mine

The renderer was never hanging. It was **panicking**, and then giving up early,
and the instrumentation meant to catch that was itself lying.

**1. `std::time::Instant` panics on `wasm32-unknown-unknown`.** That target has no
clock behind it. The `started_at` field added for the async readback work
panicked during construction, and a Rust panic unwinds through WebAssembly into a
bare `RuntimeError: unreachable`. That surfaced as "the future never resolved" --
indistinguishable from a hang, which is exactly why it survived the first round of
probing. The stage log never showed it because the log *was* the thing that had
already died.

*Fix:* `renderer::now_seconds()` -- `js_sys::Date::now()` on the web, a monotonic
`OnceLock<Instant>` origin on the desktop. The desktop keeps a monotonic clock on
purpose: a wall clock that steps backwards would drive the shader's time uniform
negative and reverse the water animation.

**2. A double map request.** `capture_async` called `enqueue_capture` -- which
issues its own `map_when_ready` -- and *then* registered a second
`map_when_ready_with` to wake its oneshot. A buffer accepts one outstanding
mapping; the second request was silently dropped, so the wake-up callback was
never registered and the future waited on a channel nobody would ever signal.

*Fix:* `enqueue_capture_with(generation, on_ready)` issues the copy and the single
mapping together, so the callback is guaranteed to be registered. The
`FnOnce(&wgpu::Buffer) + Send` bound is target-dependent, because wgpu requires
`Send` for the `map_async` completion on the desktop but not on wasm; that is
modelled as a small `MapReady` trait so the body is written once.

**3. An `f32` epoch clock silently destroyed the readback deadline.** The web
clock is the epoch, about `1.757e9` seconds. `f32` spaces representable values
**128 seconds apart** at that magnitude, so `deadline = now + 10.0` rounded
straight back to `now` and the timeout fired on the very first poll. Every
readback returned an empty frame in about 6 ms and looked like a fast success.

This is the one worth remembering: the timeout was added specifically to stop a
real hang from looking like success, and its own clock was too coarse to work.
*Fix:* `f64` throughout, with the reason recorded at the field so it does not get
"tidied" back to `f32`.

### Two instrumentation faults worth keeping out of the codebase

- **The stage counter was read before the call.** The status string snapshotted
  the stage *prior* to awaiting `Renderer::new`, so it reported `not started` by
  construction. The earlier `thread_local!` mismatch theory was chasing an
  artefact of how the status was written. Stage logging now writes to the
  browser console from inside the stages themselves, which is the only channel
  that survives a panic.
- **A 600-*turn* readback budget.** `yield_to_event_loop` uses `setTimeout`, which
  Chrome clamps to roughly one tick for a backgrounded tab, so "600 turns" was up
  to ten minutes of wall time -- long enough to read as a hang. The budget is now
  wall-clock, in seconds.

### What this means for the plan

Readback on the web works, so step 2 is no longer gated on feasibility. But
readback is now known to cost a full frame copy plus a map plus a staging buffer,
and it was measured at 72 ms for a cold first frame. That is a measurement, not
yet a frame budget.

The honest next question is the one step 1 was built to answer: whether the
browser can hand us a texture we can draw into directly. `render_frame_to_bytes`
is still a stub returning an empty vector and `RtsCanvasPainter` is still the
thing actually painting the web build, so **the app has not switched yet** --
nothing in the running product depends on this yet.

**Next action, in order:**

1. Keep the spike in `./rts verify web` as a regression guard. It is cheap and it
   just earned that.
2. Step 2: prototype a `SurfaceTexture`-style path, or accept readback and measure
   a real frame budget, including whether a second slot is needed on the web.
3. Only then cut over the app and delete `RtsCanvasPainter`.

### Step 1b — the warm frame budget: what zero-copy has to buy

Measured in the browser, 768x576, 40 warm frames, mission 1. Reported by
`./rts verify web`, so it is re-measured rather than remembered.

| Path | p50 | p95 | |
|---|---|---|---|
| Submit only | 0.065 ms | -- | command submission; the GPU has not done the work |
| Draw, amortised | 55.71 ms | 55.71 ms | **not a usable baseline, see below** |
| **Draw + readback** | **24.98 ms** | **26.59 ms** | **40 fps**, 71 MB/s, 1.69 MiB/frame |

Reproduced three times at 24.95 / 24.98 / 25.05 ms, so the figure is stable.

**What this means.** Readback sustains **40 fps at 768x576**, which clears a
30 fps budget and misses 60 fps by 8.3 ms. That is the number zero-copy has to
beat, and it is a far less alarming starting point than "readback is hopeless":
the copy is 1.69 MiB and the GPU moves it at 71 MB/s, which is not a bandwidth
problem on a discrete card. It is a **latency and round-trip** cost -- a full
CPU/GPU synchronisation per frame, which is also why the second staging slot
matters: it is the only thing that could overlap the copy with the next draw.

**The amortised draw row is deliberately not subtracted.** Batching 40 draws and
draining once measures *slower* than doing a full readback every frame (43-56 ms,
and it moves between runs), which is not physically meaningful. With no
synchronisation primitive on the web -- `Maintain::Wait` panics there, it reaches
for `parking_lot`'s thread parker -- there is no way to time a completed frame
without a readback, so the readback number is the only trustworthy one and the
true draw cost stays unmeasured. Presenting a negative saving off that
difference would dress a measurement artefact up as a result.

### Two more bugs, found by measuring instead of assuming

- **`Maintain::Wait` panics on wasm.** It blocks via `parking_lot`, which has no
  implementation there ("Parking not supported on this platform"). The first
  budget run reported draw-only at 0.065 ms and ~15,000 fps: it was timing a
  panic. `render_and_wait` now polls on the web and says in its doc comment that
  it cannot wait there.
- **`Buffer is already mapped` from the second frame onwards.** `unmap` is
  queued rather than immediate on the web, so the next frame's `map_async`
  asserted against a still-mapped buffer. Fixed by polling after `mark_free`.
- **`Date.now()` cannot time a frame.** Whole-millisecond resolution, so a
  sub-millisecond draw measured as exactly zero and the report claimed an
  infinite frame rate. The web clock is now `performance.now()`, which is also
  monotonic -- `Date.now()` can step backwards and would reverse the water.

A regression was introduced and caught on the way: routing the *synchronous*
capture path through the async callback plumbing made it map the buffer and never
store the pixels, which timed out every render-golden test. The copy and the
mapping are now separate steps, because the two callers genuinely want different
mapping behaviour.

### Step 2a — zero-copy prototype: it renders, the verification is unreliable

Built against `wgpu::SurfaceTarget::Canvas`. The renderer side works:

- `Renderer::new_canvas` creates a surface from an `HtmlCanvasElement` and
  requests the adapter **compatible with that surface** -- a surface and an
  offscreen path want different adapters, which is why `compatible_surface`
  became a parameter rather than a hardcoded `None`.
- `draw_frame` was split into `draw_frame_into`, taking the colour target as an
  argument, so the same code renders into the compositor's texture or an
  offscreen one. Zero-copy changes *where the pixels land*, not how they are
  drawn.
- Pipelines and targets are built for `surface.get_capabilities().formats[0]`
  rather than a hardcoded `Rgba8UnormSrgb`, because a canvas dictates its format.
  This browser reports `Rgba8Unorm`. Note the fidelity consequence: the offscreen
  path uses `Rgba8UnormSrgb`, which encodes to sRGB on write, and a plain
  `Rgba8Unorm` surface does not, so colours will need settling in the cutover.
- `present()` gets the current texture, draws, and presents, handling
  `Outdated`/`Lost` by reconfiguring rather than tearing the app down.
- `spikeSurface` retains its renderer in a thread-local. It has to: **dropping a
  `wgpu::Surface` tears down the canvas context and the canvas goes blank**, so
  an earlier version that dropped its renderer on return guaranteed an empty
  canvas for anything that looked afterwards.

**It renders.** Two runs screenshotted the composited canvas and found **4,780
distinct colours across 98% of lit pixels** -- a real, detailed frame, terrain,
water, units and shading, on screen. Submission cost is ~0.07 ms against readback's
~24.7 ms.

**But the check cannot be trusted yet.** Across five runs the screenshot was full
twice and blank three times, and six attempts with two animation frames of waiting
between each produced nothing but white. So either Chrome is not compositing this
canvas reliably, or the probe is racing something in the page. Until that is
understood the check is a **warning, not a gate** -- which is how it is wired --
because a check that passes three times in five is worse than no check.

Two dead ends worth recording, so they are not retried:

- **Reading the canvas with `drawImage`/`getImageData` cannot work.** A WebGPU
  canvas' drawing buffer is not preserved after compositing, so both see an empty
  canvas even when frames have genuinely been presented. The first version of
  this check reported "the frame may not have presented" for a renderer that had.
- **Reading `spike_bench`'s legs by truthiness silently passed a failure.** Each
  leg reports failure as `{ error }`, which is truthy, so a missing `p50Ms` threw
  instead of reporting. The guard now checks each leg's contents.

### The zero-copy timing is not comparable to readback, and the harness refuses to pretend

The prototype submits in ~0.07 ms; readback takes ~24.7 ms. It is tempting to
conclude that zero-copy saves 24 ms. That would be wrong.

Both numbers are submission-side. `present()` does not wait for the GPU -- on the
web it cannot, since `Maintain::Wait` panics there -- so the zero-copy figure
excludes the work, exactly like the "submit only" row. Readback's larger number is
large *because it includes a GPU round trip*, not because drawing is slow.
Subtracting one from the other manufactures a saving out of a difference in
measurement.

An earlier version of the harness printed exactly that bogus line
("saves 24.91 ms"). It was removed rather than left in a codebase that is supposed
to be honest about measurements.

What the two together do show is structural: **the readback path forces a
per-frame synchronisation and the surface path does not.** Whether that is worth
the 8.3 ms needed for 60 fps has to be observed in a live app paced by the
browser, not inferred from a microbenchmark.

## Step 2 — zero-copy on web (the real target)

The readback path is a *measurement*, not the destination. It stalls the GPU
pipeline every frame, which is the entire reason browsers have a compositor.
D15 measured ~850 µs/frame on a **software** rasteriser; on real WebGPU with a
per-frame readback this should be expected to be worse, not better.

Zero-copy means the browser composites the WebGPU texture directly, and Flutter
is handed something that references it rather than a copy of its pixels.

Candidate mechanisms, in order of preference:

1. **Render to a WebGPU canvas and let the browser composite it.** The Rust
   renderer draws into an `HtmlCanvasElement` context. No readback at all.
   Complication: the renderer owns its own texture and readback path today, so
   this means a second output target in `Renderer`, not a new renderer.
2. **`GPUExternalTexture` via `importExternalTexture`.** Flutter Web already
   consumes external textures for its own `Texture` widget on some backends;
   if `PixelSurface` can accept one, the pixels never leave the GPU.
3. **Shared image / `ImageBitmap` from the canvas.** Cheaper than readback, but
   still a copy per frame.

Which is viable depends on Flutter's `TextureRegistry` support for external
textures in this version — that is the first thing to check, because it decides
between options 1 and 2.

**A GPU buffer cannot be read in WebGPU.** If option 2 is unavailable, the honest
answer may be option 1 (render straight into a browser-visible canvas) with
Flutter compositing it as a DOM layer. That is not one Flutter `Texture`, but it
is one renderer.

## Step 3 — cut over

1. Add `_callAsync` to the web facade; make `createRenderer` and the frame fetch
   async on web.
2. Point `GameEngine` at the renderer on both platforms, deleting the
   `if (isWeb)` fork.
3. **Delete `RtsCanvasPainter`.** Also delete `_terrainColor`, `_colorFor`, and
   the Dart-side tilt constants, plus the parity tests that only existed to hold
   the two implementations together.
4. Delete `WebCoords.tiltDegrees` from Dart, and the tilt parity test, once Rust
   is the only renderer.
5. Re-capture the screenshot set — at which point it shows the real thing.

## Risks

- **WebGPU availability.** Firefox and Safari have shipped it unevenly. The
  renderer already requests `BROWSER_WEBGPU | GL`, so a WebGL2 fallback exists,
  but it has never been exercised and would need its own verification.
- **Frame rate on web.** The whole premise is that one renderer is better. If
  the Rust route is measurably slower than the Canvas painter, that premise is
  false for web and the honest answer is to say so rather than ship it.
- **Size.** `meshes.rs` and `terrain.rs` are small, but enabling the renderer on
  wasm pulls wgpu and its WebGPU bindings into the web bundle. The README's
  "~330 KB engine module" will change.

## Definition of done

- One renderer, two backends, one code path.
- No Dart file that draws the battlefield.
- No parity test whose only job is holding two renderers together.
- Screenshots captured from the real renderer.
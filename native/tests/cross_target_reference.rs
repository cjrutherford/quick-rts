//! Cross-target determinism reference.
//!
//! `docs/plans/2026-10-02-production-readiness-plan.md` (Slice 2) requires that
//! "a scripted input sequence produces an identical checksum from every
//! supported target". The browser build runs the same `GameState` through the
//! wasm-bindgen facade (`web_api.rs`) rather than FRB, so this file pins the
//! value both must produce.
//!
//! If this test fails after a deliberate simulation change, update
//! `CROSS_TARGET_CHECKSUM` and `CROSS_TARGET_TICKS` together, and re-run the
//! browser probe documented below. If it fails after an *accidental* change,
//! the simulation has lost determinism and that is the bug.

use native::game::GameState;

/// The scripted sequence: load mission 1 and run the simulation to completion.
const CROSS_TARGET_TICKS: u32 = 600;

/// Checksum of `load_campaign_mission(0)` followed by `CROSS_TARGET_TICKS`
/// ticks. Must match the value produced by the browser build.
// Reference value regenerated again for the handoff-range fix. The simulation
// changed on purpose: `handoff_range` now derives from the same occupied-map
// measurement as `escape_radius_cells` instead of from the content definition's
// radius, so a worker can unload from slightly further out. Deposits therefore
// land on different ticks, and every downstream checksum moves with them.
//
// Reference value regenerated for the handoff-range fix. The simulation changed
// on purpose: `handoff_range` now derives from the same occupied-map measurement
// as `escape_radius_cells` instead of from the content definition's radius, so a
// worker can unload from slightly further out. Deposits therefore land on
// different ticks, and every downstream checksum moves with them.
//
// Verified against the browser build, which produced the same value:
// 9F32257B5F745E4F. `./rts verify web` asserts that agreement on every run, so
// this constant cannot be regenerated on one target alone again.
const CROSS_TARGET_CHECKSUM: &str = "9F32257B5F745E4F";

#[test]
fn scripted_run_matches_cross_target_reference() {
    let mut game = GameState::new();
    game.load_campaign_mission(0);
    for _ in 0..CROSS_TARGET_TICKS {
        game.tick();
    }
    let checksum = format!("{:016X}", game.compute_state_checksum());
    assert_eq!(
        checksum, CROSS_TARGET_CHECKSUM,
        "simulation drifted from the cross-target reference.\n\
         Browser probe: loadScenario('Mission 1: Siege of Iron Pass') then \
         {CROSS_TARGET_TICKS}x updateGame(), read getSimulationChecksumHex()."
    );
}

/// Regenerates the reference value. Run with `--nocapture` when the simulation
/// has intentionally changed:
///
/// ```sh
/// cargo test --test cross_target_reference -- --nocapture print_reference
/// ```
#[test]
#[ignore = "utility: prints the current reference value"]
fn print_reference() {
    let mut game = GameState::new();
    game.load_campaign_mission(0);
    for _ in 0..CROSS_TARGET_TICKS {
        game.tick();
    }
    println!(
        "CROSS_TARGET_TICKS = {CROSS_TARGET_TICKS}\nCROSS_TARGET_CHECKSUM = \"{:016X}\"",
        game.compute_state_checksum()
    );
}

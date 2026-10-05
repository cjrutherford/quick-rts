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
// Regenerated for the MAP_SIZE 64 change: 400 cells became 4096, which changes
// pathing, the flow fields the workers use, and every deposit tick downstream of
// them. The simulation moved on purpose.
//
// It is also the value that proves the escort fix is real rather than lucky. The
// escort objective used to re-evaluate a live world, so it was satisfied within
// a second of the mission starting and then un-completed itself as the escorts
// died at the marker -- which sat inside an Obsidian tower's range. Two of the
// four starting infantry happened to live long enough at 20x64 to satisfy it and
// one did not at 64x64, so the mission's winnability came down to combat timing.
// Objectives now latch, and the escort test recruits replacements like a player
// would instead of hoping the starting force survives.
//
// `./rts verify web` asserts this value against the browser build on every run,
// so it cannot be regenerated on one target alone again.
const CROSS_TARGET_CHECKSUM: &str = "B5667BF1F113E424";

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

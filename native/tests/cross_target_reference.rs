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
// Regenerated when units stopped moving themselves.
//
// Two behaviours were removed, both of which changed what the simulation does
// with no order attached: the convoy no longer walks toward the nearest ally,
// and an idle worker no longer finds its own mine. The scripted run banks gold
// and marches a convoy, so removing the workers' self-start removed their
// income and every deposit tick downstream of it.
//
// `./rts verify web` asserts this against the browser build on every run, so it
// cannot be regenerated on one target alone again.
// Regenerated after combat balance pass (armor mitigation, attack_interval, unit stats).
// Regenerated after mission 1 moved to the enlarged map with an enemy economy,
// and workers stopped circling a shared bend in their route.
// Rebased for the expanded Iron Pass roads, starting formation and mines.
const CROSS_TARGET_CHECKSUM: &str = "0CA108FBF7EF583A";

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

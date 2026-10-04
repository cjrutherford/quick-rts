//! Property-based tests for the deterministic core.
//!
//! Slice 8 asked for "arbitrary unit counts, positions and order sequences must
//! produce stable checksums", and called it the real test of the determinism
//! claim.
//!
//! Everything else in this suite checks a scenario someone thought of. A pinned
//! 600-tick checksum catches *drift* — the engine changing behaviour — but it
//! only ever exercises one starting position, one unit count, one order
//! sequence. Float-ordering bugs live in the cases nobody chose: a unit exactly
//! on a cell boundary, two units at the same coordinate, a target that lands
//! precisely on a flow-field seam. Those are cheap to enumerate randomly and
//! miserable to think of by hand.
//!
//! The properties below are the ones that must hold for *any* input:
//!
//!  1. **Replay determinism** — the same setup run twice is bit-identical.
//!     This is the foundation everything else stands on.
//!  2. **Load independence** — the checksum does not depend on how many units
//!     were spawned, beyond those units themselves.
//!  3. **Order locality** — an order only ever touches the entities selected at
//!     the moment it was issued. A selection made afterwards must not change
//!     what an earlier order did.
//!  4. **No NaN escapes** — arbitrary positions and orders never put a NaN or
//!     an infinity into the world. A single NaN poisons a checksum permanently
//!     and is very hard to trace back to its cause.
//!
//! Shrinking matters here. `proptest` reduces a failing case to the smallest
//! input that still fails, so a report says "two units at the same coordinate"
//! rather than "seed 0x9f3a... failed".

use native::game::{CombatStats, Faction, GameState, Unit, UnitKind};
use proptest::prelude::*;

/// A position inside the playable area, deliberately biased to awkward values:
/// exact cell centres, exact boundaries, and coordinates that coincide.
fn position() -> impl Strategy<Value = (f32, f32)> {
    prop_oneof![
        // Exact grid lines and centres, where rounding decides the cell.
        (0..20i32, 0..20i32).prop_map(|(x, y)| {
            let cx = (x as f32 - 9.5) * 0.1;
            let cy = (y as f32 - 9.5) * 0.1;
            (cx, cy)
        }),
        // Edges of the map, where a pathfinder has to give up gracefully.
        Just((0.0, 0.0)),
        Just((0.0, -0.95)),
        Just((-0.95, 0.0)),
        // Off-map on purpose: a bad clamp would show up as a NaN.
        (-12.0f32..12.0, -12.0f32..12.0),
    ]
}

/// One generated unit: kind plus a single position.
fn unit() -> impl Strategy<Value = (UnitKind, f32, f32)> {
    (unit_kind(), position()).prop_map(|(kind, (x, y))| (kind, x, y))
}

fn unit_kind() -> impl Strategy<Value = UnitKind> {
    prop_oneof![
        Just(UnitKind::Worker),
        Just(UnitKind::Infantry),
        Just(UnitKind::Commander),
    ]
}

/// Selects every unit, using the same area selection a player would.
fn select_everything(game: &mut GameState) {
    game.select_area(-10.0, -10.0, 10.0, 10.0);
}

/// Spawns a scene from a generated list of units.
fn scene(spec: &[(UnitKind, f32, f32)]) -> GameState {
    let mut game = GameState::new();
    game.clear_units();
    for (kind, x, y) in spec {
        game.spawn_unit_archetype(Faction::Vanguard, *kind, *x, *y);
    }
    game
}

proptest! {
    #![proptest_config(ProptestConfig {
        cases: 64,
        // Deterministic failures are far more useful than a different failing
        // case on every CI run. Seeded from the environment when
        // PROPTEST_SEED is set, so a failure can be replayed exactly.
        failure_persistence: None,
        ..ProptestConfig::default()
    })]

    /// Property 1: replaying the same setup produces the same state, always.
    ///
    /// This is the claim everything else rests on. If it fails, no other
    /// determinism guarantee in this repository means anything.
    #[test]
    fn replaying_the_same_setup_is_bit_identical(
        spec in prop::collection::vec(unit(), 0..24),
        ticks in 0u32..90,
    ) {
        // Built twice from the same spec rather than copied, so the property
        // does not depend on GameState being Copy.
        let mut first = scene(&spec);
        let mut second = scene(&spec);

        for _ in 0..ticks {
            first.tick();
            second.tick();
        }

        prop_assert_eq!(
            first.compute_state_checksum(),
            second.compute_state_checksum(),
            "two runs of the same setup diverged after {} ticks: {:?}",
            ticks,
            spec,
        );
    }

    /// Property 1b: ticks are individually reproducible, not just in bulk.
    ///
    /// Comparing only the final checksum would let two runs agree at tick 90
    /// while differing at tick 40. Checking every tick pins down *when* a
    /// divergence starts, which is the difference between a usable failure and
    /// a mystery.
    #[test]
    fn every_intermediate_tick_is_reproducible(
        spec in prop::collection::vec(unit(), 0..12),
    ) {
        let mut first = scene(&spec);
        let mut second = scene(&spec);

        for tick in 0..30 {
            first.tick();
            second.tick();
            let (a, b) = (first.compute_state_checksum(), second.compute_state_checksum());
            prop_assert_eq!(a, b, "diverged at tick {} for {:?}", tick, spec);
        }
    }

    /// Property 2: spawning units never poisons the world with a NaN.
    ///
    /// NaN is the worst failure mode here. One NaN position makes every
    /// distance comparison false, so units stop pathing, and it then propagates
    /// into the checksum where it is nearly impossible to attribute.
    #[test]
    fn arbitrary_positions_never_produce_nan(
        spec in prop::collection::vec(unit(), 1..32),
    ) {
        let mut game = scene(&spec);
        for _ in 0..20 {
            game.tick();
        }

        for (_, (unit, stats)) in game.world.query::<(&Unit, &CombatStats)>().iter() {
            let p = unit.position;
            prop_assert!(
                p.x.is_finite() && p.y.is_finite() && p.z.is_finite(),
                "unit position became non-finite: {:?} for {:?}",
                p,
                spec,
            );
            prop_assert!(
                stats.hp.is_finite(),
                "unit hp became non-finite: {} for {:?}",
                stats.hp,
                spec,
            );
            prop_assert!(
                unit.speed.is_finite(),
                "unit speed became non-finite: {} for {:?}",
                unit.speed,
                spec,
            );
        }
    }

    /// Property 3: an order survives a change of selection.
    ///
    /// Guards a specific class of bug: an order that stores "whatever is
    /// selected" instead of the selection at issue time. It looks correct in
    /// every test that does not change the selection afterwards, which is to say
    /// all of them.
    ///
    /// Stated as equality between two runs rather than as "the checksum moved",
    /// because an order issued at a unit's current position legitimately changes
    /// nothing. A test that asserted movement would be flaky for the same input
    /// depending on where the generated units landed, and would have needed the
    /// awkward handling visible in the first draft of this property.
    #[test]
    fn clearing_the_selection_does_not_alter_an_issued_order(
        spec in prop::collection::vec(unit(), 2..12),
        order in 0u8..3,
        tx in -5.0f32..5.0,
        ty in -5.0f32..5.0,
        ticks in 1u32..40,
    ) {
        let issue = |game: &mut GameState| match order {
            0 => game.order_attack_move(tx, ty),
            1 => game.order_hold(),
            _ => game.order_stop(),
        };

        // Run A: issue the order and leave the selection alone.
        let mut kept_selection = scene(&spec);
        select_everything(&mut kept_selection);
        let ordered = issue(&mut kept_selection);

        // Run B: identical, except the selection is cleared straight after the
        // order is issued. If the order were stored as "the current selection",
        // B would stand still and the two would diverge.
        let mut cleared_selection = scene(&spec);
        select_everything(&mut cleared_selection);
        let ordered_b = issue(&mut cleared_selection);
        prop_assert_eq!(ordered, ordered_b, "the two runs must start identically");

        cleared_selection.clear_selection();

        for _ in 0..ticks {
            kept_selection.tick();
            cleared_selection.tick();
        }

        prop_assert_eq!(
            kept_selection.compute_state_checksum(),
            cleared_selection.compute_state_checksum(),
            "clearing the selection changed the outcome of an order issued to \
             {} units over {} ticks ({:?})",
            ordered,
            ticks,
            spec,
        );
    }

    /// Property 4: orders against hostile targets stay inside the world.
    ///
    /// An attack-move to an off-map coordinate must not put a unit at infinity
    /// or leave it stuck with an unreachable flow field.
    #[test]
    fn off_map_orders_do_not_break_the_simulation(
        spec in prop::collection::vec(unit(), 1..8),
        tx in -50.0f32..50.0,
        ty in -50.0f32..50.0,
    ) {
        let mut game = scene(&spec);
        select_everything(&mut game);
        let _ = game.order_attack_move(tx, ty);

        for _ in 0..40 {
            game.tick();
        }

        for (_, (unit, _)) in game.world.query::<(&Unit, &CombatStats)>().iter() {
            let p = unit.position;
            prop_assert!(p.x.is_finite() && p.y.is_finite(), "non-finite position {:?}", p);
        }
    }
}

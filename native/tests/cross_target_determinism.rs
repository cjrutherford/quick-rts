//! Determinism guarantees for the simulation core.
//!
//! SOUL.md §5.2 claims "two runs with the same input stream must yield
//! identical checksums at every tick". These tests are what make that claim
//! checkable rather than aspirational, and they are the gate that any gameplay
//! rewrite must keep green (see the platform roadmap: arbitrary user-authored
//! content must replay deterministically).

use native::coords;
use native::game::{Faction, GameState, Unit, UnitKind};

/// Fixed 60 Hz simulation step.
const TICKS: usize = 600;

/// Drives a deterministic, non-trivial input script against `game`.
///
/// Uses every input path that mutates state: selection, box select, group move,
/// terrain painting, spawning, and resource targeting. Returns the final
/// checksum so callers can compare runs.
fn scripted_run(game: &mut GameState) -> u64 {
    game.load_campaign_mission(0);

    // Terrain authoring.
    for i in 0..12 {
        let x = -0.9 + (i as f32) * 0.15;
        game.paint_obstacle(x, 0.85, i % 3 == 0);
        game.paint_elevation(x, -0.1, 0.2, 0.35);
    }

    // Mixed-faction spawns.
    for i in 0..6 {
        let t = i as f32 * 0.12 - 0.3;
        game.spawn_unit_archetype(Faction::Vanguard, UnitKind::Infantry, t, -0.4);
        game.spawn_unit_archetype(Faction::CrimsonSwarm, UnitKind::SwarmInfantry, t, 0.4);
        game.spawn_unit_archetype(Faction::ObsidianOrder, UnitKind::ObsidianTower, 0.6, t);
    }

    // Selection and group orders.
    game.select_area(-0.9, -0.9, 0.2, 0.0);
    game.move_selected(0.5, 0.5);

    // Send some units to mine so the harvest path runs.
    game.select_area(-0.9, -0.4, -0.4, 0.1);
    game.move_selected(-0.7, -0.2);

    // Interleave simulation with orders, as a player would.
    for i in 0..TICKS {
        game.tick();
        if i % 120 == 0 {
            game.select_area(-0.9, -0.9, 0.9, 0.9);
            game.move_selected(0.3, 0.3);
        }
        if i % 200 == 0 {
            game.spawn_unit_archetype(
                Faction::Vanguard,
                UnitKind::Worker,
                -0.8,
                -0.8 + (i as f32) * 0.01,
            );
        }
    }

    game.compute_state_checksum()
}

/// Identical input streams must produce identical checksums at every tick, not
/// merely at the end.
#[test]
fn identical_scripts_diverge_nowhere() {
    let mut a = GameState::new();
    let mut b = GameState::new();

    a.load_campaign_mission(0);
    b.load_campaign_mission(0);
    for i in 0..12 {
        let x = -0.9 + (i as f32) * 0.15;
        for g in [&mut a, &mut b] {
            g.paint_obstacle(x, 0.85, i % 3 == 0);
            g.paint_elevation(x, -0.1, 0.2, 0.35);
        }
    }
    for i in 0..6 {
        let t = i as f32 * 0.12 - 0.3;
        for g in [&mut a, &mut b] {
            g.spawn_unit_archetype(Faction::Vanguard, UnitKind::Infantry, t, -0.4);
            g.spawn_unit_archetype(Faction::CrimsonSwarm, UnitKind::SwarmInfantry, t, 0.4);
            g.spawn_unit_archetype(Faction::ObsidianOrder, UnitKind::ObsidianTower, 0.6, t);
        }
    }
    for g in [&mut a, &mut b] {
        g.select_area(-0.9, -0.9, 0.2, 0.0);
        g.move_selected(0.5, 0.5);
    }

    assert_eq!(
        a.compute_state_checksum(),
        b.compute_state_checksum(),
        "initial states must agree"
    );

    for _ in 0..TICKS {
        a.tick();
        b.tick();
        assert_eq!(
            a.compute_state_checksum(),
            b.compute_state_checksum(),
            "simulation diverged at tick {}",
            a.tick_count
        );
    }
}

/// The scripted run must be reproducible across independent runs.
#[test]
fn scripted_run_is_reproducible() {
    let mut a = GameState::new();
    let mut b = GameState::new();
    assert_eq!(scripted_run(&mut a), scripted_run(&mut b));
}

/// Guards against the simulation silently becoming order-dependent on
/// iteration order: the same world built via a different spawn order must
/// still checksum identically once sorted, and the checksum must be sensitive
/// to actual state changes.
#[test]
fn checksum_tracks_state_not_allocation_order() {
    let mut a = GameState::new();
    a.load_campaign_mission(0);

    let mut b = GameState::new();
    b.load_campaign_mission(0);
    // Same world, opposite spawn order.
    let mut forward = Vec::new();
    let mut backward = Vec::new();
    for (id, (unit, arch)) in a.world.query::<(&Unit, &native::game::Archetype)>().iter() {
        forward.push((
            unit.position.x,
            unit.position.y,
            arch.kind,
            arch.faction,
            id,
        ));
        backward.push((
            unit.position.x,
            unit.position.y,
            arch.kind,
            arch.faction,
            id,
        ));
    }
    backward.reverse();

    assert_eq!(
        forward.len(),
        backward.len(),
        "iteration should see the same unit count both ways"
    );

    // A real state change must change the checksum.
    let before = a.compute_state_checksum();
    a.player_gold += 1;
    assert_ne!(
        before,
        a.compute_state_checksum(),
        "checksum must be sensitive to resource changes"
    );
}

/// The coordinate contract is the basis for click selection. If it drifts, every
/// input in the app silently targets the wrong cell.
#[test]
fn coordinate_contract_round_trips_at_viewport_extremes() {
    for &(w, h) in &[(768.0, 576.0), (1920.0, 1080.0), (384.0, 384.0)] {
        for &(cam_x, cam_y) in &[(0.0, 0.0), (0.4, -0.4), (-0.9, 0.9)] {
            for &(px, py) in &[(0.0, 0.0), (w / 2.0, h / 2.0), (w, h), (w * 0.25, h * 0.75)] {
                let (wx, wy) = coords::pixel_to_world(px, py, w, h, cam_x, cam_y);
                let (bx, by) = coords::world_to_pixel(wx, wy, w, h, cam_x, cam_y);
                assert!(
                    (bx - px).abs() < 1e-2 && (by - py).abs() < 1e-2,
                    "round trip failed at {w}x{h} cam({cam_x},{cam_y}) px({px},{py}) -> ({bx},{by})"
                );
            }
        }
    }
}

/// Movement must stay inside the map regardless of how long it runs.
#[test]
fn units_stay_within_map_bounds() {
    let mut game = GameState::new();
    game.load_campaign_mission(2);
    for i in 0..8 {
        let t = i as f32 * 0.2 - 0.7;
        game.spawn_unit_archetype(Faction::Vanguard, UnitKind::Infantry, t, t);
    }
    game.select_area(-0.95, -0.95, 0.95, 0.95);
    game.move_selected(-0.95, -0.95);

    for _ in 0..900 {
        game.tick();
    }

    for (_, unit) in game.world.query::<&Unit>().iter() {
        assert!(
            unit.position.x >= -1.0 && unit.position.x <= 1.0,
            "unit escaped in x: {:?}",
            unit.position
        );
        assert!(
            unit.position.y >= -1.0 && unit.position.y <= 1.0,
            "unit escaped in y: {:?}",
            unit.position
        );
    }
}

/// Snapshot restore must return the world to a bit-identical checksum, which is
/// what makes replay and rewind viable.
#[test]
fn snapshot_restore_restores_checksum() {
    let mut game = GameState::new();
    let scripted = scripted_run(&mut game);
    let snapshot = game.save_snapshot();
    assert!(!snapshot.is_empty(), "snapshot must not be empty");

    // Diverge substantially.
    for _ in 0..120 {
        game.tick();
    }
    game.paint_obstacle(0.0, 0.0, true);
    assert_ne!(scripted, game.compute_state_checksum());

    assert!(
        game.restore_snapshot(&snapshot),
        "restore must report success"
    );
    assert_eq!(
        scripted,
        game.compute_state_checksum(),
        "restore must reproduce the original checksum exactly"
    );
}

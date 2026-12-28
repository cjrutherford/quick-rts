//! Camera contract tests (Slice 5).
//!
//! The camera is shared state: the projection, the minimap rectangle and every
//! input handler read it. These pin the properties that keep those from
//! disagreeing — clamping, the focus point staying put while zooming, and world
//! space staying the same size regardless of zoom.

use glam::Vec3;
use native::game::{
    Camera, Faction, FlowTarget, GameState, MAP_HALF_EXTENT, MAX_ZOOM, MIN_ZOOM, Selected,
    UnitKind, UnitStance,
};

#[test]
fn zoom_one_shows_the_whole_map() {
    let c = Camera::default();
    assert_eq!(c.zoom, 1.0);
    assert_eq!(c.half_extent(), MAP_HALF_EXTENT);
    let (min, max) = c.bounds();
    assert_eq!(min.x, -MAP_HALF_EXTENT);
    assert_eq!(max.x, MAP_HALF_EXTENT);
}

#[test]
fn zooming_in_narrows_the_view_by_the_zoom_factor() {
    let mut c = Camera::default();
    c.zoom_by(2.0, Vec3::ZERO);
    assert_eq!(c.zoom, 2.0);
    assert!(
        (c.half_extent() - 0.5).abs() < 1e-5,
        "zoom 2 should halve the visible extent, got {}",
        c.half_extent()
    );
}

#[test]
fn zoom_is_clamped_at_both_ends() {
    let mut c = Camera::default();

    for _ in 0..40 {
        c.zoom_by(1.5, Vec3::ZERO);
    }
    assert_eq!(c.zoom, MAX_ZOOM, "zoom-in must stop at the ceiling");

    for _ in 0..60 {
        c.zoom_by(0.5, Vec3::ZERO);
    }
    assert_eq!(c.zoom, MIN_ZOOM, "zoom-out must stop at the floor");
}

#[test]
fn a_zoomed_out_camera_cannot_be_panned_off_the_map() {
    // At zoom 1 the view is exactly the map, so there is no slack and the only
    // legal position is the centre. Getting this wrong lets the player scroll
    // into empty space with no way back.
    let mut c = Camera::default();
    c.pan(5.0, 5.0);
    assert_eq!(c.pos.x, 0.0);
    assert_eq!(c.pos.y, 0.0);
}

#[test]
fn a_zoomed_in_camera_stays_inside_the_map() {
    let mut c = Camera {
        zoom: 4.0,
        ..Default::default()
    };
    let h = c.half_extent(); // 0.25
    c.pan(10.0, 10.0);
    assert!(c.pos.x <= MAP_HALF_EXTENT - h + 1e-5, "x escaped the map");
    assert!(c.pos.y <= MAP_HALF_EXTENT - h + 1e-5, "y escaped the map");
    assert!(c.pos.x >= -(MAP_HALF_EXTENT - h) - 1e-5);
    assert!(c.pos.y >= -(MAP_HALF_EXTENT - h) - 1e-5);
}

#[test]
fn zoom_holds_the_focus_point_where_it_was() {
    // Zooming toward a point must not slide that point across the screen. This
    // is the property that makes inspecting a position feel controllable.
    let mut c = Camera {
        pos: Vec3::new(0.2, -0.1, 0.0),
        zoom: 1.0,
    };
    let focus = Vec3::new(0.35, 0.05, 0.0);

    for step in 0..6 {
        c.zoom_by(1.3, focus);
        let before = focus - c.pos;
        let before_h = c.half_extent();

        // Where the focus sits within the view, as a fraction of the extent.
        let before_frac = (before.x / before_h, before.y / before_h);

        c.zoom_by(1.3, focus);
        let after = focus - c.pos;
        let after_h = c.half_extent();
        let after_frac = (after.x / after_h, after.y / after_h);

        assert!(
            (before_frac.0 - after_frac.0).abs() < 1e-3
                && (before_frac.1 - after_frac.1).abs() < 1e-3,
            "focus drifted on step {step}: {before_frac:?} -> {after_frac:?}"
        );
    }
}

#[test]
fn clamping_never_moves_the_view_when_it_is_already_legal() {
    let c = Camera {
        pos: Vec3::new(0.1, -0.2, 0.0),
        zoom: 2.0,
    };
    let clamped = c.clamped();
    assert!((clamped.pos.x - c.pos.x).abs() < 1e-6);
    assert!((clamped.pos.y - c.pos.y).abs() < 1e-6);
    assert_eq!(clamped.zoom, c.zoom);
}

#[test]
fn contains_matches_the_visible_rectangle() {
    let c = Camera {
        pos: Vec3::ZERO,
        zoom: 2.0,
    };
    assert!(c.contains(Vec3::ZERO), "centre is always visible");
    assert!(c.contains(Vec3::new(0.4, 0.4, 0.0)));
    assert!(
        !c.contains(Vec3::new(0.9, 0.0, 0.0)),
        "beyond the half-extent"
    );
}

#[test]
fn set_camera_is_the_single_source_of_truth() {
    let mut g = GameState::new();
    let out = g.set_camera(0.5, 0.5, 4.0);

    // Out-of-range input is clamped by the engine, and the legacy field follows
    // so no caller can read a stale camera offset.
    assert_eq!(out.zoom, 4.0);
    assert!(out.pos.x <= MAP_HALF_EXTENT - out.half_extent() + 1e-5);
    assert_eq!(g.camera.pos.x, out.pos.x);
    assert_eq!(g.camera_pos.x, out.pos.x);
    assert_eq!(g.camera_view(), out);
}

#[test]
fn pan_and_zoom_through_the_game_state_agree_with_the_camera_value() {
    let mut g = GameState::new();
    g.set_camera(0.0, 0.0, 2.0);

    let panned = g.pan_camera(0.1, -0.1);
    assert_eq!(g.camera.pos.x, panned.pos.x);
    assert_eq!(g.camera.pos.y, panned.pos.y);

    let zoomed = g.zoom_camera(1.5, Vec3::new(0.1, 0.1, 0.0));
    assert_eq!(g.camera.zoom, zoomed.zoom);
    assert!((g.camera.pos.x - zoomed.pos.x).abs() < 1e-6);
}

#[test]
fn a_loaded_scene_restores_the_camera() {
    let mut g = GameState::new();
    g.set_camera(0.3, -0.2, 3.0);
    let json = g.save_scene();

    let mut reloaded = GameState::new();
    reloaded.clear_units();
    reloaded.load_scene(&json);

    assert!(
        (reloaded.camera.zoom - g.camera.zoom).abs() < 1e-5,
        "camera zoom did not survive a save/load: {} vs {}",
        reloaded.camera.zoom,
        g.camera.zoom
    );
}

// --- orders and selection -------------------------------------------------

#[test]
fn stop_clears_every_order_on_the_selection() {
    let mut g = GameState::new();
    g.clear_units();
    g.spawn_unit_archetype(Faction::Vanguard, UnitKind::Infantry, -0.5, -0.5);
    g.select_at(-0.5, -0.5);
    g.move_selected(0.3, 0.3);
    assert!(
        g.world.query::<(&FlowTarget, &Selected)>().iter().count() > 0,
        "a move order should have been issued"
    );

    let n = g.order_stop();
    assert_eq!(n, 1, "stop reports how many units it reached");
    assert_eq!(
        g.world.query::<(&FlowTarget, &Selected)>().iter().count(),
        0,
        "stop must clear the route"
    );
}

#[test]
fn hold_stops_the_unit_without_selecting_it() {
    let mut g = GameState::new();
    g.clear_units();
    let n = g.order_hold();
    assert_eq!(
        n, 0,
        "holding with nothing selected is a no-op, not a crash"
    );
}

#[test]
fn attack_move_sets_an_aggressive_stance() {
    let mut g = GameState::new();
    g.clear_units();
    g.spawn_unit_archetype(Faction::Vanguard, UnitKind::Infantry, -0.5, -0.5);
    g.select_at(-0.5, -0.5);

    let n = g.order_attack_move(0.3, 0.3);
    assert_eq!(n, 1);
    assert_eq!(
        g.world.query::<&UnitStance>().iter().count(),
        1,
        "attack-move must record the stance, or it is just a move"
    );
}

#[test]
fn attack_move_engages_an_enemy_in_range_and_stops() {
    // The whole point of the order: walk toward the destination, but stop when
    // something hostile is in reach rather than walking past the fight.
    let mut g = GameState::new();
    g.clear_units();

    let friendly = g.spawn_unit_archetype(Faction::Vanguard, UnitKind::Infantry, -0.5, 0.0);
    // Inside infantry attack range (0.30), so the order should halt immediately.
    let enemy = g.spawn_unit_archetype(Faction::CrimsonSwarm, UnitKind::SwarmInfantry, -0.3, 0.0);

    g.select_at(-0.5, 0.0);
    g.order_attack_move(0.8, 0.0);

    let start = g
        .world
        .get::<&native::game::Unit>(friendly)
        .unwrap()
        .position;
    for _ in 0..30 {
        g.tick();
    }
    let fighting = g
        .world
        .get::<&native::game::Unit>(friendly)
        .unwrap()
        .position;
    assert!(
        fighting.distance(start) < 0.01,
        "an attack-moving unit with a target in range should stop walking"
    );
    // The order survives the fight: once the way is clear, it carries on.
    g.world.despawn(enemy).unwrap();
    for _ in 0..60 {
        g.tick();
    }
    assert!(
        g.world
            .get::<&native::game::Unit>(friendly)
            .unwrap()
            .position
            .x
            > fighting.x + 0.02,
        "an attack-move resumes once the enemy is gone"
    );
}

#[test]
fn attack_move_keeps_walking_when_nothing_is_in_range() {
    let mut g = GameState::new();
    g.clear_units();
    let friendly = g.spawn_unit_archetype(Faction::Vanguard, UnitKind::Infantry, -0.5, 0.0);
    g.select_at(-0.5, 0.0);
    g.order_attack_move(0.8, 0.0);
    g.tick();

    assert!(
        g.world.get::<&FlowTarget>(friendly).is_ok(),
        "with no enemy in range the order is just a move"
    );
}

#[test]
fn a_neutral_mine_is_not_an_attack_move_target() {
    // Walking through a mine should not start a fight.
    let mut g = GameState::new();
    g.clear_units();
    let friendly = g.spawn_unit_archetype(Faction::Vanguard, UnitKind::Infantry, -0.5, 0.0);
    let _mine = g.spawn_unit_archetype(Faction::Neutral, UnitKind::Mine, -0.52, 0.0);
    g.select_at(-0.5, 0.0);
    g.order_attack_move(0.8, 0.0);
    g.tick();

    assert!(
        g.world.get::<&FlowTarget>(friendly).is_ok(),
        "a mine is neutral and must not halt the unit"
    );
}

#[test]
fn shift_add_keeps_the_existing_selection() {
    let mut g = GameState::new();
    g.clear_units();
    g.spawn_unit_archetype(Faction::Vanguard, UnitKind::Infantry, -0.5, -0.5);
    g.spawn_unit_archetype(Faction::Vanguard, UnitKind::Infantry, 0.5, 0.5);

    g.select_at(-0.5, -0.5);
    assert_eq!(g.world.query::<&Selected>().iter().count(), 1);

    g.select_add_at(0.5, 0.5);
    assert_eq!(
        g.world.query::<&Selected>().iter().count(),
        2,
        "shift-add must not replace the selection"
    );
}

#[test]
fn ctrl_click_removes_one_unit() {
    let mut g = GameState::new();
    g.clear_units();
    g.spawn_unit_archetype(Faction::Vanguard, UnitKind::Infantry, -0.5, -0.5);
    g.spawn_unit_archetype(Faction::Vanguard, UnitKind::Infantry, 0.5, 0.5);

    g.select_at(-0.5, -0.5);
    g.select_add_at(0.5, 0.5);
    assert_eq!(g.world.query::<&Selected>().iter().count(), 2);

    g.select_remove_at(0.5, 0.5);
    assert_eq!(g.world.query::<&Selected>().iter().count(), 1);
}

#[test]
fn double_click_selects_every_unit_of_that_type() {
    let mut g = GameState::new();
    g.clear_units();
    for _ in 0..3 {
        g.spawn_unit_archetype(Faction::Vanguard, UnitKind::Infantry, -0.5, -0.5);
    }
    // A different type, and an enemy of the same *shape*, must both be excluded.
    g.spawn_unit_archetype(Faction::Vanguard, UnitKind::Worker, -0.3, -0.5);
    g.spawn_unit_archetype(Faction::CrimsonSwarm, UnitKind::SwarmInfantry, 0.5, 0.5);

    g.select_same_type_at(-0.5, -0.5);
    let selected = g.world.query::<&Selected>().iter().count();
    assert_eq!(
        selected, 3,
        "only the player's infantry should be selected, got {selected}"
    );
}

#[test]
fn double_click_replaces_the_selection() {
    // The convention every RTS uses. Adding instead would make "select all
    // infantry" accumulate whatever was selected before, so pressing it twice
    // would not be idempotent.
    let mut g = GameState::new();
    g.clear_units();
    g.spawn_unit_archetype(Faction::Vanguard, UnitKind::Commander, -0.8, -0.8);
    for _ in 0..3 {
        g.spawn_unit_archetype(Faction::Vanguard, UnitKind::Infantry, -0.5, -0.5);
    }

    g.select_at(-0.8, -0.8);
    assert_eq!(g.world.query::<&Selected>().iter().count(), 1);

    g.select_same_type_at(-0.5, -0.5);
    assert_eq!(
        g.world.query::<&Selected>().iter().count(),
        3,
        "the commander must be dropped, not carried over"
    );
}

#[test]
fn double_click_on_empty_terrain_keeps_the_selection() {
    let mut g = GameState::new();
    g.clear_units();
    g.spawn_unit_archetype(Faction::Vanguard, UnitKind::Infantry, -0.5, -0.5);

    g.select_at(-0.5, -0.5);
    g.select_same_type_at(0.9, 0.9);
    assert_eq!(
        g.world.query::<&Selected>().iter().count(),
        1,
        "a miss should not clear what was already selected"
    );
}

#[test]
fn marquee_add_keeps_the_existing_selection() {
    let mut g = GameState::new();
    g.clear_units();
    g.spawn_unit_archetype(Faction::Vanguard, UnitKind::Infantry, -0.5, -0.5);
    g.spawn_unit_archetype(Faction::Vanguard, UnitKind::Infantry, 0.5, 0.5);

    g.select_at(-0.5, -0.5);
    g.select_add_area(0.3, 0.3, 0.7, 0.7);
    assert_eq!(
        g.world.query::<&Selected>().iter().count(),
        2,
        "marquee add should union, not replace"
    );
}

#[test]
fn marquee_add_never_selects_enemies() {
    let mut g = GameState::new();
    g.clear_units();
    g.spawn_unit_archetype(Faction::CrimsonSwarm, UnitKind::SwarmInfantry, 0.5, 0.5);

    g.select_add_area(0.0, 0.0, 1.0, 1.0);
    assert_eq!(
        g.world.query::<&Selected>().iter().count(),
        0,
        "a marquee that happens to cover an enemy must not select it"
    );
}

#[test]
fn idle_soldiers_cover_a_neighbour_then_return_but_holding_ones_stay() {
    for hold in [false, true] {
        let mut g = GameState::new();
        g.clear_units();
        let soldier = g.spawn_unit_archetype(Faction::Vanguard, UnitKind::Infantry, -0.5, 0.0);
        let range = g
            .world
            .get::<&native::game::CombatStats>(soldier)
            .unwrap()
            .attack_range;
        // Just out of reach, and never close enough to fight back.
        let foe = g.spawn_unit_archetype(
            Faction::CrimsonSwarm,
            UnitKind::SwarmInfantry,
            -0.5 + range * 1.4,
            0.0,
        );
        g.world
            .get::<&mut native::game::CombatStats>(foe)
            .unwrap()
            .damage = 0.0;
        g.world.get::<&mut native::game::Unit>(foe).unwrap().speed = 0.001;
        if hold {
            g.select_at(-0.5, 0.0);
            g.order_hold();
        }
        let hp = |g: &GameState| {
            g.world
                .get::<&native::game::CombatStats>(foe)
                .map_or(0.0, |s| s.hp)
        };
        let before = hp(&g);
        for _ in 0..300 {
            g.tick();
        }
        assert_eq!(hp(&g) < before, !hold, "hold={hold}");
        let _ = g.world.despawn(foe);
        for _ in 0..600 {
            g.tick();
        }
        let end = g
            .world
            .get::<&native::game::Unit>(soldier)
            .unwrap()
            .position;
        assert!(
            end.distance(glam::Vec3::new(-0.5, 0.0, end.z)) < 0.05,
            "{end:?}"
        );
    }
}

#[test]
fn campaign_targets_fit_inside_the_playable_view_when_focused() {
    use native::missions::{Objective, catalogue};
    let mut game = GameState::new();
    let tilt = native::coords::TILT_DEGREES.to_radians();
    for mission in catalogue().built_in() {
        game.load_mission_file(&mission).unwrap();
        for obj in &mission.objectives {
            let (x, y, label) = match obj {
                Objective::Reach { x, y, label, .. } | Objective::Escort { x, y, label, .. } => {
                    (*x, *y, label)
                }
                Objective::HoldZone { zone, label, .. } => {
                    ((zone.x0 + zone.x1) / 2., (zone.y0 + zone.y1) / 2., label)
                }
                _ => continue,
            };
            assert!(
                x.abs().max(y.abs()) <= 0.80,
                "{label} too close to a map edge"
            );
            let z = game.get_elevation_at(x, y) * native::game::TERRAIN_Z_SCALE;
            for (w, h) in [(1400, 501), (1920, 420), (800, 600), (400, 600)] {
                game.set_camera_viewport(w, h);
                for zoom in [1., 2., 6.5, MAX_ZOOM] {
                    let c = game.focus_camera(x, y, zoom);
                    let (hx, hy) =
                        native::renderer::view_half_extents(c.half_extent(), w as f32 / h as f32);
                    let px = (1. - ((x - c.pos.x) / hx).abs()) * w as f32 / 2.;
                    let py = (1. - (((y - c.pos.y) * tilt.cos() + z * tilt.sin()) / hy).abs())
                        * h as f32
                        / 2.;
                    assert!(
                        px >= 32. && py >= 32.,
                        "{label} {w}x{h} zoom {zoom} margin {px} {py}"
                    );
                }
            }
        }
    }
}

#[test]
fn wide_view_can_scroll_to_both_map_edges_even_at_overview() {
    let mut g = GameState::new();
    g.set_camera_viewport(1800, 400);
    for sign in [1., -1.] {
        let overview = g.pan_camera(sign * 10., sign * 10.);
        assert_eq!(overview.pos.x, 0.);
        assert!(sign * overview.pos.y > 0.0 && overview.pos.y.abs() < 1.);
        g.set_camera(0., 0., 6.);
        let c = g.pan_camera(sign * 10., sign * 10.);
        assert!(c.pos.x.abs() < 1. && c.pos.y.abs() < 1.);
        assert!(sign * c.pos.y > 1. - c.half_extent());
        assert_eq!(g.zoom_camera(1.0, Vec3::ZERO), c);
        g.set_camera(0., 0., 1.);
    }
}

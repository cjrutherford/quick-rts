//! Serialization boundary contracts.
//!
//! These are the tests that would have caught the minimap/canvas transpose: the
//! Rust engine used to emit grids in column-major order while every Dart
//! consumer read them as row-major, so the two representations of a map
//! disagreed and nothing detected it.

use native::game::{GameState, MAP_FORMAT_HEADER, MAP_FORMAT_HEADER_V1, MAP_SIZE};

/// Row-major means index == y * size + x.
#[test]
fn map_grid_is_row_major() {
    let mut game = GameState::new();
    game.load_campaign_mission(0);
    let size = game.map.size();

    // Make one cell unambiguous: (x=3, y=7) is the only blocked cell.
    for x in 0..size {
        for y in 0..size {
            game.map.grid[x][y] = true;
        }
    }
    game.map.grid[3][7] = false;

    let grid = game.map_grid_row_major();
    assert_eq!(grid.len(), size * size);
    assert!(
        !grid[7 * size + 3],
        "blocked cell (3,7) should sit at row-major index {}",
        7 * size + 3
    );
    assert!(
        grid[3 * size + 7],
        "cell (3,7) must NOT appear at the transposed index {}",
        3 * size + 7
    );
}

#[test]
fn map_elevation_is_row_major() {
    let mut game = GameState::new();
    game.load_campaign_mission(0);
    let size = game.map.size();

    for x in 0..size {
        for y in 0..size {
            game.map.elevation[x][y] = 0.0;
        }
    }
    game.map.elevation[3][7] = 1.25;

    let elev = game.map_elevation_row_major();
    assert!(
        (elev[7 * size + 3] - 1.25).abs() < 1e-6,
        "elevation for (3,7) must be at row-major index {}",
        7 * size + 3
    );
    assert!(
        (elev[3 * size + 7] - 0.0).abs() < 1e-6,
        "elevation must not appear at the transposed index"
    );
}

/// `get_map_grid` and `save_map` must agree cell for cell, or the in-app map
/// tools and the on-disk format disagree about the same map.
#[test]
fn accessors_and_save_map_agree() {
    let mut game = GameState::new();
    game.load_campaign_mission(1);
    game.paint_obstacle(-0.35, 0.42, true);
    game.paint_obstacle(0.11, -0.77, true);
    game.paint_elevation(0.44, 0.31, 0.25, 1.4);

    let grid = game.map_grid_row_major();
    let elev = game.map_elevation_row_major();
    let saved = game.save_map();
    let lines: Vec<&str> = saved.lines().collect();

    assert_eq!(
        lines.len(),
        4,
        "payload must be header/grid/elevations/water"
    );
    assert_eq!(lines[0], MAP_FORMAT_HEADER);

    let saved_grid: Vec<bool> = lines[1].chars().map(|c| c == '1').collect();
    let saved_elev: Vec<f32> = lines[2]
        .split(',')
        .map(|s| s.parse::<f32>().expect("elevation must parse"))
        .collect();

    assert_eq!(saved_grid, grid, "save_map grid must match get_map_grid");
    for (i, (a, b)) in saved_elev.iter().zip(elev.iter()).enumerate() {
        assert!(
            (a - b).abs() < 1e-3,
            "save_map elevation[{i}] {a} != get_map_elevation {b}"
        );
    }
}

#[test]
fn scene_round_trip_preserves_cell_positions() {
    let mut game = GameState::new();
    game.load_campaign_mission(0);

    for x in 0..MAP_SIZE {
        for y in 0..MAP_SIZE {
            game.map.grid[x][y] = true;
            game.map.elevation[x][y] = 0.0;
        }
    }
    // Distinct signature cells so a transpose cannot round-trip by accident.
    // (11,3) is blocked and its transpose (3,11) is walkable, so a swapped
    // index order fails both of the assertions below.
    game.map.grid[2][5] = false;
    game.map.grid[11][3] = false;
    game.map.grid[3][11] = true;
    game.map.elevation[8][15] = 1.75;
    game.map.elevation[15][8] = 0.0;

    let before = game.save_scene();

    let mut restored = GameState::new();
    assert!(restored.load_scene(&before), "scene must parse");

    assert!(!restored.map.grid[2][5], "cell (2,5) must stay blocked");
    assert!(!restored.map.grid[11][3], "cell (11,3) must stay blocked");
    assert!(
        restored.map.grid[3][11],
        "cell (3,11) must stay walkable; a blocked (3,11) means the grid was transposed"
    );
    assert!(
        (restored.map.elevation[8][15] - 1.75).abs() < 1e-3,
        "elevation (8,15) must survive the round trip"
    );
    assert!(
        (restored.map.elevation[15][8] - 0.0).abs() < 1e-3,
        "elevation (15,8) must survive the round trip; a transposed grid would swap them"
    );
}

#[test]
fn load_map_rejects_malformed_payloads() {
    let mut game = GameState::new();
    let good = game.save_map();

    // Must accept its own output.
    assert!(game.load_map(&good), "engine must load its own payload");

    // Legacy grid-only format is gone; reject rather than misinterpret.
    assert!(
        !game.load_map(&"1".repeat(400)),
        "legacy headerless payload must be rejected"
    );
    // Wrong header.
    assert!(
        !game.load_map(&good.replacen(MAP_FORMAT_HEADER, "RTSMAP9", 1)),
        "unknown header must be rejected"
    );
    // Short grid.
    let bad_grid = good.replace(&good.lines().nth(1).unwrap().to_string(), &"1".repeat(399));
    assert!(!game.load_map(&bad_grid), "short grid must be rejected");
    // Non-numeric elevation.
    let bad_elev = format!(
        "{}\n{}\n{}",
        MAP_FORMAT_HEADER,
        "1".repeat(MAP_SIZE * MAP_SIZE),
        vec!["oops"; MAP_SIZE * MAP_SIZE].join(",")
    );
    assert!(
        !game.load_map(&bad_elev),
        "non-numeric elevation must be rejected"
    );
}

/// The Dart model and the Rust engine both claim to own the format header.
/// Nothing stopped them drifting, and a drift here would show up as the editor
/// rejecting every map the engine writes -- the same class of bug as the
/// whitespace-vs-comma validator that rejected every real map.
#[test]
fn the_dart_payload_knows_the_same_header_as_the_engine() {
    let dart = include_str!("../../app/lib/src/map_payload.dart");
    let declared = format!("static const String header = '{MAP_FORMAT_HEADER}';");
    assert!(
        dart.contains(&declared),
        "MapPayload.header must be '{MAP_FORMAT_HEADER}' to match MAP_FORMAT_HEADER; \
         the Dart source no longer declares it that way"
    );
    // And the previous header must stay declared, because `load_map` still reads
    // it and the Dart parser has to agree about which files are openable.
    assert!(
        dart.contains(&format!(
            "static const String previousHeader = '{MAP_FORMAT_HEADER_V1}';"
        )),
        "MapPayload.previousHeader must be '{MAP_FORMAT_HEADER_V1}'"
    );
}

/// Painting water and reading it back agree, and agree with what gets saved.
///
/// Three accessors describing one mask is three chances to disagree, and the
/// water brush is the first thing that writes it from the editor.
#[test]
fn painting_water_is_visible_through_every_accessor() {
    let mut game = GameState::new();
    assert!(
        game.map_water_row_major().iter().all(|w| !w),
        "a fresh map must be dry"
    );

    game.paint_water(0.44, 0.31, 0.25, true);
    let painted = game.map_water_row_major();
    assert!(
        painted.iter().filter(|w| **w).count() > 0,
        "the brush should have marked something wet"
    );

    // The saved payload must carry exactly the same mask.
    let saved = game.save_map();
    let water_line = saved.lines().nth(3).expect("a v2 payload has a water line");
    let from_file: String = water_line
        .chars()
        .map(|c| if c == '1' { 't' } else { 'f' })
        .collect();
    let from_accessor: String = painted.iter().map(|w| if *w { 't' } else { 'f' }).collect();
    assert_eq!(
        from_file, from_accessor,
        "the water line on disk and the accessor must describe the same mask"
    );

    // And clearing it must actually clear it.
    game.paint_water(0.44, 0.31, 0.25, false);
    assert!(
        game.map_water_row_major().iter().all(|w| !w),
        "erasing must leave no water behind"
    );
}

/// Water survives a save/load round trip, which is the entire point of adding it
/// to the format.
#[test]
fn water_survives_a_save_and_load_round_trip() {
    let mut game = GameState::new();
    game.paint_water(0.44, 0.31, 0.25, true);
    let saved = game.save_map();

    let mut reloaded = GameState::new();
    assert!(reloaded.load_map(&saved), "a freshly saved map must load");
    assert_eq!(
        reloaded.map.water, game.map.water,
        "the water mask must survive the round trip"
    );
    assert!(
        reloaded.map.water.iter().flatten().any(|w| *w),
        "the fixture should actually have water in it, or this test proves nothing"
    );
}

/// A `RTSMAP1` payload loads as a map with no water, rather than being refused.
#[test]
fn a_previous_version_map_loads_as_dry() {
    let mut game = GameState::new();
    game.paint_water(0.44, 0.31, 0.25, true);
    let saved = game.save_map();
    let lines: Vec<&str> = saved.lines().collect();
    let as_v1 = format!("{MAP_FORMAT_HEADER_V1}\n{}\n{}\n", lines[1], lines[2]);

    let mut reloaded = GameState::new();
    assert!(
        reloaded.load_map(&as_v1),
        "an older map must still open; refusing it would strand existing work"
    );
    assert!(
        reloaded.map.water.iter().flatten().all(|w| !*w),
        "a map with no water line must load with no water, not inherit any"
    );
    assert_eq!(reloaded.map.grid, game.map.grid, "the grid must survive");
}

#[test]
fn save_map_payload_shape_is_documented() {
    let game = GameState::new();
    let saved = game.save_map();
    let lines: Vec<&str> = saved.lines().collect();

    assert_eq!(lines[0], MAP_FORMAT_HEADER);
    assert_eq!(
        lines[1].len(),
        MAP_SIZE * MAP_SIZE,
        "grid line must be exactly {} cells",
        MAP_SIZE * MAP_SIZE
    );
    assert_eq!(
        lines[2].split(',').count(),
        MAP_SIZE * MAP_SIZE,
        "elevation line must carry {} values",
        MAP_SIZE * MAP_SIZE
    );
}

/// The camera tilt exists in two languages.
///
/// `WorldCoords.tiltDegrees` in `app/lib/src/coords.dart` is the *only* renderer
/// on web -- the GPU path is unavailable in a browser -- so if this constant
/// drifts from the Rust one, the same unit appears in two different places
/// depending on which target the game is running on. That is the same class of
/// bug as the terrain palette that used to be duplicated between the shader and
/// the minimap, and it is exactly as invisible until someone opens both.
#[test]
fn the_camera_tilt_matches_the_dart_painter() {
    let coords = include_str!("../../app/lib/src/coords.dart");

    let declared = coords
        .lines()
        .find_map(|line| {
            line.trim()
                .strip_prefix("static const double tiltDegrees = ")
        })
        .and_then(|rest| rest.trim_end_matches(';').trim().parse::<f32>().ok())
        .expect("coords.dart should declare tiltDegrees as a literal f32");

    assert_eq!(
        declared,
        native::coords::TILT_DEGREES,
        "the Rust renderer and the Dart painter disagree about the camera tilt, \\
         so desktop and web would place everything differently"
    );
    assert!(
        declared > 0.0 && declared < 90.0,
        "a tilt of {declared} degrees is not a tilted view"
    );
}

/// The minimap must not carry its own terrain palette.
///
/// It did once: four hardcoded elevation bands in `minimap.dart`, alongside the
/// shader's copy in WGSL. Three copies of one palette, in three places, and the
/// symptom when they drift is a minimap that lies about the map it exists to
/// navigate -- which is silent and looks fine in every screenshot.
///
/// The guard is structural: the Dart minimap must take its colours from the engine
/// and must not classify elevation itself.
#[test]
fn the_minimap_takes_its_terrain_colours_from_the_engine() {
    let minimap = include_str!("../../app/lib/src/ui/editor/minimap.dart");

    // Match the *declaration*, not the bare name. The first version of this
    // assertion grepped for "_colorFor" anywhere and failed on the comment
    // explaining why the function was deleted -- a guard that cries wolf gets
    // deleted, so it has to be precise about what it forbids.
    assert!(
        !minimap.contains("Color _colorFor("),
        "minimap.dart still declares a terrain colour function; it should read the \
         engine's appearance grid instead"
    );
    // Belt and braces: none of the old hardcoded palette survives either.
    for band in ["0xFF047857", "0xFF10B981", "0xFFB45309"] {
        assert!(
            !minimap.contains(band),
            "minimap.dart still hardcodes the old elevation palette ({band})"
        );
    }
    assert!(
        minimap.contains("appearance"),
        "minimap.dart should be painting from the appearance grid"
    );

    // And the engine has to actually produce one.
    let mut game = native::game::GameState::new();
    game.clear_units();
    game.paint_water(0.4, 0.4, 0.2, true);
    game.paint_elevation(-0.3, -0.3, 0.3, 1.2);

    let parsed: Vec<Vec<f32>> = serde_json::from_str(&game.appearance_grid_json())
        .expect("the appearance grid must be valid JSON");
    assert_eq!(
        parsed.len(),
        native::game::MAP_SIZE * native::game::MAP_SIZE,
        "one colour per cell, or the minimap would have gaps"
    );
    for cell in &parsed {
        assert_eq!(cell.len(), 3, "RGB triplets only");
        for channel in cell {
            assert!(
                (0.0..=1.0).contains(channel),
                "channel {channel} out of range; the minimap would clamp it and \\
                 the battlefield would not, so they would diverge"
            );
        }
    }
}

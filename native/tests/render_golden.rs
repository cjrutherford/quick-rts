//! Render regression tests for the WGPU pipeline.
//!
//! These exist because the renderer shipped two total defects (degenerate
//! indices, and per-draw uniform writes that collapsed every draw onto one
//! transform) while the test suite was green. Both produced a framebuffer
//! containing exactly one colour. Every assertion below is chosen to fail on
//! that class of failure.

use native::game::{Faction, GameState, UnitKind};
use native::renderer::Renderer;
use std::collections::BTreeMap;

const WIDTH: u32 = 768;
const HEIGHT: u32 = 576;

/// Renders and returns the framebuffer for *this* scene, failing if it never
/// arrives.
///
/// Two things make this necessary rather than merely convenient:
///
/// * Readback became asynchronous in D1, so a bare `render_to_bytes` can return
///   empty.
/// * More subtly, it can also return a **stale** frame -- one from a scene
///   rendered earlier. Asking for "whatever is ready" is fine for a display and
///   wrong for a golden image, where it shows up as a phantom rendering defect.
///   The symptom was an intermittently failing
///   `no_defect_b_collapsed_instances`, which is exactly the shape of a test that
///   gets muted instead of investigated.
///
/// The bound matters too: a readback that never completes is a real bug, and an
/// unbounded loop would hide it behind a test timeout.
fn render_until_ready(renderer: &Renderer, game: &GameState) -> Vec<u8> {
    let bytes = renderer.capture(game, std::time::Duration::from_secs(5));
    assert!(
        !bytes.is_empty(),
        "no frame for this scene was read back within 5s"
    );
    bytes
}

/// Set by CI, where a skipped render test is indistinguishable from a passing
/// one.
///
/// The plan this file comes from is explicit that the renderer shipped two total
/// defects "while the suite was green, because nothing rendered a pixel". A
/// runner with no GPU adapter would skip all five tests here and report success,
/// which is the same hole in a smaller hole. So CI installs a software Vulkan
/// driver and sets this, and a missing adapter becomes a failure rather than a
/// skip.
const REQUIRE_GPU: &str = "QUICK_RTS_REQUIRE_GPU";

fn gpu_required() -> bool {
    std::env::var(REQUIRE_GPU).is_ok_and(|v| v == "1")
}

/// Minimal blocking GPU test harness: no GPU means the test reports that it
/// could not run rather than silently passing, which is what the previous
/// glTF test did.
fn with_renderer<F: FnOnce(&Renderer, &GameState)>(label: &str, body: F) {
    let rt = match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(rt) => rt,
        Err(e) => {
            if gpu_required() {
                panic!("{REQUIRE_GPU}=1 and could not build a runtime: {e}");
            }
            eprintln!("SKIP {label}: could not build runtime: {e}");
            return;
        }
    };

    rt.block_on(async {
        let renderer = match Renderer::new(WIDTH, HEIGHT).await {
            Ok(r) => r,
            Err(e) => {
                if gpu_required() {
                    panic!(
                        "{REQUIRE_GPU}=1 and no usable GPU adapter ({e:?}). Render \
                         tests must actually run: install a Vulkan driver, or run \
                         with VK_ICD_FILENAMES pointing at lavapipe."
                    );
                }
                eprintln!("SKIP {label}: no usable GPU adapter ({e:?})");
                return;
            }
        };

        let mut game = GameState::new();
        game.load_campaign_mission(0);
        for _ in 0..120 {
            game.tick();
        }
        body(&renderer, &game);
    });
}

fn histogram(bytes: &[u8]) -> BTreeMap<[u8; 3], usize> {
    let mut h = BTreeMap::new();
    for c in bytes.as_chunks::<4>().0 {
        *h.entry([c[0], c[1], c[2]]).or_insert(0usize) += 1;
    }
    h
}

/// Writes a PNG so a rendered frame can be eyeballed or diffed in review.
fn write_png(path: &str, bytes: &[u8], width: u32, height: u32) -> std::io::Result<()> {
    let mut rgba = Vec::with_capacity((width * height * 4) as usize);
    // Framebuffer arrives as RGBA8; PNG stores RGBA directly.
    for c in bytes.as_chunks::<4>().0 {
        rgba.extend_from_slice(c);
    }
    let file = std::fs::File::create(path)?;
    let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header()?;
    writer.write_image_data(&rgba)?;
    Ok(())
}

/// The clear colour is (0.008, 0.010, 0.016) linear, which sRGB-encodes to ~#161922.
const CLEAR_COLOR: [u8; 3] = [0x16, 0x19, 0x22];

#[test]
fn framebuffer_is_not_a_flat_fill() {
    with_renderer("flat_fill", |renderer, game| {
        let bytes = render_until_ready(renderer, game);
        assert_eq!(
            bytes.len(),
            (WIDTH * HEIGHT * 4) as usize,
            "framebuffer must be exactly WIDTH*HEIGHT RGBA"
        );

        let hist = histogram(&bytes);
        assert!(
            hist.len() >= 64,
            "expected a shaded scene with many distinct colours, found {}. \
             A framebuffer of one or two colours means the draw calls are \
             producing no or degenerate fragments.",
            hist.len()
        );

        let clear = hist.get(&CLEAR_COLOR).copied().unwrap_or(0);
        let total = bytes.len() / 4;
        assert!(
            clear < total / 2,
            "at least half the frame is still the clear colour ({clear}/{total})"
        );

        if let Err(e) = write_png("/tmp/quick_rts_render_golden.png", &bytes, WIDTH, HEIGHT) {
            eprintln!("note: could not write reference PNG: {e}");
        }
    });
}

/// Guards the specific symptom of the degenerate-index defect: every pixel
/// identical. Kept separate from the colour-count test so the failure message
/// names the actual bug.
#[test]
fn no_defect_a_degenerate_indices() {
    with_renderer("defect_a", |renderer, game| {
        let bytes = render_until_ready(renderer, game);
        let uniq = histogram(&bytes).len();
        assert!(
            uniq > 1,
            "every pixel is identical ({uniq} colour). Index buffers are filled \
             with u32 and must be drawn with wgpu::IndexFormat::Uint32; drawing \
             them as Uint16 yields degenerate triangles."
        );
    });
}

/// Guards the specific symptom of the per-draw-uniform-write defect, where all
/// instances collapse onto a single transform. Detected by checking that
/// distinct units occupy distinct pixel positions.
/// Two captures of the same scene must be byte-identical.
///
/// If this fails then `capture` is handing back frames from the wrong render, and
/// every other assertion in this file is measuring noise. Added after an
/// intermittent failure where `full` and `one` differed by suspiciously identical
/// pixel counts -- the signature of two captures returning the same frame.
#[test]
fn capturing_the_same_scene_twice_is_byte_identical() {
    with_renderer("capture_stability", |renderer, _harness| {
        let mut scene = GameState::new();
        scene.load_campaign_mission(0);

        // A deliberately different second scene: units removed entirely.
        let mut empty = GameState::new();
        empty.load_campaign_mission(0);
        empty.clear_units();

        let first = render_until_ready(renderer, &scene);
        let of_empty = render_until_ready(renderer, &empty);
        let third = render_until_ready(renderer, &scene);

        // Decisive: `third` must match `first`, not `of_empty`. A capture that
        // returns the previous frame passes an A/A comparison while being
        // completely broken, so the middle capture is what makes this a real
        // test.
        assert_eq!(
            first, third,
            "capturing A, B, A returned A's expected frame the second time? No -- \
             it returned something else, so the readback path is stale"
        );
        assert_ne!(
            first, of_empty,
            "a scene with units and one without rendered identically, so this \
             comparison cannot detect anything"
        );
    });
}

#[test]
fn no_defect_b_collapsed_instances() {
    with_renderer("defect_b", |renderer, game| {
        let _bytes = render_until_ready(renderer, game);

        // Two earlier attempts at this test could not detect the defect it was
        // named for, and both are worth recording.
        //
        // Counting distinct colours on the midline failed because terrain
        // banding supplies three or more by itself.
        //
        // Counting "faction-coloured" pixels failed harder: the default terrain
        // is green, so a scene with one unit measured 199908 such pixels out of
        // 442368 -- 45% of the frame for a single commander. A colour threshold
        // cannot separate a unit from grass.
        //
        // What works is measuring against the same scene with the units
        // removed. Every pixel that changes is unit geometry, by construction,
        // with no colour guessing involved.
        // Flat ground, applied *after* loading: `load_campaign_mission` replays
        // the mission's `elevation_paint`, so flattening first does nothing. The
        // mission's ridge is 1.5 high at the origin, the tilt lifts a point by
        // z * sin(55 deg), and anything standing there projects off the top of
        // the frame. These tests are about silhouettes, not elevation.
        let flat = |scene: &mut GameState| {
            scene.map.elevation = vec![vec![0.0; native::game::MAP_SIZE]; native::game::MAP_SIZE];
        };

        let mut full = GameState::new();
        full.load_campaign_mission(0);
        flat(&mut full);

        let mut bare = GameState::new();
        bare.load_campaign_mission(0);
        flat(&mut bare);
        bare.clear_units();

        let mut one = GameState::new();
        one.load_campaign_mission(0);
        flat(&mut one);
        one.clear_units();
        one.spawn_unit_archetype(
            native::game::Faction::Vanguard,
            native::game::UnitKind::Commander,
            0.0,
            0.0,
        );

        // One kind of unit, many copies.
        //
        // The previous version used the whole mission, which mixes commander,
        // infantry and worker. That worked while every unit shared one mesh, but
        // not after the mesh table: collapsing each *mesh kind* to a single
        // instance still leaves three shapes on screen, which lands the
        // measurement exactly on the old `single * 3` threshold and passes. The
        // test had quietly stopped being able to fail -- and it was the render
        // gate that noticed, not the test.
        //
        // One kind removes the ambiguity. If the draw collapses, every copy lands
        // on the first and the field shows a single unit.
        const COPIES: usize = 24;

        let flat = |scene: &mut GameState| {
            scene.map.elevation = vec![vec![0.0; native::game::MAP_SIZE]; native::game::MAP_SIZE];
        };

        // GameState is not Clone -- the world holds entity handles -- so each
        // scene is built from scratch. They must be identical apart from units,
        // or the comparison measures the difference between the maps.
        let empty_scene = || {
            let mut scene = GameState::new();
            scene.clear_units();
            flat(&mut scene);
            scene
        };

        let bare = empty_scene();

        let mut one = empty_scene();
        one.spawn_unit_archetype(Faction::Vanguard, UnitKind::Infantry, -0.6, -0.6);

        let mut many = empty_scene();
        for i in 0..COPIES {
            // Distinct positions in a grid, so nothing overlaps and each copy is
            // separately visible.
            let col = (i % 6) as f32;
            let row = (i / 6) as f32;
            many.spawn_unit_archetype(
                Faction::Vanguard,
                UnitKind::Infantry,
                -0.75 + col * 0.3,
                -0.75 + row * 0.28,
            );
        }

        // Every frame here must come from `render_until_ready`, not
        // `render_to_bytes`. The latter is the display path: it returns whatever
        // frame happens to be ready, which may be empty or belong to the
        // previously rendered scene. That is right for a display and wrong for a
        // comparison, and it made this test fail about a third of the time with a
        // signature that looked like a rendering defect.
        let many_frame = render_until_ready(renderer, &many);
        let bare_frame = render_until_ready(renderer, &bare);
        let one_frame = render_until_ready(renderer, &one);
        let bare_again = render_until_ready(renderer, &bare);
        // The empty scene has to render identically twice. If it does not, the
        // comparison below is measuring noise, and a passing result means nothing.
        assert_eq!(bare_frame, bare_again, "the empty scene must render stably");

        // Count pixels strictly brightened over the bare terrain rather than
        // any changed pixel: ground contact shadows darken the terrain via the
        // quad VFX pass even when 3D unit mesh instancing collapses to 1 copy.
        let drawn = lit_unit_pixels(&many_frame, &bare_frame);
        let single = lit_unit_pixels(&one_frame, &bare_frame);

        assert!(
            single > 0,
            "a single unit lit no mesh pixels, which would make the ratio below \
             meaningless"
        );
        assert!(
            drawn >= single * (COPIES / 2),
            "{COPIES} copies lit only {drawn} mesh pixels, but one unit alone \
             accounts for {single}. The 3D mesh draws are collapsing onto each other."
        );
    });
}

/// Counts pixels strictly brightened over `bare` by at least 8 levels on any
/// RGB channel. Contact shadows only darken the terrain (`a[c] <= b[c]`), so
/// this isolates actual lit 3D mesh geometry from ground shadow quads.
fn lit_unit_pixels(a: &[u8], b: &[u8]) -> usize {
    let (a, b) = (a.as_chunks::<4>().0, b.as_chunks::<4>().0);
    a.iter()
        .zip(b.iter())
        .filter(|(x, y)| {
            x[0] > y[0].saturating_add(8)
                || x[1] > y[1].saturating_add(8)
                || x[2] > y[2].saturating_add(8)
        })
        .count()
}

/// The selection ring must be an annulus, not an opaque filled square that
/// hides the unit it is supposed to mark.
#[test]
fn selection_ring_is_hollow() {
    with_renderer("selection_ring", |renderer, _harness_state| {
        let mut scene = GameState::new();
        scene.load_campaign_mission(0);
        scene.clear_units();
        // Flat ground, deliberately. `GameState::new` paints a 1.5-high ridge at
        // the origin, and the tilted camera lifts a point by z * sin(55 deg) --
        // so a unit on that peak projects to ndc_y = 1.24 and off the top of the
        // frame. The ring was being drawn correctly, just out of shot, which
        // looks exactly like "render_type is not reaching the fragment shader".
        // This test is about the ring being an annulus, not about elevation.
        let side = scene.map.size();
        scene.map.elevation = vec![vec![0.0; side]; side];
        let cmd = scene.spawn_unit_archetype(
            native::game::Faction::Vanguard,
            native::game::UnitKind::Commander,
            0.0,
            0.0,
        );
        scene.world.insert_one(cmd, native::game::Selected).unwrap();

        let bytes = render_until_ready(renderer, &scene);

        if let Err(e) = write_png("/tmp/quick_rts_selection_ring.png", &bytes, WIDTH, HEIGHT) {
            eprintln!("note: could not write reference PNG: {e}");
        }

        // The ring is violet [0.55, 0.36, 0.96]; its centre must show the unit
        // beneath it rather than violet. Units now render a desaturated faction
        // body with team-colour accents (no longer pure emerald), so "the unit is
        // visible" means: not violet, and distinct from the bare terrain.
        let is_violet = |c: [u8; 3]| {
            // Violet has red above green; the azure team accent has green above red.
            c[2] as i32 > c[1] as i32 + 30 && c[2] as i32 > c[0] as i32 + 30 && c[0] > c[1]
        };
        let ground_at = |x: usize, y: usize| {
            let o = (y * WIDTH as usize + x) * 4;
            [bytes[o], bytes[o + 1], bytes[o + 2]]
        };
        let ground = ground_at(200, 300);
        let differs_from_ground =
            |c: [u8; 3]| (0..3).any(|i| (c[i] as i32 - ground[i] as i32).abs() > 12);

        let centre = (WIDTH as usize / 2, HEIGHT as usize / 2);
        let mut centre_px = [0u8; 3];
        let mut violet_seen = false;
        let mut scan_violet = 0usize;

        for y in 0..HEIGHT as usize {
            for x in 0..WIDTH as usize {
                let o = (y * WIDTH as usize + x) * 4;
                let c = [bytes[o], bytes[o + 1], bytes[o + 2]];
                if is_violet(c) {
                    violet_seen = true;
                    scan_violet += 1;
                }
                if (x, y) == centre {
                    centre_px = c;
                }
            }
        }

        assert!(
            // Units are drawn smaller on the enlarged maps, so the ring is too.
            violet_seen && scan_violet > 60,
            "selection ring pixels not found ({scan_violet}); render_type is not \
             reaching the fragment shader"
        );

        assert!(
            !is_violet(centre_px) && differs_from_ground(centre_px),
            "selection ring is opaque: the pixel at the unit's centre is {:?}, \
             which means the ring is being drawn as a filled quad instead of an \
             annulus and is hiding the unit",
            centre_px
        );
    });
}

#[test]
fn renderer_resize_produces_requested_buffer_size() {
    with_renderer("resize_renderer", |renderer, game| {
        assert_eq!(renderer.dimensions(), (WIDTH, HEIGHT));
        assert!(renderer.resize(640, 384));
        assert_eq!(renderer.dimensions(), (640, 384));
        let bytes = render_until_ready(renderer, game);
        assert_eq!(bytes.len(), (640 * 384 * 4) as usize);
        let distinct = histogram(&bytes).len();
        assert!(
            distinct > 32,
            "resized framebuffer looks flat ({distinct} distinct RGB values)"
        );
    });
}

#[test]
fn combat_tracers_render_visible_glow() {
    with_renderer("combat_tracers", |renderer, _harness_state| {
        let mut scene = GameState::new();
        scene.clear_units();
        scene.map.elevation = vec![vec![0.0; native::game::MAP_SIZE]; native::game::MAP_SIZE];
        scene.spawn_unit_archetype(Faction::Vanguard, UnitKind::Infantry, -0.05, 0.0);
        scene.spawn_unit_archetype(Faction::CrimsonSwarm, UnitKind::SwarmInfantry, 0.08, 0.0);

        for _ in 0..90 {
            scene.tick();
            if !scene.tracers.is_empty() {
                break;
            }
        }
        assert!(
            !scene.tracers.is_empty(),
            "expected opposing units in range to fire and produce combat tracers"
        );

        let with_vfx = render_until_ready(renderer, &scene);
        scene.tracers.clear();
        let without_vfx = render_until_ready(renderer, &scene);

        let changed_pixels = with_vfx
            .as_chunks::<4>()
            .0
            .iter()
            .zip(without_vfx.as_chunks::<4>().0.iter())
            .filter(|(a, b)| a != b)
            .count();
        assert!(
            changed_pixels > 40,
            "expected combat tracers/flashes to visibly alter framebuffer, only {changed_pixels} px changed"
        );
    });
}

#[test]
fn iron_pass_high_density_viewport_captures_the_opening_army() {
    with_renderer("high_density", |renderer, _| {
        let mut game = GameState::new();
        assert!(game.load_campaign_mission(0));
        game.set_camera(-0.54, -0.52, 4.2);
        assert!(renderer.resize(1600, 1200));
        let bytes = render_until_ready(renderer, &game);
        assert_eq!(bytes.len(), 1600 * 1200 * 4);
        let blue = bytes
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|p| p[2] > 120 && p[2].saturating_sub(p[0]) > 60)
            .count();
        assert!(
            blue > 1000,
            "Vanguard missing from opening view ({blue} blue pixels)"
        );
        if let Err(e) = write_png("/tmp/quick_rts_iron_pass.png", &bytes, 1600, 1200) {
            eprintln!("could not write Iron Pass capture: {e}");
        }
    });
}

#[test]
fn field_roster_uses_distinct_mobile_models() {
    with_renderer("field_roster", |renderer, _| {
        let mut game = GameState::new();
        game.clear_units();
        game.fog_of_war_enabled = false;
        game.map.elevation = vec![vec![0.0; native::game::MAP_SIZE]; native::game::MAP_SIZE];
        game.set_camera(0.0, 0.0, 4.2);
        let mut kinds = Vec::new();
        for (i, id) in [
            "vanguard_worker",
            "vanguard_scout",
            "vanguard_infantry",
            "vanguard_tech_weapon",
            "vanguard_tank",
            "vanguard_commander",
            "vanguard_paladin",
            "obsidian_colossus",
            "swarm_mite",
            "swarm_spawnling",
            "swarm_broodling",
            "swarm_ravager",
            "obsidian_sentinel",
            "obsidian_warden",
            "vanguard_howitzer",
        ]
        .iter()
        .enumerate()
        {
            let mesh = native::meshes::definition_mesh(id);
            assert!(!kinds.contains(&mesh), "{id} reuses {mesh:?}");
            kinds.push(mesh);
            let x = (i % 4) as f32 * 0.12 - 0.18;
            let y = 0.165 - (i / 4) as f32 * 0.11;
            let entity = game.spawn_definition(id, x, y, None);
            // Three-quarter view exposes both the weapon and shoulder profile.
            game.world
                .get::<&mut native::game::Unit>(entity)
                .unwrap()
                .facing = -0.72;
        }
        let bytes = render_until_ready(renderer, &game);
        assert_eq!(bytes.len(), (WIDTH * HEIGHT * 4) as usize);
        write_png("/tmp/quick_rts_roster.png", &bytes, WIDTH, HEIGHT).unwrap();
    });
}

#[test]
fn motion_channels_change_the_pose_without_moving_the_unit() {
    with_renderer("motion", |renderer, _| {
        use native::game::{CombatStats, Unit};
        let mut game = GameState::new();
        game.clear_units();
        // Relief would carry the units out of a frame aimed at sea level.
        game.map.elevation = vec![vec![0.0; native::game::MAP_SIZE]; native::game::MAP_SIZE];
        game.map.theme = native::terrain::MapTheme::Frost;
        game.set_camera(0.0, 0.0, 4.2);
        let soldier = game.spawn_definition("vanguard_infantry", 0.0, 0.0, None);
        let tank = game.spawn_definition("vanguard_tank", 0.0, 0.12, None);
        game.tick_count = 1;
        let idle = render_until_ready(renderer, &game);
        game.world.get::<&mut Unit>(soldier).unwrap().moved_at = 1;
        let step = render_until_ready(renderer, &game);
        assert!(idle != step, "no stride");
        {
            let mut stats = game.world.get::<&mut CombatStats>(tank).unwrap();
            stats.attack_cooldown = stats.attack_interval;
        }
        let shot = render_until_ready(renderer, &game);
        assert!(step != shot, "no weapon recoil");
        let later = renderer.capture_at(&game, 1.3, std::time::Duration::from_secs(5));
        assert_eq!(later.len(), shot.len());
        assert!(later != shot, "static weather");
        assert!(
            shot == render_until_ready(renderer, &game),
            "capture clock drifted"
        );
    });
}

#[test]
fn harvester_repair_pulse_connects_worker_and_ally() {
    with_renderer("repair", |renderer, _| {
        use native::game::CombatStats;
        let mut game = GameState::new();
        game.clear_units();
        game.map.elevation = vec![vec![0.0; native::game::MAP_SIZE]; native::game::MAP_SIZE];
        game.fog_of_war_enabled = false;
        game.set_camera(0.0, 0.0, 3.0);
        let worker = game.spawn_definition("vanguard_worker", -0.09, 0.0, None);
        let tank = game.spawn_definition("vanguard_tank", 0.09, 0.0, None);
        game.world.get::<&mut CombatStats>(tank).unwrap().hp -= 5.0;
        for _ in 0..GameState::REPAIR_TICKS {
            game.tick();
        }
        assert_eq!(game.repair_links, [(worker, tank)]);
        let start = render_until_ready(renderer, &game);
        for _ in 0..GameState::REPAIR_TICKS / 2 {
            game.tick();
        }
        let mid = render_until_ready(renderer, &game);
        write_png("/tmp/quick-rts-repair.png", &mid, WIDTH, HEIGHT).unwrap();
        let links = std::mem::take(&mut game.repair_links);
        let idle = render_until_ready(renderer, &game);
        game.repair_links = links;
        let changed = |other: &[u8], from: usize, to: usize| {
            mid.as_chunks::<4>()
                .0
                .iter()
                .zip(other.as_chunks::<4>().0.iter())
                .enumerate()
                .filter(|(i, (a, b))| (from..to).contains(&(i % WIDTH as usize)) && a != b)
                .count()
        };
        assert_eq!(
            changed(&idle, 0, 220) + changed(&idle, 550, 768),
            0,
            "repair beam overshot its endpoints"
        );
        assert!(changed(&idle, 340, 428) > 80, "missing repair beam");
        assert!(changed(&start, 340, 428) > 20, "pulse did not travel");
        assert!(changed(&idle, 460, 515) > 35, "missing recipient marker");
        for i in 0..GameState::REPAIR_TICKS * 2 {
            if let Ok(dir) = std::env::var("QUICK_RTS_REPAIR_FRAMES") {
                let frame = render_until_ready(renderer, &game);
                write_png(&format!("{dir}/{i:03}.png"), &frame, WIDTH, HEIGHT).unwrap();
            }
            game.tick();
        }
        assert!(game.repair_links.is_empty());
    });
}

#[test]
fn iron_pass_truck_moves_only_with_cover() {
    with_renderer("truck", |renderer, _| {
        let mut g = GameState::new();
        assert!(g.load_campaign_mission(0));
        g.set_camera(0.27, 0.66, 4.2);
        g.mission.as_mut().unwrap().progress[1].complete = true;
        g.evaluate_objectives();
        let parked = render_until_ready(renderer, &g);
        let mut cover = Vec::new();
        for _ in 0..3 {
            cover.push(g.spawn_definition("vanguard_infantry", 0.27, 0.58, None));
        }
        g.evaluate_objectives();
        g.tick_count += 30 * 60;
        g.evaluate_objectives();
        for id in cover {
            g.world.despawn(id).unwrap();
        }
        g.evaluate_objectives();
        let position = g.mission.as_ref().unwrap().progress[3].fraction.unwrap();
        assert!((position - 30. / 65.).abs() < 0.001);
        g.tick_count += 15 * 60;
        g.evaluate_objectives();
        assert_eq!(
            g.mission.as_ref().unwrap().progress[3].fraction,
            Some(position)
        );
        let crossing = render_until_ready(renderer, &g);
        write_png("/tmp/qr-truck.png", &crossing, WIDTH, HEIGHT).unwrap();
        let changes = parked
            .as_chunks::<4>()
            .0
            .iter()
            .zip(crossing.as_chunks::<4>().0.iter())
            .filter(|(a, b)| a[0].abs_diff(b[0]) > 50)
            .count();
        assert!(
            changes > 400,
            "truck movement changed only {changes} pixels"
        );
    });
}

#[test]
fn finale_and_opening_share_a_renderer_across_resolution_changes() {
    with_renderer("campaign_scale", |renderer, _| {
        let mut game = GameState::new();
        game.set_fog_of_war(true);
        for (index, x, y, zoom) in [(9, -0.04, -0.78, 9.66), (0, -0.72, -0.52, 5.56)] {
            assert!(game.load_campaign_mission(index));
            game.set_camera(x, y, zoom);
            let frame = render_until_ready(renderer, &game);
            let allies = frame
                .as_chunks::<4>()
                .0
                .iter()
                .filter(|p| p[2] > 120 && p[2].saturating_sub(p[0]) > 60)
                .count();
            assert!(allies > 200, "missing army on mission {}", index + 1);
        }
    });
}

/// Art-review captures at the aspect ratio and opening zoom players really see.
///
/// The other captures in this file are close to square, which is how a camera
/// that stretched every unit to the window's aspect ratio went unnoticed. Run
/// with `QUICK_RTS_GALLERY=<dir> cargo test --test render_golden -- --ignored`.
#[test]
#[ignore = "writes review images; needs QUICK_RTS_GALLERY"]
fn gallery() {
    let Ok(dir) = std::env::var("QUICK_RTS_GALLERY") else {
        return;
    };
    let only = std::env::var("QUICK_RTS_GALLERY_ONLY").unwrap_or_default();
    let wanted = |name: &str| only.is_empty() || only.split(',').any(|o| o == name);
    let (w, h) = (1920, 960);
    with_renderer("gallery", |renderer, _| {
        assert!(renderer.resize(w, h));
        for (index, mission) in native::missions::catalogue().all().iter().enumerate() {
            let name = format!("m{}", index + 1);
            if !wanted(&name) {
                continue;
            }
            let mut game = GameState::new();
            assert!(game.load_campaign_mission(index));
            game.set_fog_of_war(true);
            for _ in 0..90 {
                game.tick();
            }
            let home = &mission.spawns[0];
            let zoom = 3.15 * (1.0 + game.field_scale) / 2.0;
            game.set_camera(home.x + 0.05, home.y + 0.03, zoom);
            let frame = render_until_ready(renderer, &game);
            write_png(&format!("{dir}/{name}.png"), &frame, w, h).unwrap();
        }
        // The lie of the land, without fog: where relief has to read or not at all.
        for index in 0..native::missions::catalogue().all().len() {
            let name = format!("w{}", index + 1);
            if !wanted(&name) {
                continue;
            }
            let mut game = GameState::new();
            assert!(game.load_campaign_mission(index));
            game.fog_of_war_enabled = false;
            game.set_camera(0.0, 0.0, 1.5);
            let frame = render_until_ready(renderer, &game);
            write_png(&format!("{dir}/{name}.png"), &frame, w, h).unwrap();
        }
        // Two armies face to face with no fog: the figure/ground and team test.
        for skin in 0..8 {
            let name = ["clash", "s1", "s2", "s3", "s4", "s5", "s6", "s7"][skin];
            if !wanted(name) {
                continue;
            }
            let mut game = GameState::new();
            assert!(game.load_campaign_mission(0));
            for side in 0..native::livery::SIDES {
                let worn: Vec<_> = native::livery::built_in()
                    .iter()
                    .filter(|l| l.side as usize == side)
                    .collect();
                game.liveries[side] = worn[skin % worn.len()].clone();
            }
            game.fog_of_war_enabled = false;
            game.clear_units();
            game.set_camera(-0.45, -0.45, 4.2);
            let vanguard = [
                "vanguard_infantry",
                "vanguard_infantry",
                "vanguard_tech_weapon",
                "vanguard_scout",
                "vanguard_tank",
                "vanguard_howitzer",
                "vanguard_paladin",
                "vanguard_commander",
                "vanguard_worker",
            ];
            let hostile = [
                "swarm_spawnling",
                "swarm_mite",
                "swarm_ravager",
                "swarm_broodling",
                "obsidian_sentinel",
                "obsidian_warden",
                "obsidian_colossus",
                "swarm_hauler",
                "obsidian_sentinel",
            ];
            for (i, id) in vanguard.iter().enumerate() {
                let (c, r) = ((i % 5) as f32, (i / 5) as f32);
                game.spawn_definition(id, -0.63 + c * 0.075, -0.56 + r * 0.075, None);
            }
            for (i, id) in hostile.iter().enumerate() {
                if native::content::content().get(id).is_none() {
                    eprintln!("no definition {id}");
                    continue;
                }
                let (c, r) = ((i % 5) as f32, (i / 5) as f32);
                game.spawn_definition(id, -0.63 + c * 0.075, -0.36 + r * 0.075, None);
            }
            let frame = render_until_ready(renderer, &game);
            write_png(&format!("{dir}/{name}.png"), &frame, w, h).unwrap();
        }
    });
}

#[test]
fn studio_playtest_resize_cannot_split_a_native_frame() {
    use native::api;
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    if let Err(error) = runtime.block_on(api::create_renderer(704, 600)) {
        assert!(!gpu_required(), "renderer unavailable: {error}");
        return;
    }
    assert!(api::load_mission(5).contains("mission_6_brood_basin"));
    let barrier = std::sync::Barrier::new(2);
    // The viewport callback runs synchronously while Flutter's previous
    // request for pixels can still be on the bridge worker.
    std::thread::scope(|workers| {
        workers.spawn(|| {
            barrier.wait();
            for _ in 0..24 {
                let len = api::render_frame_to_bytes().len();
                assert!(len == 0 || len == 704 * 600 * 4 || len == 1280 * 464 * 4);
            }
        });
        barrier.wait();
        for _ in 0..6 {
            assert!(api::resize_renderer(1280, 464));
            assert!(api::resize_renderer(704, 600));
        }
    });
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while api::render_frame_to_bytes().len() != 704 * 600 * 4 {
        assert!(
            std::time::Instant::now() < deadline,
            "Studio did not repaint"
        );
    }
}

#[test]
fn unexplored_scenery_leaves_no_shadows_on_the_shroud() {
    with_renderer("unexplored_scenery", |renderer, _| {
        let mut scene = GameState::new();
        scene.load_campaign_mission(0);
        scene.clear_units();
        scene.set_camera(-0.45, -0.45, 4.0);
        scene.set_fog_of_war(true);
        let hidden = render_until_ready(renderer, &scene);
        // At this zoom the viewport is entirely inside the map. A tree or
        // boulder shadow would introduce dark pixels on the uniform shroud.
        assert_eq!(histogram(&hidden).len(), 1);
        scene.set_fog_of_war(false);
        let revealed = render_until_ready(renderer, &scene);
        assert!(histogram(&revealed).len() > 100);
    });
}

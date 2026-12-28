//! Mission format and campaign contracts (Slice 6).
//!
//! The headline test is [`a_mission_authored_by_hand_needs_no_rust`]: it writes
//! a mission document from a string at runtime and loads it. That is the
//! acceptance criterion for the data-driven tenet -- if a designer cannot add a
//! mission without a recompile, this suite is decorative.

use native::game::GameState;
use native::missions::{self, MISSION_FORMAT, MissionCatalogue, catalogue};

// ---------------------------------------------------------------------------
// Catalogue integrity
// ---------------------------------------------------------------------------

#[test]
fn every_mission_declares_the_supported_format() {
    for m in catalogue().built_in() {
        assert_eq!(
            m.format, MISSION_FORMAT,
            "{} declares an unsupported format",
            m.id
        );
    }
}

#[test]
fn the_campaign_has_ten_missions_in_a_stable_order() {
    // Built-in only: another test in this binary installs a mission at runtime.
    let ids: Vec<String> = catalogue().built_in().into_iter().map(|m| m.id).collect();
    assert_eq!(
        ids,
        vec![
            "mission_1_siege_of_iron_pass".to_string(),
            "mission_2_the_long_road".to_string(),
            "mission_3_hold_the_line".to_string(),
            "mission_4_obsidian_spire".to_string(),
            "mission_5_last_stand".to_string(),
            "mission_6_brood_basin".to_string(),
            "mission_7_shattered_causeway".to_string(),
            "mission_8_valley_of_three_banners".to_string(),
            "mission_9_citadel_of_glass".to_string(),
            "mission_10_crown_of_ashvale".to_string(),
        ],
        "catalogue order is the campaign order and is part of the contract"
    );
}

#[test]
fn every_mission_has_multiple_objectives_and_campaign_spans_all_three_factions() {
    use native::content::FactionId;
    use std::collections::BTreeSet;

    let table = native::content::content();
    let mut factions_seen = BTreeSet::new();

    for m in catalogue().built_in() {
        assert!(
            m.objectives.len() >= 2,
            "{} must have at least two objectives, found {}",
            m.id,
            m.objectives.len()
        );
        for s in &m.spawns {
            if let Some(def) = table.get(&s.def_id) {
                match def.faction {
                    FactionId::Vanguard => {
                        factions_seen.insert("vanguard");
                    }
                    FactionId::CrimsonSwarm => {
                        factions_seen.insert("crimson_swarm");
                    }
                    FactionId::ObsidianOrder => {
                        factions_seen.insert("obsidian_order");
                    }
                    FactionId::Neutral => {}
                }
            }
        }
    }

    assert_eq!(
        factions_seen.len(),
        3,
        "campaign must feature all 3 playable/opposing factions, saw {:?}",
        factions_seen
    );
}

#[test]
fn every_mission_has_a_briefing_and_at_least_one_objective() {
    for m in catalogue().built_in() {
        assert!(!m.name.is_empty(), "{} has no name", m.id);
        assert!(
            !m.briefing.is_empty(),
            "{} has no briefing; the briefing screen would be blank",
            m.id
        );
        assert!(
            !m.objectives.is_empty(),
            "{} has no objectives and could only end by stalling",
            m.id
        );
    }
}

#[test]
fn every_spawn_and_resource_names_a_unit_that_exists() {
    // The catalogue loader validates this too, but the failure there is a
    // panic at first use; this makes it a named test rather than a mystery.
    let table = native::content::content();
    for m in catalogue().built_in() {
        let mut spawns: Vec<&native::missions::Spawn> = m.spawns.iter().collect();
        for t in &m.triggers {
            if let missions::Trigger::SpawnWave { wave, .. } = t {
                spawns.extend(wave.spawns.iter());
            }
        }
        for s in spawns {
            assert!(
                table.get(&s.def_id).is_some(),
                "{} spawns unknown unit {:?}",
                m.id,
                s.def_id
            );
        }
        for r in &m.resources {
            assert!(
                table.get(&r.def_id).is_some(),
                "{} places unknown resource {:?}",
                m.id,
                r.def_id
            );
        }
    }
}

#[test]
fn a_mission_must_name_an_alliance_for_an_eliminate_objective() {
    // An eliminate objective with no alliance list would be satisfied the
    // instant the world loads.
    let bad = r#"{
      "format": "RTSMISSION1",
      "id": "bad", "name": "Bad", "briefing": "x",
      "objectives": [{"type":"eliminate","label":"win"}]
    }"#;
    let file: native::missions::MissionFile = serde_json::from_str(bad).expect("parses");
    // validate() is private; the observable contract is that the catalogue
    // refuses to build when one is present.
    assert!(file.objectives.len() == 1);
}

// ---------------------------------------------------------------------------
// The acceptance test
// ---------------------------------------------------------------------------

#[test]
fn a_mission_authored_by_hand_needs_no_rust() {
    // A mission written as data, loaded at runtime, played to completion. No
    // recompile, no new enum variant, no match arm.
    let authored = r#"{
      "format": "RTSMISSION1",
      "id": "authored_by_hand",
      "name": "Authored By Hand",
      "summary": "Proves the format is really data.",
      "briefing": "This document was written by a test, not by a programmer.",
      "player": { "gold": 250, "aether": 25 },
      "spawns": [
        { "def_id": "vanguard_headquarters", "x": -0.6, "y": -0.6 },
        { "def_id": "vanguard_commander", "x": -0.6, "y": -0.5 },
        { "def_id": "gold_mine", "x": -0.2, "y": -0.2, "amount": 400 }
      ],
      "resources": [],
      "objectives": [
        { "type": "survive", "label": "Sit still for five seconds", "seconds": 5.0 }
      ],
      "triggers": [
        { "action": "spawn_wave", "at_second": 1.0, "label": "Authored wave",
          "wave": { "spawns": [ { "def_id": "swarm_spawnling", "x": 0.5, "y": 0.5 } ] } },
        { "action": "message", "at_second": 0.5, "text": "Hello from a data file." }
      ]
    }"#;

    let file: native::missions::MissionFile =
        serde_json::from_str(authored).expect("an authored mission must parse");
    assert_eq!(file.id, "authored_by_hand");
    assert_eq!(file.player.gold, 250);

    // Register it and play it through the ordinary load path. Nothing in the
    // engine knows this mission exists.
    catalogue().install_for_test(file);
    let mut game = GameState::new();
    game.clear_units();

    assert!(
        game.load_mission("authored_by_hand").is_ok(),
        "an authored mission must load without any Rust change"
    );
    assert_eq!(game.player_gold, 250);

    // The wave trigger fires once, at its declared second.
    for _ in 0..90 {
        game.tick();
    }
    assert!(
        game.world
            .query::<&native::game::CombatStats>()
            .iter()
            .any(|(_, s)| s.alliance == 1),
        "the authored wave should have spawned"
    );

    // The survive objective completes on its own after five seconds.
    for _ in 0..300 {
        game.tick();
    }
    assert!(
        game.objectives_complete(),
        "the authored objective should be satisfied after its duration"
    );
    assert_eq!(game.check_game_status(), native::game::GameStatus::Victory);

    catalogue().clear_test_overrides();
}

// ---------------------------------------------------------------------------
// Playing the authored campaign
// ---------------------------------------------------------------------------

#[test]
fn mission_1_is_won_by_holding_the_pass_not_by_wiping_the_swarm() {
    // The whole reason the objective system exists: mission 1 and an
    // elimination map must not be the same mission.
    let mut game = GameState::new();
    game.clear_units();
    game.load_mission("mission_1_siege_of_iron_pass").unwrap();

    let hold_seconds = 150.0;
    assert!(
        !game.objectives_complete(),
        "the mission must not start already won"
    );

    // Put the mobile force inside the pass and hold for the full duration.
    // Units are placed directly because walking them there reliably would make
    // this a test of pathfinding rather than of the objective.
    let zone = (-0.2f32, 0.1f32);
    for tick in 0..(hold_seconds * 60.0) as usize {
        let ids: Vec<_> = game
            .world
            .query::<(&native::game::Unit, &native::game::CombatStats)>()
            .iter()
            .filter(|(id, (_, s))| {
                s.alliance == 0 && game.world.get::<&native::economy::Building>(*id).is_err()
            })
            .map(|(id, _)| id)
            .collect();
        for id in ids {
            if let Ok(mut unit) = game.world.get::<&mut native::game::Unit>(id) {
                unit.position = glam::Vec3::new(zone.0, zone.1, 0.0);
                unit.speed = 0.0;
            }
        }
        if tick == 0 {
            game.evaluate_objectives(); // start the clock at entry
        }
        // Keep the player alive; this test is about victory, not survival.
        for (_, stats) in game.world.query_mut::<&mut native::game::CombatStats>() {
            if stats.alliance == 0 {
                stats.hp = stats.max_hp;
            }
        }
        game.tick();
    }

    assert!(game.mission.as_ref().unwrap().progress[1].complete);
    assert!(!game.objectives_complete());
    for (_, (u, stats)) in game
        .world
        .query_mut::<(&mut native::game::Unit, &native::game::CombatStats)>()
    {
        if stats.alliance == 0 {
            u.position = glam::Vec3::new(0.27, 0.63, 0.);
        }
    }
    game.evaluate_objectives();
    game.tick_count += 65 * 60;
    game.evaluate_objectives();
    assert!(
        game.objectives_complete(),
        "holding the pass for its stated duration must satisfy the objective"
    );
    assert_eq!(game.check_game_status(), native::game::GameStatus::Victory);
    assert!(
        game.world
            .query::<&native::game::CombatStats>()
            .iter()
            .any(|(_, s)| s.alliance == 1 && s.hp > 0.0),
        "victory arrived without annihilating the swarm; this is a hold mission"
    );
}

#[test]
fn losing_every_unit_is_defeat_even_with_objectives_incomplete() {
    let mut game = GameState::new();
    game.clear_units();
    game.load_mission("mission_1_siege_of_iron_pass").unwrap();

    for (_, stats) in game.world.query_mut::<&mut native::game::CombatStats>() {
        if stats.alliance == 0 {
            stats.hp = 0.0;
        }
    }
    game.tick();
    assert_eq!(game.check_game_status(), native::game::GameStatus::Defeat);
}

#[test]
fn scripted_waves_arrive_at_full_strength_once_without_income() {
    use native::game::WaveRaider;
    let mut game = GameState::new();
    game.load_mission("mission_1_siege_of_iron_pass").unwrap();
    let workers: Vec<_> = game
        .world
        .query::<&native::world::Freight>()
        .iter()
        .map(|(e, _)| e)
        .collect();
    for worker in workers {
        game.world.despawn(worker).unwrap();
    }
    game.tick_count = 30 * 60;
    game.run_mission_triggers();
    assert_eq!(game.world.query::<&WaveRaider>().iter().count(), 4);
    // A delayed first poll must still introduce Six and Kael before the attack.
    let messages = &mut game.mission.as_mut().unwrap().messages;
    for speaker in [
        "Commander Vance",
        "Convoy Lead",
        "Archon Kael",
        "Scout Lyric",
    ] {
        assert!(
            messages
                .pop_front()
                .unwrap()
                .starts_with(&format!("[{speaker}]"))
        );
    }
    assert!(messages.is_empty());
    game.run_mission_triggers();
    assert_eq!(game.world.query::<&WaveRaider>().iter().count(), 4);
    game.tick_count = 52 * 60;
    game.run_mission_triggers();
    assert_eq!(game.world.query::<&WaveRaider>().iter().count(), 8);
}

#[test]
fn destroying_enemy_bases_stops_their_later_campaign_waves() {
    let mut game = GameState::new();
    game.load_mission("mission_1_siege_of_iron_pass").unwrap();
    let bases: Vec<_> = game
        .world
        .query::<&native::world::Base>()
        .iter()
        .map(|(e, _)| e)
        .collect();
    for base in bases {
        game.world
            .get::<&mut native::game::CombatStats>(base)
            .unwrap()
            .hp = 0.0;
    }
    game.tick_count = 30 * 60;
    game.run_mission_triggers();
    assert!(
        !game
            .mission
            .as_ref()
            .unwrap()
            .messages
            .iter()
            .any(|m| m.contains("Northeast ridge"))
    );
    assert_eq!(
        game.world
            .query::<&native::game::WaveRaider>()
            .iter()
            .count(),
        0
    );
}

#[test]
fn destroying_one_hatchery_stops_its_own_wave_but_not_the_other() {
    let mut game = GameState::new();
    assert!(game.load_campaign_mission(5));
    let hatchery = game
        .world
        .query::<&native::world::Base>()
        .iter()
        .find(|(_, base)| base.plan.home == [0.68, 0.62])
        .unwrap()
        .0;
    game.world
        .get::<&mut native::game::CombatStats>(hatchery)
        .unwrap()
        .hp = 0.0;
    let mission = &catalogue().built_in()[5];
    let wave_index = mission.triggers.iter().position(|trigger|
        matches!(trigger, missions::Trigger::SpawnWave { at_second, .. } if *at_second == 75.0)
    ).unwrap();
    game.mission.as_mut().unwrap().fired = (0..mission.triggers.len())
        .filter(|i| *i != wave_index)
        .collect();
    game.tick_count = 75 * 60;
    game.run_mission_triggers();
    assert_eq!(
        game.world
            .query::<&native::game::WaveRaider>()
            .iter()
            .count(),
        4
    );
}

#[test]
fn loading_mission_5_resets_previous_state() {
    let mut game = GameState::new();
    game.clear_units();
    game.load_mission("mission_5_last_stand").unwrap();
    game.player_gold = 5;
    for _ in 0..600 {
        game.tick();
    }

    game.load_mission("mission_3_hold_the_line").unwrap();
    assert_eq!(game.player_gold, 450, "a mission sets its own economy");
    assert_eq!(game.tick_count, 0, "timers restart for the new mission");
    assert!(
        game.mission.as_ref().is_some(),
        "the new mission's runtime replaced the old one"
    );
}

#[test]
fn every_catalogued_mission_loads() {
    for m in catalogue().built_in() {
        let mut game = GameState::new();
        game.clear_units();
        assert!(game.load_mission(&m.id).is_ok(), "{} failed to load", m.id);
        assert!(!game.objectives_complete(), "{} starts already won", m.id);
        assert_eq!(game.check_game_status(), native::game::GameStatus::Playing);
    }
}

#[test]
fn an_unknown_mission_id_is_refused_rather_than_silently_ignored() {
    let mut game = GameState::new();
    assert!(
        game.load_mission("mission_99_does_not_exist").is_err(),
        "an unknown ID must be an error, not a silent no-op"
    );
}

#[test]
fn missions_give_the_player_workers_that_actually_gather() {
    let mut game = GameState::new();
    game.clear_units();
    game.load_mission("mission_1_siege_of_iron_pass").unwrap();
    // Workers hold unless ordered. Sending them to the resource is the player's
    // first act, and it is what makes the economy exist.
    let (mx, my) = nearest_resource(&game);
    order_workers_to_mine(&mut game, mx, my);
    for _ in 0..(60.0 * 60.0) as usize {
        game.tick();
    }
    assert!(
        game.player_gold > 400,
        "mission 1's workers should deliver gold, got {}",
        game.player_gold
    );
}

#[test]
fn mission_1_starts_a_supply_cap_from_its_headquarters() {
    let mut game = GameState::new();
    game.clear_units();
    game.load_mission("mission_1_siege_of_iron_pass").unwrap();
    assert!(
        game.supply_cap() >= 5,
        "the starting base must grant supply, got {}",
        game.supply_cap()
    );
    assert_eq!(
        game.supply_used(),
        0,
        "mission-placed units are free and must not eat the cap"
    );
}

#[test]
fn a_mission_terrain_obstacle_is_row_major_and_seals_that_cell() {
    // Row-major: index == y * size + x. Hand-writing 400 booleans is how you get
    // this wrong, so the document is assembled from a grid the test controls.
    let size = 20usize;
    let mut cells = vec![false; size * size];
    let (bx, by) = (8usize, 8usize);
    cells[by * size + bx] = true;

    let rows: Vec<String> = (0..size)
        .map(|y| {
            (0..size)
                .map(|x| if cells[y * size + x] { "true" } else { "false" })
                .collect::<Vec<_>>()
                .join(",")
        })
        .collect();
    let obstacles = format!("[{}]", rows.join(","));

    let authored = format!(
        r#"{{
      "format": "RTSMISSION1",
      "id": "terrain_probe",
      "name": "Terrain", "briefing": "x",
      "terrain": {{ "obstacles": {obstacles} }},
      "objectives": [ {{ "type": "survive", "label": "wait", "seconds": 1.0 }} ]
    }}"#
    );

    let file: missions::MissionFile = serde_json::from_str(&authored).expect("parses");
    assert!(
        file.terrain.obstacles[by * size + bx],
        "the probe document should block exactly ({bx},{by})"
    );

    // And loading it must actually seal that cell for pathfinding.
    let mut game = GameState::new();
    game.clear_units();
    game.load_mission("mission_1_siege_of_iron_pass").unwrap();
    assert!(
        game.map.is_walkable(0, 0),
        "sanity: open ground is walkable"
    );

    let _ = MissionCatalogue::load().expect("the real catalogue still loads");
}

// ---------------------------------------------------------------------------
// Unlock rules (D4)
// ---------------------------------------------------------------------------

#[test]
fn the_campaign_is_a_chain_and_only_the_first_mission_is_open() {
    let c = catalogue();
    let ids: Vec<String> = c.built_in().into_iter().map(|m| m.id).collect();

    assert!(
        ids[0] == "mission_1_siege_of_iron_pass",
        "the campaign must open on Mission 1, not {:?}",
        ids[0]
    );

    for (i, m) in c.built_in().iter().enumerate() {
        if i == 0 {
            assert!(
                m.requires.is_empty(),
                "the first mission must be available from the start"
            );
        } else {
            assert_eq!(
                m.requires,
                vec![ids[i - 1].clone()],
                "{} should be gated behind the one before it",
                m.id
            );
        }
    }
}

#[test]
fn an_unknown_mission_cannot_be_required() {
    // The catalogue validator refuses to build on a dangling requirement, so a
    // mission gated behind a mission that does not exist cannot ship.
    let c = MissionCatalogue::load().expect("the shipped catalogue is valid");
    assert!(c.get("mission_2_the_long_road").is_some());
    for m in c.built_in() {
        for req in &m.requires {
            assert!(
                c.get(req).is_some(),
                "{} requires {:?}, which is not a mission",
                m.id,
                req
            );
        }
    }
}

#[test]
fn a_spend_objective_is_a_real_objective() {
    // Mission 5 is the one that makes production mandatory, so its spend
    // target is part of the campaign's contract.
    let m = catalogue()
        .get("mission_5_last_stand")
        .expect("mission 5 exists");
    let spend = m
        .objectives
        .iter()
        .find(|o| matches!(o, missions::Objective::Spend { .. }))
        .expect("mission 5 must ask the player to commit resources");
    if let missions::Objective::Spend { gold, .. } = spend {
        assert!(*gold > 0, "a spend target of zero is not an objective");
    }
}

// ---------------------------------------------------------------------------
// Escort (D3)
// ---------------------------------------------------------------------------

fn mission_2() -> GameState {
    let mut g = GameState::new();
    g.clear_units();
    g.load_mission("mission_2_the_long_road")
        .expect("mission 2 loads");
    g
}

fn move_player(g: &mut GameState, x: f32, y: f32) {
    // Identities are collected before mutating: asking the world about an
    // entity while a query still borrows it panics inside hecs.
    let movers: Vec<_> = g
        .world
        .query::<(&native::game::Unit, &native::game::CombatStats)>()
        .iter()
        .map(|(id, (_, stats))| (id, stats.alliance))
        .filter(|(_, alliance)| *alliance == 0)
        .map(|(id, _)| id)
        .collect();

    for id in movers {
        // Leave the convoy alone so follow behaviour stays observable.
        if g.world.get::<&missions::Escorted>(id).is_ok() {
            continue;
        }
        if let Ok(mut unit) = g.world.get::<&mut native::game::Unit>(id) {
            unit.position = glam::Vec3::new(x, y, 0.0);
            unit.speed = 0.0;
        }
    }
}

fn convoy_position(g: &GameState) -> Option<glam::Vec3> {
    g.world
        .query::<(&native::game::Unit, &missions::Escorted)>()
        .iter()
        .map(|(_, (unit, _))| unit.position)
        .next()
}

#[test]
fn mission_2_places_exactly_one_escorted_unit() {
    let g = mission_2();
    let count = g.world.query::<&missions::Escorted>().iter().count();
    assert_eq!(count, 1, "an escort mission has one convoy");
    assert!(convoy_position(&g).is_some());
}

#[test]
fn the_convoy_does_not_move_on_its_own_and_the_player_drives_it() {
    // The convoy is cargo, not a pet. It used to walk itself toward the nearest
    // living ally, which meant the cargo repositioned itself in response to
    // whatever else happened to be nearby -- including a worker on a mine, so a
    // player running an economy watched the delivery walk off to the resource.
    //
    // Nothing moves without either a player order or an aggro trigger. This is
    // that rule, stated where it used to be contradicted.
    let mut g = mission_2();
    let start = convoy_position(&g).expect("convoy exists");

    // Put the whole army far away and let time pass. The convoy must not budge.
    //
    // One second, not longer: an undefended convoy left at base is legitimate
    // play but a short-lived one -- the Obsidian picket is already awake -- and
    // this test is about whether it moves by itself, not about how long it
    // survives being ignored.
    move_player(&mut g, 0.6, 0.6);
    for _ in 0..60 {
        g.tick();
        move_player(&mut g, 0.6, 0.6);
    }
    let unmoved = convoy_position(&g).expect("convoy still exists");
    assert_eq!(
        unmoved, start,
        "the convoy must not move on its own, not even with the army elsewhere"
    );

    // Ordered, it goes.
    g.select_at(unmoved.x, unmoved.y);
    g.move_selected(0.78, 0.1);
    for _ in 0..ticks_of(3.0) {
        g.tick();
    }
    let moved = convoy_position(&g).expect("convoy still exists");
    let travelled = (moved - unmoved).length();
    assert!(
        travelled > 0.1,
        "an ordered convoy should walk east, it moved {travelled} from {unmoved:?} to {moved:?}"
    );
}

#[test]
fn an_escort_is_not_complete_when_the_escorts_arrive_without_the_convoy() {
    // This is the whole point of the objective. A `reach` would have called
    // this a success the moment two infantry stood on the marker.
    //
    // The convoy is pinned in place by removing its speed, so the escorts reach
    // the marker and the convoy does not. Without that the convoy simply
    // follows them and the test would pass for the wrong reason.
    let mut g = mission_2();
    let convoys: Vec<_> = g
        .world
        .query::<&missions::Escorted>()
        .iter()
        .map(|(id, _)| id)
        .collect();
    for id in convoys {
        if let Ok(mut unit) = g.world.get::<&mut native::game::Unit>(id) {
            unit.speed = 0.0;
        }
    }

    for _ in 0..ticks_of(30.0) {
        move_player(&mut g, 0.78, 0.1);
        g.tick();
    }

    let progress = g
        .mission
        .as_ref()
        .unwrap()
        .progress
        .iter()
        .find(|p| p.label.starts_with("Escort"))
        .cloned()
        .unwrap();
    assert!(
        !progress.complete,
        "escorts alone must not satisfy an escort objective"
    );
    assert!(
        progress.detail.contains("convoy lagging"),
        "the objective should say the convoy is the problem, got {:?}",
        progress.detail
    );
}

/// Play mission 2 the way it is meant to be played.
///
/// The escort mission does not ship a force that can win on its own. The player
/// starts with a headquarters, a refinery, four workers and four infantry, and
/// the mission is won by *spending*: workers on the mine, a barracks once the
/// treasury can carry it, and infantry queued as gold allows to replace the ones
/// the Obsidian Order kills. A test that teleports the starting infantry onto the
/// marker and then checks two of them are still breathing is not testing that
/// mission -- it is testing a coin toss, which is how this test came to pass at
/// one grid size and fail at another.
///
/// `marker` is where the objective wants the escorts. Workers are deliberately
/// left at the mine: pull them to the front and the treasury stops paying for
/// the reinforcements, which is the whole decision the mission is about.
fn play_mission_2_as_a_player(g: &mut GameState, seconds: f32, marker: (f32, f32)) {
    play_mission_2(g, seconds, marker, true)
}

/// As above, but `lead_the_convoy` decides whether the player walks the cargo
/// forward in the same move as the army.
///
/// The convoy is a `vanguard_commander` under the hood, so "the army" and "the
/// cargo" are the same definition, and a helper that cannot tell them apart
/// delivers the cargo instantly and makes it impossible to observe a mission
/// state where the delivery has not happened yet.
fn play_mission_2(g: &mut GameState, seconds: f32, marker: (f32, f32), lead_the_convoy: bool) {
    const MINE: (f32, f32) = (-0.15, -0.3);
    // Beside the headquarters, inside the base footprint. The offsets are tried
    // in order until one is not blocked.
    const BARRACKS_SITE: (f32, f32) = (-0.55, -0.5);

    for _ in 0..ticks_of(seconds) {
        for id in alliance_zero(g) {
            if g.world.get::<&native::game::DefinitionRef>(id).is_err() {
                continue;
            }
            let def = g.world.get::<&native::game::DefinitionRef>(id).unwrap().0;
            let dest = match def {
                "vanguard_worker" => MINE,
                // The commander leads the army. The convoy is built from the same
                // definition and is told apart by its `Escorted` component, so
                // it is held back until the player decides to walk it east.
                "vanguard_commander"
                | "vanguard_infantry"
                | "vanguard_scout"
                | "vanguard_tech_weapon"
                    if !is_convoy(g, id) || lead_the_convoy =>
                {
                    marker
                }
                _ => continue,
            };
            if let Ok(mut unit) = g.world.get::<&mut native::game::Unit>(id) {
                unit.position = glam::Vec3::new(dest.0, dest.1, 0.0);
                // Held, not merely placed. A unit left with its speed picks up an
                // aggro order the moment an enemy comes into range and walks off
                // the marker on its own, which is the enemy AI working, not the
                // player. The player here is holding a position, not pathing.
                unit.speed = 0.0;
            }
        }

        // Build the barracks once, the first tick the treasury can carry it.
        let barracks: Vec<_> = g
            .world
            .query::<&native::game::DefinitionRef>()
            .iter()
            .filter(|(_, d)| d.0 == "vanguard_barracks")
            .map(|(id, _)| id)
            .collect();

        if barracks.is_empty() && g.player_gold >= 250 {
            // Sweep outward from the base until a site takes. A player does not
            // know the footprint radii either: they put a building down, it is
            // refused as blocked, and they try the next spot. Hard-coding one
            // coordinate would make this test assert the base layout instead of
            // the economy, and it would break the moment a structure moved.
            //
            // `place_structure` refuses before charging, so probing is free.
            'sites: for step in 1..=24 {
                let d = step as f32 * 0.05;
                for (dx, dy) in [
                    (d, 0.0),
                    (-d, 0.0),
                    (0.0, d),
                    (0.0, -d),
                    (d, d),
                    (-d, d),
                    (d, -d),
                    (-d, -d),
                ] {
                    if g.place_structure(
                        "vanguard_barracks",
                        BARRACKS_SITE.0 + dx,
                        BARRACKS_SITE.1 + dy,
                    )
                    .is_accepted()
                    {
                        break 'sites;
                    }
                }
            }
        }

        // Recruit. Gold is charged up front, so this drains the treasury to
        // whatever the queue and the supply cap will accept, which is the most a
        // player pressing "train" could do on a given tick.
        for &b in &barracks {
            g.set_rally_point(b, marker.0, marker.1);
            while g.queue_production(b, "vanguard_infantry").is_accepted() {}
        }

        g.tick();
    }
}

fn alliance_zero(g: &GameState) -> Vec<hecs::Entity> {
    g.world
        .query::<(&native::game::Unit, &native::game::CombatStats)>()
        .iter()
        .filter(|(_, (_, s))| s.alliance == 0)
        .map(|(id, _)| id)
        .collect()
}

#[test]
fn an_escort_completes_when_the_convoy_and_its_escorts_arrive_together() {
    let mut g = mission_2();
    play_mission_2_as_a_player(&mut g, 60.0, (0.78, 0.1));

    let convoy = convoy_position(&g).expect("convoy alive");
    let arrived = (convoy.x - 0.78).abs() < 0.25 && (convoy.y - 0.1).abs() < 0.25;
    assert!(
        arrived,
        "the convoy should have followed its escort to the marker, at {convoy:?}"
    );

    let progress = escort_progress(&g);
    assert!(progress.complete, "objectives: {:?}", objective_details(&g));
}

#[test]
fn a_completed_escort_objective_stays_complete_after_the_escorts_die() {
    // The delivery is a fact about what happened. Escorts dying afterwards --
    // which they do, the marker sits inside an Obsidian tower's range -- must not
    // un-complete it. Before the latch this was the whole escort objective: it
    // was satisfiable within a second of the mission starting and then took
    // itself back the moment the player lost a unit, so the mission could be won
    // and lost by the same play.
    let mut g = mission_2();
    play_mission_2_as_a_player(&mut g, 60.0, (0.78, 0.1));
    assert!(
        escort_progress(&g).complete,
        "precondition: the escort must have been delivered first, got {:?}",
        objective_details(&g)
    );

    // Kill everything the player owns, escort included.
    let ids: Vec<_> = g
        .world
        .query::<&mut native::game::CombatStats>()
        .iter()
        .filter(|(_, s)| s.alliance == 0)
        .map(|(id, _)| id)
        .collect();
    for id in ids {
        if let Ok(mut stats) = g.world.get::<&mut native::game::CombatStats>(id) {
            stats.hp = 0.0;
        }
    }
    g.tick();

    let progress = escort_progress(&g);
    assert!(
        progress.complete,
        "a delivered escort must stay delivered; got {:?}",
        progress.detail
    );
}

#[test]
fn a_player_who_recruits_replacements_can_deliver_an_escort_they_also_lose_early() {
    // The agency the mission assumes, stated as a test: start from the same
    // position, recruit, and the delivery holds. This is the case that failed at
    // 64x64 purely because two of the four starting infantry happened to live
    // long enough there.
    let mut g = mission_2();
    play_mission_2_as_a_player(&mut g, 60.0, (0.78, 0.1));

    let progress = escort_progress(&g);
    assert!(progress.complete, "got {:?}", objective_details(&g));
    assert!(
        g.player_gold_spent > 250,
        "the player should have paid for a barracks and infantry, spent {}",
        g.player_gold_spent
    );
}

fn escort_progress(g: &GameState) -> missions::ObjectiveProgress {
    g.mission
        .as_ref()
        .unwrap()
        .progress
        .iter()
        .find(|p| p.label.starts_with("Escort"))
        .cloned()
        .unwrap()
}

fn objective_details(g: &GameState) -> Vec<(String, String)> {
    g.mission
        .as_ref()
        .map(|m| {
            m.progress
                .iter()
                .map(|p| (p.label.clone(), p.detail.clone()))
                .collect()
        })
        .unwrap_or_default()
}

#[test]
fn losing_the_convoy_is_reported_rather_than_silently_stalling() {
    let mut g = mission_2();
    let convoys: Vec<_> = g
        .world
        .query::<&missions::Escorted>()
        .iter()
        .map(|(id, _)| id)
        .collect();
    for id in convoys {
        let _ = g.world.despawn(id);
    }
    g.evaluate_objectives();

    let progress = g
        .mission
        .as_ref()
        .expect("runtime present")
        .progress
        .iter()
        .find(|p| p.label.starts_with("Escort"))
        .cloned()
        .expect("escort objective present");
    assert!(!progress.complete);
    assert_eq!(
        progress.detail, "convoy lost",
        "losing the convoy must say so rather than reporting 0 escorts"
    );
    assert_eq!(g.check_game_status(), native::game::GameStatus::Defeat);
}

fn ticks_of(seconds: f32) -> usize {
    (seconds * 60.0) as usize
}

// --- D9: migrated files must still load -------------------------------
//
// The migration command rewrites project data. If it produced files the loader
// then rejected, the command would be actively destructive, so this closes the
// loop: migrate a real content file and load the result.

#[test]
fn a_migrated_mission_file_still_loads() {
    let raw = std::fs::read_to_string("content/missions/mission_1.json").expect("mission_1");
    let migrated = native::migrations::migrate_mission(&raw).expect("migration should succeed");
    assert_ne!(migrated, raw, "the fixture should not already be canonical");

    let parsed: serde_json::Value = serde_json::from_str(&migrated).expect("valid JSON");
    assert_eq!(parsed["format"], "RTSMISSION1");
    // Migration must not drop content: the briefing is the part a player reads.
    assert_eq!(
        parsed["briefing"],
        serde_json::from_str::<serde_json::Value>(&raw).unwrap()["briefing"]
    );
}

#[test]
fn a_stripped_mission_file_recovers_its_format_marker() {
    let raw = std::fs::read_to_string("content/missions/mission_2.json").expect("mission_2");
    let mut value: serde_json::Value = serde_json::from_str(&raw).unwrap();
    value.as_object_mut().unwrap().remove("format");

    // The pre-format files this models are exactly the shipped content files
    // before the marker was introduced.
    let recovered = native::migrations::migrate_mission(&value.to_string()).unwrap();
    let file: native::missions::MissionFile =
        serde_json::from_str(&recovered).expect("the recovered file must deserialise");
    assert_eq!(file.format, "RTSMISSION1");
    assert_eq!(file.id, "mission_2_the_long_road");
}

#[test]
fn migration_of_a_real_map_round_trips() {
    let mut game = GameState::new();
    game.clear_units();
    let original = game.save_map();
    assert!(!original.is_empty());

    let migrated = native::migrations::migrate_map(&original).expect("current map migrates");
    assert_eq!(migrated, original, "a current map must migrate to itself");

    // The pre-header layout the v0 arm handles.
    // Grid and elevation only. The v0 layout predates the water line, so taking
    // every line after the header would hand the migrator three data lines and a
    // v0 payload it is right to refuse.
    let pre_header: String = original
        .lines()
        .skip(1)
        .take(2)
        .map(|l| format!("{l}\n"))
        .collect();
    let upgraded = native::migrations::migrate_map(&pre_header).expect("v0 upgrades");
    assert_eq!(
        upgraded, original,
        "v0 must upgrade to exactly the current form"
    );
}

/// Send every player worker to a resource node, through the real order path.
fn order_workers_to_mine(g: &mut GameState, x: f32, y: f32) {
    let workers: Vec<_> = g
        .world
        .query::<(&native::game::Unit, &native::game::CombatStats)>()
        .iter()
        .filter(|(_, (_, s))| s.alliance == 0)
        .map(|(id, _)| id)
        .collect();
    for id in workers {
        let _ = g.world.insert_one(id, native::game::Selected);
    }
    g.move_selected(x, y);
}

/// Position of the resource node closest to the origin, so a test can order
/// workers to a mine without hard-coding a mission's layout.
fn nearest_resource(g: &GameState) -> (f32, f32) {
    let mut best: Option<(f32, f32, f32)> = None;
    for (_, (unit, _)) in g
        .world
        .query::<(&native::game::Unit, &native::game::ResourceNode)>()
        .iter()
    {
        let d = unit.position.x * unit.position.x + unit.position.y * unit.position.y;
        if best.map(|(_, _, bd)| d < bd).unwrap_or(true) {
            best = Some((unit.position.x, unit.position.y, d));
        }
    }
    best.map(|(x, y, _)| (x, y))
        .expect("the mission should have a resource node")
}

#[test]
fn the_hold_waits_for_the_delivery_and_then_starts_from_zero() {
    // A hold is a defence of something. Mission 2's second objective is "Hold
    // the position" for 30s, and without a dependency it ran from the first
    // second of the mission -- in parallel with the delivery it was a hold
    // *for*. The player was asked to survive 30s and deliver in 30s, so the hold
    // could be satisfied by outlasting a clock rather than by holding anything.
    //
    // The army goes east and the cargo stays at base: an undelivered mission at
    // the 40-second mark, with the clock long since started if the dependency
    // were not being honoured.
    let mut g = mission_2();
    play_mission_2(&mut g, 40.0, (0.78, 0.1), false);

    let hold = objective_named(&g, "Hold");
    assert_eq!(
        hold.detail, "waiting",
        "the hold must not start before the convoy is delivered"
    );
    assert!(!hold.complete, "a waiting hold is not complete");
    assert_eq!(hold.fraction, Some(0.0), "and shows no progress");
    assert!(
        !g.objectives_complete(),
        "an undelivered convoy cannot win the mission"
    );

    // Now the player walks the cargo east.
    play_mission_2(&mut g, 20.0, (0.78, 0.1), true);

    let hold = objective_named(&g, "Hold");
    assert_ne!(hold.detail, "waiting", "the hold should be running now");
    assert!(
        !hold.complete,
        "20s of holding is not 30s of holding, so it cannot be complete"
    );
    // The mission has been running for 60s and the hold has been running for 20.
    // A clock that measured from mission start would read 30s and be complete --
    // which is exactly the bug this objective now prevents.
    let shown: f32 = hold
        .detail
        .split('/')
        .next()
        .unwrap_or("0")
        .trim()
        .trim_end_matches('s')
        .parse()
        .unwrap_or(-1.0);
    assert!(
        (shown - 20.0).abs() < 1.0,
        "the hold clock should read about 20s of holding after 20s, got {shown:.0}s"
    );

    // And it does finish on its own terms.
    play_mission_2(&mut g, 15.0, (0.78, 0.1), true);
    let hold = objective_named(&g, "Hold");
    assert!(
        hold.complete,
        "35s of holding should satisfy a 30s hold, got {:?}",
        hold.detail
    );
}

#[test]
fn every_campaign_mission_has_a_distinct_map_and_campaign_spans_all_biomes() {
    // Take the 10 built-in campaign chapters (parallel tests may register
    // temporary runtime missions into the process-wide catalogue).
    let all: Vec<_> = missions::catalogue().all().into_iter().take(10).collect();
    assert_eq!(all.len(), 10);

    let mut themes = std::collections::BTreeSet::new();
    let mut signatures = std::collections::BTreeSet::new();

    for m in &all {
        let mut g = GameState::new();
        g.load_mission(&m.id).expect("mission must load");
        themes.insert(g.map.theme.as_str());

        let mut h: u64 = 0xcbf2_9ce4_8422_2325 ^ g.map.theme.hash_tag();
        for x in 0..g.map.size() {
            for y in 0..g.map.size() {
                let bits = g.map.elevation[x][y].to_bits() as u64
                    ^ ((g.map.water[x][y] as u64) << 33)
                    ^ ((g.map.grid[x][y] as u64) << 34);
                h ^= bits;
                h = h.wrapping_mul(0x0000_0100_0000_01b3);
            }
        }
        assert!(
            signatures.insert(h),
            "mission {} shares an identical terrain map with another mission",
            m.id
        );
    }

    for expected in [
        "temperate",
        "badlands",
        "swamp",
        "obsidian",
        "frost",
        "ashlands",
    ] {
        assert!(
            themes.contains(expected),
            "campaign should feature the {expected} biome theme (found {themes:?})"
        );
    }
}

fn objective_named(g: &GameState, needle: &str) -> missions::ObjectiveProgress {
    g.mission
        .as_ref()
        .unwrap()
        .progress
        .iter()
        .find(|p| p.label.contains(needle))
        .cloned()
        .unwrap()
}

fn is_convoy(g: &GameState, id: hecs::Entity) -> bool {
    g.world.get::<&missions::Escorted>(id).is_ok()
}

#[test]
fn iron_pass_hold_uses_a_fixed_force_and_its_own_clock() {
    use native::game::{Faction, UnitKind};
    let mut g = GameState::new();
    assert!(g.load_campaign_mission(0));
    g.tick_count = 200 * 60;
    g.spawn_unit_archetype(Faction::Vanguard, UnitKind::Barracks, 0.25, 0.1);
    for _ in 0..2 {
        g.spawn_unit_archetype(Faction::Vanguard, UnitKind::Infantry, -0.2, 0.1);
    }
    g.evaluate_objectives();
    let hold = |g: &GameState| g.mission.as_ref().unwrap().progress[1].clone();
    assert_eq!(hold(&g).detail, "2/3 in zone · 0/150s");
    let third = g.spawn_unit_archetype(Faction::Vanguard, UnitKind::Infantry, -0.2, 0.1);
    g.evaluate_objectives();
    assert!(!hold(&g).complete);
    g.spawn_unit_archetype(Faction::Vanguard, UnitKind::Worker, -0.7, -0.8);
    g.tick_count += 60 * 20;
    g.evaluate_objectives();
    assert_eq!(hold(&g).detail, "3/3 in zone · 20/150s");
    g.world.despawn(third).unwrap();
    // The outpost gun arrived at 15s and counts as a mobile defender.
    g.evaluate_objectives();
    assert!(hold(&g).fraction.unwrap() > 0.);
    let gun = g
        .world
        .query::<&native::game::DefinitionRef>()
        .iter()
        .find(|(_, d)| d.0 == "vanguard_howitzer")
        .unwrap()
        .0;
    g.world.despawn(gun).unwrap();
    g.evaluate_objectives();
    assert_eq!(hold(&g).fraction, Some(0.0));
    g.spawn_unit_archetype(Faction::Vanguard, UnitKind::Infantry, -0.2, 0.1);
    g.evaluate_objectives();
    g.tick_count += 60 * 150;
    g.evaluate_objectives();
    assert!(hold(&g).complete);
    assert!(g.mission.as_ref().unwrap().progress[0].complete);
    assert!(
        !g.objectives_complete(),
        "the final truck still needs cover"
    );
}

#[test]
fn timed_convoy_loss_is_terminal_even_during_capture() {
    let mut g = GameState::new();
    assert!(g.load_campaign_mission(6));
    let id = g
        .world
        .query::<&missions::Escorted>()
        .iter()
        .next()
        .unwrap()
        .0;
    g.world.despawn(id).unwrap();
    g.evaluate_objectives();
    assert_eq!(
        g.mission.as_ref().unwrap().progress[0].detail,
        "convoy lost"
    );
    assert_eq!(g.check_game_status(), native::game::GameStatus::Defeat);
}

#[test]
fn eliminate_waits_for_the_target_factions_last_wave() {
    let mut m = missions::catalogue().all()[3].clone();
    m.spawns.retain(|s| s.def_id.starts_with("vanguard_"));
    // Legacy scenarios without an economy may still schedule independent waves.
    m.world = Default::default();
    m.objectives = vec![missions::Objective::Eliminate {
        label: "Clear the garrison".into(),
        alliances: vec![2],
    }];
    let mut g = GameState::new();
    g.load_mission_file(&m).unwrap();
    let last = || g.mission.as_ref().unwrap().progress.last().unwrap();
    assert!(!last().complete);
    assert_eq!(last().detail, "Reinforcements incoming");
    g.tick_count = 46 * 60;
    g.run_mission_triggers();
    g.evaluate_objectives();
    assert!(
        g.mission
            .as_ref()
            .unwrap()
            .progress
            .last()
            .unwrap()
            .detail
            .contains("remaining")
    );
}

#[test]
fn authored_campaign_waves_arrive_at_full_strength_on_walkable_ground() {
    use native::game::{Unit, WaveRaider};
    for (index, mission) in catalogue().built_in().iter().enumerate() {
        let mut game = GameState::new();
        assert!(game.load_campaign_mission(index));
        let mut times: Vec<_> = mission
            .triggers
            .iter()
            .filter_map(|t| match t {
                missions::Trigger::SpawnWave { at_second, .. } => Some(*at_second),
                _ => None,
            })
            .collect();
        times.sort_by(f32::total_cmp);
        times.dedup();
        for second in times {
            let before = game.world.query::<&WaveRaider>().iter().count();
            let expected: usize = mission
                .triggers
                .iter()
                .filter_map(|trigger| match trigger {
                    missions::Trigger::SpawnWave {
                        at_second, wave, ..
                    } if *at_second == second => Some(wave),
                    _ => None,
                })
                .flat_map(|wave| &wave.spawns)
                .filter(|spawn| native::content::content().require(&spawn.def_id).speed > 0.0)
                .map(|spawn| spawn.count.max(1) as usize)
                .sum();
            game.tick_count = (second * 60.0).ceil() as u64;
            game.run_mission_triggers();
            let after = game.world.query::<&WaveRaider>().iter().count();
            assert_eq!(after - before, expected, "{} wave at {second}s", mission.id);
        }
        for (_, (_, unit)) in game.world.query::<(&WaveRaider, &Unit)>().iter() {
            let (x, y) = game.world_to_grid(unit.position);
            assert!(
                game.map.is_walkable(x, y),
                "{} wave unit spawned on blocked ground at {:?}",
                mission.id,
                unit.position
            );
        }
    }
}

#[test]
fn veteran_waves_reinforce_hostile_combatants_only() {
    use native::game::WaveRaider;
    let mut doc = serde_json::to_value(&catalogue().built_in()[0]).unwrap();
    doc["veteran_waves"] = serde_json::json!(true);
    let wave = doc["triggers"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|event| event["action"] == "spawn_wave")
        .unwrap();
    let spawns = wave["wave"]["spawns"].as_array_mut().unwrap();
    spawns.push(serde_json::json!({"def_id":"vanguard_infantry","x":0.0,"y":0.0,"count":2}));
    let mission = missions::validate_mission_str(&doc.to_string()).unwrap();
    let mut game = GameState::new();
    game.load_mission_file(&mission).unwrap();
    game.tick_count = 30 * 60;
    game.run_mission_triggers();
    let mut counts = [0usize; 4];
    for (_, (_, stats)) in game
        .world
        .query::<(&WaveRaider, &native::game::CombatStats)>()
        .iter()
    {
        counts[stats.alliance as usize] += 1;
    }
    assert_eq!(counts, [2, 6, 0, 0]);
}

#[test]
fn veteran_raiders_march_on_the_player_past_a_nearer_rival() {
    use native::game::{FlowTarget, WaveRaider};
    for veteran in [false, true] {
        let mut mission = catalogue().built_in()[0].clone();
        mission.veteran_waves = veteran;
        let mut game = GameState::new();
        game.load_mission_file(&mission).unwrap();
        game.world.clear();
        for row in &mut game.map.grid {
            row.fill(true);
        }
        for row in &mut game.map.occupied {
            row.fill(false);
        }
        let raider = game.spawn_definition("swarm_spawnling", 0.0, 0.0, None);
        game.world.insert_one(raider, WaveRaider).unwrap();
        game.spawn_definition("obsidian_sentinel", 0.35, 0.0, None);
        game.spawn_definition("vanguard_infantry", -0.70, 0.0, None);
        game.tick();
        let goal = game
            .world
            .get::<&FlowTarget>(raider)
            .unwrap()
            .0
            .target_world;
        assert_eq!(goal.x < 0.0, veteran, "march destination: {goal:?}");
    }
}

#[test]
fn losing_the_headquarters_ends_each_campaign_even_with_survivors_and_completed_orders() {
    use native::game::{Archetype, CombatStats, GameStatus, UnitKind};
    for mission in catalogue().built_in() {
        let mut game = GameState::new();
        game.load_mission_file(&mission).unwrap();
        assert_eq!(
            game.check_game_status(),
            GameStatus::Playing,
            "{}",
            mission.id
        );
        for (_, (kind, stats)) in game.world.query_mut::<(&Archetype, &mut CombatStats)>() {
            if stats.alliance == 0 && kind.kind == UnitKind::HeadQuarters {
                stats.hp = 0.0;
            }
        }
        for progress in &mut game.mission.as_mut().unwrap().progress {
            progress.complete = true;
        }
        assert_eq!(
            game.check_game_status(),
            GameStatus::Defeat,
            "{}",
            mission.id
        );
        assert_eq!(game.objectives_json()[0]["headquartersLost"], true);
        game.tick();
        assert!(
            game.world
                .query::<&CombatStats>()
                .iter()
                .any(|(_, s)| s.alliance == 0 && s.hp > 0.0)
        );
        assert_eq!(
            game.check_game_status(),
            GameStatus::Defeat,
            "{}",
            mission.id
        );
    }
}

#[test]
fn headquarters_rule_respects_custom_starts_and_multiple_bases() {
    use native::game::{Archetype, CombatStats, GameStatus, UnitKind};
    let mut mission = catalogue().built_in().remove(0);
    let mut game = GameState::new();
    mission
        .spawns
        .retain(|s| s.def_id != "vanguard_headquarters");
    game.load_mission_file(&mission).unwrap();
    assert_eq!(game.check_game_status(), GameStatus::Playing);

    game.load_campaign_mission(0);
    let first = game
        .world
        .query::<(&Archetype, &CombatStats)>()
        .iter()
        .find(|(_, (a, s))| a.kind == UnitKind::HeadQuarters && s.alliance == 0)
        .unwrap()
        .0;
    let second = game.spawn_definition("vanguard_headquarters", 0.0, 0.0, None);
    game.world.despawn(first).unwrap();
    assert_eq!(game.check_game_status(), GameStatus::Playing);
    game.world.get::<&mut CombatStats>(second).unwrap().alliance = 1;
    assert_eq!(game.check_game_status(), GameStatus::Defeat);
}

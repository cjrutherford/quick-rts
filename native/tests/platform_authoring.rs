//! End-to-end tests for the RTS Designer & Publishing Platform APIs:
//! custom units, production rules, live battlefield -> mission export,
//! `.rtscampaign` (`RTSCAMP1`) validation/install/rollback, and editor selection.

use native::content::{
    FactionId, ProductionRule, Role, UnitDefinition, UnitKindId, content, content_write,
    reset_content_defaults,
};
use native::game::GameState;
use native::meshes::{MeshKind, definition_mesh};
use native::missions::{
    CAMPAIGN_FORMAT, CampaignPackage, MissionExportMeta, Objective, Spawn, Trigger, WaveSpec,
    catalogue, validate,
};

/// Serialises tests that mutate the global content table or campaign catalogue.
static PLATFORM_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn custom_paladin_def() -> UnitDefinition {
    UnitDefinition {
        id: "paladin_captain".to_string(),
        name: "Paladin Captain".to_string(),
        kind: UnitKindId::Commander,
        faction: FactionId::Vanguard,
        role: Role::Hero,
        hp: 260.0,
        armor: 4.0,
        speed: 2.3,
        damage: 25.0,
        attack_range: 0.42,
        attack_cooldown: 0.85,
        sight: 0.75,
        cost_gold: 220,
        cost_aether: 40,
        supply: 3,
        supply_provided: 0,
        build_time: 12.0,
        color: [0.95, 0.82, 0.2],
        radius: 0.06,
        immobile: false,
        max_collectors: None,
        collector_def: None,
        barks: Default::default(),
    }
}

#[test]
fn custom_unit_spawns_maps_to_mesh_and_survives_scene_round_trip() {
    let _guard = PLATFORM_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    reset_content_defaults();

    content_write()
        .upsert_unit(custom_paladin_def())
        .expect("custom unit should register");
    assert_eq!(definition_mesh("paladin_captain"), MeshKind::Commander);

    let mut game = GameState::new();
    game.clear_units();
    game.paint_water(0.2, 0.2, 0.15, true);
    let bits = game
        .spawn_by_def_id("paladin_captain", -0.3, -0.3)
        .expect("custom unit should spawn");
    assert_ne!(bits, 0);

    let scene = game.save_scene();
    let mut restored = GameState::new();
    assert!(
        restored.load_scene(&scene),
        "scene with custom unit must load"
    );

    let count = restored
        .world
        .query::<&native::game::DefinitionRef>()
        .iter()
        .filter(|(_, d)| d.0 == "paladin_captain")
        .count();
    assert_eq!(count, 1, "custom unit def_id must survive scene save/load");
    assert!(
        restored.map_water_row_major().iter().any(|&w| w),
        "painted water must survive scene save/load"
    );

    reset_content_defaults();
}

#[test]
fn editor_selection_picks_enemies_and_resources_while_game_selection_does_not() {
    let _guard = PLATFORM_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    reset_content_defaults();

    let mut game = GameState::new();
    game.clear_units();
    game.spawn_by_def_id("swarm_spawnling", 0.3, 0.3).unwrap();
    game.spawn_by_def_id("gold_mine", -0.4, 0.4).unwrap();

    // Game mode selection stays strictly player-only.
    game.select_at(0.3, 0.3);
    assert_eq!(
        game.world.query::<&native::game::Selected>().iter().count(),
        0
    );

    // Editor mode selection picks enemy and resource entities cleanly.
    game.select_any_at(0.3, 0.3);
    assert_eq!(
        game.world.query::<&native::game::Selected>().iter().count(),
        1
    );

    game.select_any_area(-0.6, 0.0, 0.6, 0.6);
    assert_eq!(
        game.world.query::<&native::game::Selected>().iter().count(),
        2
    );
}

#[test]
fn authored_battlefield_exports_validates_and_playtests_end_to_end() {
    let _guard = PLATFORM_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    reset_content_defaults();
    content_write().upsert_unit(custom_paladin_def()).unwrap();

    let mut game = GameState::new();
    game.clear_units();
    game.player_gold = 650;
    game.player_aether = 120;
    game.paint_elevation(0.0, 0.0, 0.3, 1.2);
    game.paint_water(-0.5, 0.5, 0.15, true);
    game.paint_obstacle(0.0, 0.0, true);
    game.spawn_by_def_id("paladin_captain", -0.4, -0.4).unwrap();
    game.spawn_by_def_id("swarm_spawnling", 0.4, 0.4).unwrap();
    game.spawn_by_def_id("gold_mine", -0.6, -0.4).unwrap();

    let mission = game.export_current_mission(MissionExportMeta {
        world: Default::default(),
        field_scale: 1.5,
        id: "frontier_chapter_1".to_string(),
        name: "Chapter 1: Frontier Stand".to_string(),
        summary: "Hold the ridge against raiders.".to_string(),
        briefing: "Your paladin leads the vanguard.".to_string(),
        debriefing: "The ridge is safe.".to_string(),
        objectives: vec![Objective::Eliminate {
            label: "Clear the raiders".to_string(),
            alliances: vec![1],
        }],
        triggers: vec![
            Trigger::Message {
                at_second: 0.05,
                text: "Paladin deployed.".to_string(),
            },
            Trigger::SpawnWave {
                at_second: 0.1,
                label: "Raider Flank".to_string(),
                wave: WaveSpec {
                    spawns: vec![Spawn {
                        def_id: "swarm_mite".to_string(),
                        x: 0.5,
                        y: 0.5,
                        count: 2,
                        spread: 0.1,
                        alliance: None,
                    }],
                },
            },
        ],
        escort: None,
        requires: vec![],
    });

    validate(&mission).expect("exported mission must validate");
    assert_eq!(mission.player.gold, 650);
    assert_eq!(mission.debriefing, "The ridge is safe.");
    assert_eq!(mission.resources.len(), 1);
    assert_eq!(mission.spawns.len(), 2);

    let mut playtest = GameState::new();
    playtest
        .load_mission_file(&mission)
        .expect("exported mission must load cleanly");
    assert_eq!(playtest.player_gold, 650);
    assert_eq!(playtest.field_scale, 1.5);
    assert!(playtest.map_water_row_major().iter().any(|&w| w));

    // Tick past both the story message trigger and the wave trigger.
    for _ in 0..10 {
        playtest.tick();
    }
    let rt = playtest.mission.as_ref().expect("mission runtime active");
    assert!(rt.fired.contains(&0), "story dialogue trigger should fire");
    assert!(rt.fired.contains(&1), "wave spawn trigger should fire");

    reset_content_defaults();
}

#[test]
fn campaign_package_installs_validates_and_rolls_back_on_error() {
    let _guard = PLATFORM_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    catalogue().clear_custom_campaign();

    let mut game = GameState::new();
    game.clear_units();
    game.spawn_by_def_id("vanguard_infantry", -0.5, -0.5)
        .unwrap();
    game.spawn_by_def_id("swarm_spawnling", 0.5, 0.5).unwrap();

    let m1 = game.export_current_mission(MissionExportMeta {
        world: Default::default(),
        field_scale: 1.0,
        id: "ch1".to_string(),
        name: "Chapter 1".to_string(),
        summary: "First battle".to_string(),
        briefing: "Hold fast.".to_string(),
        debriefing: "The ridge is safe.".to_string(),
        objectives: vec![Objective::Eliminate {
            label: "Defeat swarm".to_string(),
            alliances: vec![1],
        }],
        triggers: vec![],
        escort: None,
        requires: vec![],
    });
    let m2 = game.export_current_mission(MissionExportMeta {
        world: Default::default(),
        field_scale: 1.0,
        id: "ch2".to_string(),
        name: "Chapter 2".to_string(),
        summary: "Second battle".to_string(),
        briefing: "Press forward.".to_string(),
        debriefing: "The ridge is safe.".to_string(),
        objectives: vec![Objective::Survive {
            label: "Survive 30s".to_string(),
            seconds: 30.0,
            after: None,
        }],
        triggers: vec![],
        escort: None,
        requires: vec!["ch1".to_string()],
    });

    let mut rules = content().all_rules().to_vec();
    rules.push(ProductionRule {
        building: "vanguard_barracks".to_string(),
        produces: "paladin_captain".to_string(),
    });

    let pkg = CampaignPackage {
        format: CAMPAIGN_FORMAT.to_string(),
        id: "iron_frontier".to_string(),
        title: "Iron Frontier".to_string(),
        author: "Designer".to_string(),
        version: "1.0.0".to_string(),
        description: "Two-chapter custom campaign.".to_string(),
        units: vec![custom_paladin_def()],
        production: Some(rules),
        missions: vec![m1, m2],
    };

    catalogue()
        .install_campaign_package(pkg)
        .expect("valid campaign package must install");

    assert_eq!(catalogue().all().len(), 2);
    assert!(content().get("paladin_captain").is_some());
    assert!(content().can_produce("vanguard_barracks", "paladin_captain"));
    assert!(
        catalogue()
            .active_campaign_meta_json()
            .contains("Iron Frontier")
    );

    // An invalid package referencing a missing unit must be refused AND roll
    // back content cleanly rather than leaving broken state behind.
    let mut bad_mission = game.export_current_mission(MissionExportMeta {
        world: Default::default(),
        field_scale: 1.0,
        id: "broken".to_string(),
        name: "Broken".to_string(),
        summary: String::new(),
        briefing: String::new(),
        debriefing: "The ridge is safe.".to_string(),
        objectives: vec![Objective::Survive {
            label: "Survive".to_string(),
            seconds: 10.0,
            after: None,
        }],
        triggers: vec![],
        escort: None,
        requires: vec![],
    });
    bad_mission.spawns.push(Spawn {
        def_id: "nonexistent_unit".to_string(),
        x: 0.0,
        y: 0.0,
        count: 1,
        spread: 0.0,
        alliance: None,
    });

    let bad_pkg = CampaignPackage {
        format: CAMPAIGN_FORMAT.to_string(),
        id: "bad_camp".to_string(),
        title: "Bad Campaign".to_string(),
        author: "Tester".to_string(),
        version: "1.0.0".to_string(),
        description: String::new(),
        units: vec![],
        production: None,
        missions: vec![bad_mission],
    };
    let err = catalogue()
        .install_campaign_package(bad_pkg)
        .expect_err("campaign with unknown unit must be rejected");
    assert!(err.to_string().contains("nonexistent_unit"));
    // Active campaign remains intact.
    assert_eq!(catalogue().all().len(), 2);

    // Resetting restores the 10 built-in missions and default content.
    catalogue().clear_custom_campaign();
    assert_eq!(catalogue().all().len(), 10);
    assert!(content().get("paladin_captain").is_none());
}

#[test]
fn every_starter_map_survives_editor_export_and_reload() {
    let _guard = PLATFORM_LOCK.lock().unwrap();
    let mut game = GameState::new();
    for chapter in catalogue().all() {
        game.load_mission_file(&chapter).unwrap();
        let meta: MissionExportMeta =
            serde_json::from_value(serde_json::to_value(&chapter).unwrap()).unwrap();
        let saved = game.export_current_mission(meta);
        validate(&saved).unwrap();
        assert!(!chapter.world.recon.trim().is_empty());
        assert_eq!(saved.world.recon, chapter.world.recon);
        assert_eq!(saved.world.stakes, chapter.world.stakes);
        assert_eq!(saved.world.reactions, chapter.world.reactions);
        let mut reloaded = GameState::new();
        reloaded.load_mission_file(&saved).unwrap();
        assert_eq!(game.map_grid_row_major(), reloaded.map_grid_row_major());
        assert_eq!(
            game.map_elevation_row_major(),
            reloaded.map_elevation_row_major()
        );
        assert_eq!(game.map_water_row_major(), reloaded.map_water_row_major());
        assert_eq!(game.world.len(), reloaded.world.len(), "{}", chapter.id);
    }
}

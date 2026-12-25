use native::{
    game::{DefinitionRef, GameState, Unit},
    missions::{catalogue, validate_mission_str},
};

#[test]
fn rescued_crew_returns_once_and_never_leaks_into_exports() {
    let mut doc = serde_json::to_value(&catalogue().all()[4]).unwrap();
    let mut farm = doc["objectives"][3].take();
    farm["operation"]["veteran_present"] = true.into();
    farm["after"] = serde_json::Value::Null;
    doc["objectives"] = serde_json::json!([farm]);
    let mission = validate_mission_str(&doc.to_string()).unwrap();
    assert!(
        !serde_json::to_string(&mission)
            .unwrap()
            .contains("veteran_present")
    );
    let mut game = GameState::new();
    game.load_mission_file(&mission).unwrap();
    let tanks = |g: &GameState| {
        g.world
            .query::<&DefinitionRef>()
            .iter()
            .filter(|(_, d)| d.0 == "vanguard_tank")
            .count()
    };
    let before = tanks(&game);
    for _ in 0..3 {
        game.spawn_definition("vanguard_infantry", 0.5, 0.57, None);
    }
    game.evaluate_objectives();
    game.tick_count = 80 * 60;
    game.evaluate_objectives();
    game.evaluate_objectives();
    assert!(game.objectives_complete());
    assert_eq!(tanks(&game), before + 2);
    assert!(
        game.mission
            .unwrap()
            .last_message
            .unwrap()
            .contains("Redrock")
    );
}

#[test]
fn bridge_requires_a_worker_and_reopens_the_water_cells() {
    let mut g = GameState::new();
    assert!(g.load_campaign_mission(6));
    let (x, y) = g.world_to_grid(glam::Vec3::new(-0.15, 0., 0.));
    assert!(!g.map.is_walkable(x, y));
    g.spawn_definition("vanguard_infantry", -0.31, 0., None);
    g.evaluate_objectives();
    g.tick_count = 60 * 60;
    g.evaluate_objectives();
    assert!(!g.mission.as_ref().unwrap().progress[3].complete);
    let worker = g.spawn_definition("vanguard_worker", -0.31, 0., None);
    g.evaluate_objectives();
    g.tick_count += 55 * 60;
    g.evaluate_objectives();
    assert!(g.mission.as_ref().unwrap().progress[3].complete);
    assert!(g.map.is_walkable(x, y));
    assert!(g.world.get::<&Unit>(worker).is_ok());
    assert!(g.map.clear_line(
        glam::Vec3::new(-0.38, 0., 0.),
        glam::Vec3::new(0.10, 0., 0.)
    ));
    let bank = g.world_to_grid(glam::Vec3::new(-0.15, 0.09, 0.));
    assert!(
        g.map.is_water(bank.0, bank.1),
        "river beside the deck must remain intact"
    );
}

#[test]
fn exported_legacy_layers_and_remote_seams_are_usable() {
    for m in catalogue().all() {
        let mut g = GameState::new();
        g.load_mission_file(&m).unwrap();
        for r in m.resources.iter().filter(|r| r.def_id == "gold_mine") {
            let (x, y) = g.world_to_grid(glam::Vec3::new(r.x, r.y, 0.));
            assert!(!g.map.is_water(x, y), "{} remote mine underwater", m.name);
        }
    }
    let mut g = GameState::new();
    let mut m = catalogue().all()[0].clone();
    m.terrain.water_grid = vec![false; 4096];
    m.terrain.water_grid[32 * 64 + 32] = true;
    g.load_mission_file(&m).unwrap();
    let center = g.map.size() as i32 / 2;
    assert!(g.map.is_water(center, center));
}

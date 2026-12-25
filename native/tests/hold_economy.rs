use native::economy::Cargo;
use native::game::{CombatStats, GameState, Gatherer, ResourceNode, ResourceType, Unit};

#[test]
fn hold_the_line_sustains_three_workers_and_accounts_for_each_load() {
    let mut g = GameState::new();
    g.load_mission("mission_3_hold_the_line").unwrap();
    let mine = g
        .world
        .query::<&ResourceNode>()
        .iter()
        .find(|(_, n)| n.resource_type == ResourceType::Gold)
        .unwrap()
        .0;
    let workers: Vec<_> = g
        .world
        .query::<&Gatherer>()
        .iter()
        .map(|(id, _)| id)
        .collect();
    assert_eq!(workers.len(), 3);
    for w in workers {
        g.order_collect(w, mine).unwrap();
    }
    let initial = g.player_gold;
    let deposit = g.world.get::<&ResourceNode>(mine).unwrap().amount_remaining;
    for sec in 1..=60 {
        for _ in 0..60 {
            g.tick();
        }
        let cargo: u32 = g
            .world
            .query::<&Cargo>()
            .iter()
            .map(|(_, c)| c.amount)
            .sum();
        let remaining = g.world.get::<&ResourceNode>(mine).unwrap().amount_remaining;
        assert_eq!(g.player_gold - initial + cargo + remaining, deposit);
        if sec == 5 {
            assert!(remaining >= deposit - 200);
        }
    }
    assert!(g.player_gold - initial >= 1500);
}

#[test]
fn every_campaign_rift_accepts_a_refinery_and_pays_out() {
    let mut blocked = vec![];
    for (i, m) in native::missions::catalogue().built_in().iter().enumerate() {
        for r in m.resources.iter().filter(|r| r.def_id == "aether_rift") {
            let mut g = GameState::new();
            assert!(g.load_campaign_mission(i));
            g.player_gold = 1000;
            let before = g.player_aether;
            assert!(
                g.placement_hint("vanguard_refinery", r.x, r.y)
                    .contains("extraction")
            );
            if !g
                .place_structure("vanguard_refinery", r.x, r.y)
                .is_accepted()
            {
                blocked.push((i + 1, r.x, r.y));
                continue;
            }
            g.tick();
            assert_eq!(g.player_aether, before + 5);
        }
    }
    assert!(blocked.is_empty(), "{blocked:?}");
}

#[test]
fn mining_worker_repairs_nearby_ally_without_healing_itself() {
    let mut g = GameState::new();
    g.clear_units();
    let worker = g.spawn_definition("vanguard_worker", 0.0, 0.0, None);
    let friend = g.spawn_definition("vanguard_infantry", 0.09, 0.0, None);
    let mine = g.spawn_definition("gold_mine", -0.08, 0.0, None);
    g.order_collect(worker, mine).unwrap();
    for id in [worker, friend] {
        g.world.get::<&mut CombatStats>(id).unwrap().hp = 30.0;
    }
    for _ in 0..30 {
        g.tick();
    }
    assert_eq!(g.world.get::<&CombatStats>(worker).unwrap().hp, 30.0);
    assert_eq!(g.world.get::<&CombatStats>(friend).unwrap().hp, 33.0);
    assert_eq!(
        g.world.get::<&Gatherer>(worker).unwrap().target_mine,
        Some(mine)
    );
    assert!(g.world.get::<&Cargo>(worker).unwrap().amount > 0);
}

#[test]
fn simultaneous_pickups_cannot_duplicate_the_last_load() {
    let mut g = GameState::new();
    g.clear_units();
    let mine = g.spawn_definition("gold_mine", 0.0, 0.0, None);
    g.world
        .get::<&mut ResourceNode>(mine)
        .unwrap()
        .amount_remaining = 7;
    for x in [-0.1, 0.1] {
        let w = g.spawn_definition("vanguard_worker", x, 0.0, None);
        g.order_collect(w, mine).unwrap();
    }
    g.tick_harvest(1.0 / 60.0);
    assert_eq!(
        g.world
            .query::<&Cargo>()
            .iter()
            .map(|(_, c)| c.amount)
            .sum::<u32>(),
        7
    );
    assert!(g.world.get::<&Unit>(mine).is_err());
}

#[test]
fn busy_haul_route_keeps_every_worker_delivering() {
    use native::game::{Faction, MAP_SIZE, UnitKind};
    let mut game = GameState::new();
    game.clear_units();
    game.map.grid = vec![vec![true; MAP_SIZE]; MAP_SIZE];
    game.map.occupied = vec![vec![false; MAP_SIZE]; MAP_SIZE];
    // A single open lane forces a loaded and empty cart to meet head-on.
    let y = game.grid_to_world((32, 32)).y;
    for col in &mut game.map.grid {
        for (row, open) in col.iter_mut().enumerate() {
            *open = row == 32;
        }
    }
    let mine = game.spawn_unit_archetype(Faction::Neutral, UnitKind::Mine, 0.50, y);
    game.spawn_unit_archetype(Faction::Vanguard, UnitKind::Refinery, -0.50, y);
    let mut workers = vec![];
    for i in 0..8 {
        let id = game.spawn_unit_archetype(
            Faction::Vanguard,
            UnitKind::Worker,
            -0.30 + i as f32 * 0.065,
            y,
        );
        game.order_collect(id, mine).unwrap();
        workers.push(id);
    }
    let mut loads = [0; 8];
    let mut loaded = [false; 8];
    for _ in 0..(32 * 60) {
        game.tick();
        for (i, id) in workers.iter().enumerate() {
            let carrying = game.world.get::<&Cargo>(*id).unwrap().amount > 0;
            if loaded[i] && !carrying {
                loads[i] += 1;
            }
            loaded[i] = carrying;
        }
    }
    assert!(
        loads.iter().all(|&n| n >= 3),
        "deliveries per worker: {loads:?}"
    );
}

#[test]
fn opening_gold_routes_serve_every_starting_worker() {
    let mut failures = Vec::new();
    for i in 0..10 {
        let mut game = GameState::new();
        assert!(game.load_campaign_mission(i));
        let plan = &native::missions::catalogue().all()[i];
        let start = &plan.resources[0];
        assert_eq!(start.def_id, "gold_mine");
        let mine = game
            .world
            .query::<(&ResourceNode, &Unit)>()
            .iter()
            .find(|(_, (_, u))| u.position == glam::Vec3::new(start.x, start.y, 0.))
            .unwrap()
            .0;
        let workers: Vec<_> = game
            .world
            .query::<&Gatherer>()
            .iter()
            .map(|(id, _)| id)
            .collect();
        for &id in &workers {
            game.order_collect(id, mine).unwrap();
        }
        let mut deliveries = vec![0; workers.len()];
        let mut loaded = vec![false; workers.len()];
        for _ in 0..(25 * 60) {
            game.tick();
            for (j, id) in workers.iter().enumerate() {
                let carrying = game.world.get::<&Cargo>(*id).unwrap().amount > 0;
                if loaded[j] && !carrying {
                    deliveries[j] += 1;
                }
                loaded[j] = carrying;
            }
        }
        let used = start.amount
            - game
                .world
                .get::<&ResourceNode>(mine)
                .unwrap()
                .amount_remaining;
        eprintln!("M{} workers {:?} mined {} in 25s", i + 1, deliveries, used);
        assert!(
            start.amount >= 24_000 && used * 24 <= start.amount,
            "M{} opening seam lasts less than ten minutes",
            i + 1
        );
        if deliveries.iter().any(|&n| n < 3) {
            failures.push((i + 1, deliveries));
        }
    }
    assert!(failures.is_empty(), "{failures:?}");
}

#[test]
fn expansions_have_room_for_a_working_gold_refinery() {
    use glam::Vec3;
    let mut blocked = vec![];
    for (i, mission) in native::missions::catalogue().built_in().iter().enumerate() {
        let gold: Vec<_> = mission
            .resources
            .iter()
            .filter(|r| r.def_id == "gold_mine")
            .collect();
        let rifts: Vec<_> = mission
            .resources
            .iter()
            .filter(|r| r.def_id == "aether_rift")
            .collect();
        assert!(gold.len() >= 4 && gold.iter().all(|r| r.amount >= 16_000));
        assert!(rifts.len() >= 2 && rifts.iter().all(|r| r.amount >= 4_800));
        for seam in gold.iter().skip(1) {
            let mut g = GameState::new();
            g.load_mission_file(mission).unwrap();
            let pos = Vec3::new(seam.x, seam.y, 0.);
            let mine = g
                .world
                .query::<(&ResourceNode, &Unit)>()
                .iter()
                .find(|(_, (_, u))| u.position == pos)
                .unwrap()
                .0;
            g.player_gold = 1000;
            let mut found = false;
            for k in 0..16 {
                let a = k as f32 * std::f32::consts::TAU / 16.;
                let offset = Vec3::new(a.cos(), a.sin(), 0.) / g.field_scale;
                let depot = pos + offset * 0.28;
                let start = pos + offset * 0.145;
                let (x, y) = g.world_to_grid(start);
                if !g.map.is_walkable(x, y)
                    || !g
                        .place_structure("vanguard_refinery", depot.x, depot.y)
                        .is_accepted()
                {
                    continue;
                }
                let worker = g.spawn_definition("vanguard_worker", start.x, start.y, None);
                g.order_collect(worker, mine).unwrap();
                let balance = g.player_gold;
                for _ in 0..600 {
                    g.tick();
                    if g.player_gold > balance {
                        found = true;
                        break;
                    }
                }
                break;
            }
            if !found {
                blocked.push((i + 1, seam.x, seam.y))
            }
        }
    }
    assert!(blocked.is_empty(), "{blocked:?}");
}

#[test]
fn starting_crews_can_keep_mining_for_ten_minutes_without_reassignment() {
    for mission in native::missions::catalogue().built_in() {
        // Isolate throughput from raids and objective rewards, keeping the map,
        // friendly formation, drop-off positions and collision system intact.
        let mut plan = mission.clone();
        plan.world.bases.clear();
        plan.spawns.retain(|s| s.def_id.starts_with("vanguard_"));
        let mut g = GameState::new();
        g.load_mission_file(&plan).unwrap();
        g.mission = None;
        let start = &plan.resources[0];
        let mine = g
            .world
            .query::<(&ResourceNode, &Unit)>()
            .iter()
            .find(|(_, (_, u))| u.position == glam::Vec3::new(start.x, start.y, 0.))
            .unwrap()
            .0;
        let workers: Vec<_> = g
            .world
            .query::<&Gatherer>()
            .iter()
            .map(|(e, _)| e)
            .collect();
        for id in &workers {
            g.order_collect(*id, mine).unwrap();
        }
        let mut previous = g.player_gold;
        for minute in 1..=10 {
            for _ in 0..3600 {
                g.tick()
            }
            let income = g.player_gold - previous;
            assert!(
                income >= workers.len() as u32 * 200,
                "{} minute {minute}: {income} gold",
                plan.id
            );
            previous = g.player_gold;
        }
        let remaining = g.world.get::<&ResourceNode>(mine).unwrap().amount_remaining;
        assert!(remaining > 0);
        eprintln!("{} after ten minutes: {remaining} gold remaining", plan.id);
    }
}

use native::{
    economy::Building,
    game::{CombatStats, DefinitionRef, GameState, GameStatus, ResourceNode, Unit},
    world::{Base, BasePlan, Freight, Orders, WorldPlan},
};
fn camp() -> GameState {
    let mut g = GameState::new();
    g.clear_units();
    g.install_world(&WorldPlan {
        size: 96,
        bases: vec![BasePlan {
            home: [0.52, 0.4],
            mine: [0.78, 0.4],
            alliance: 1,
            patrol: vec![[0., 0.], [0.42, 0.]],
            interval: 20,
            expansion: None,
        }],
        features: vec![],
        ..Default::default()
    });
    g
}
#[test]
fn every_opening_camp_delivers_real_gold() {
    for i in 0..10 {
        let mut g = GameState::new();
        assert!(g.load_campaign_mission(i));
        for _ in 0..60 * 25 {
            g.tick()
        }
        for (_, b) in g.world.query::<&Base>().iter() {
            assert!(
                b.delivered > 0,
                "mission {} {:?} never banked cargo",
                i + 1,
                b.plan.home
            );
            assert_eq!(b.delivered, b.spent + b.gold);
            assert!(
                g.world
                    .get::<&ResourceNode>(b.mine)
                    .unwrap()
                    .amount_remaining
                    < 24_000
            );
        }
    }
}
#[test]
fn denied_income_denies_patrols_and_depot_loss_ends_training() {
    let mut g = camp();
    let miners: Vec<_> = g.world.query::<&Freight>().iter().map(|(e, _)| e).collect();
    for e in miners {
        g.world.despawn(e).unwrap();
    }
    for _ in 0..2700 {
        g.tick()
    }
    assert_eq!(g.world.query::<&Orders>().iter().count(), 0);
    let mut g = camp();
    let mut visited = false;
    for _ in 0..2700 {
        g.tick();
        visited |= g
            .world
            .query::<(&Orders, &Unit)>()
            .iter()
            .any(|(_, (_, u))| u.position.x < 0.3);
    }
    let (home, banked, cost) = g
        .world
        .query::<&Base>()
        .iter()
        .map(|(e, b)| (e, b.delivered, b.spent))
        .next()
        .unwrap();
    assert!(banked >= cost && cost > 0);
    assert!(visited);
    g.world.get::<&mut CombatStats>(home).unwrap().hp = 0.;
    for _ in 0..1200 {
        g.tick()
    }
    assert_eq!(g.world.query::<&Freight>().iter().count(), 0);
    assert_eq!(g.world.query::<&Orders>().iter().count(), 0);
}
#[test]
fn iron_pass_truck_is_repairable_and_loss_is_terminal() {
    let mut g = GameState::new();
    assert!(g.load_campaign_mission(0));
    assert!(g.theater.truck.is_none());
    g.mission.as_mut().unwrap().progress[1].complete = true;
    g.evaluate_objectives();
    let e = g.theater.truck.unwrap();
    let p = g.world.get::<&Unit>(e).unwrap().position;
    g.world.get::<&mut CombatStats>(e).unwrap().hp = 100.;
    let worker = g.spawn_definition("vanguard_worker", p.x, p.y - 0.07, None);
    for _ in 0..30 {
        g.tick()
    }
    assert!(g.world.get::<&CombatStats>(e).unwrap().hp > 100.);
    assert!(g.repair_links.contains(&(worker, e)));
    g.world.get::<&mut CombatStats>(e).unwrap().hp = 0.;
    g.tick();
    g.tick();
    assert_eq!(g.check_game_status(), GameStatus::Defeat);
    assert!(!g.world.contains(e));
}
#[test]
fn research_charges_once_and_upgrades_existing_and_future_recruits() {
    let mut g = GameState::new();
    g.clear_units();
    g.player_gold = 500;
    g.player_aether = 300;
    let lab = g.spawn_definition("vanguard_lab", 0., 0., Some(Building::new("vanguard_lab")));
    let first = g.spawn_definition("vanguard_infantry", 0.2, 0., None);
    let old = g.world.get::<&CombatStats>(first).unwrap().armor;
    assert!(g.queue_production(lab, "vanguard_plating").is_accepted());
    assert!(!g.queue_production(lab, "vanguard_plating").is_accepted());
    for _ in 0..1800 {
        g.tick()
    }
    let next = g.spawn_definition("vanguard_infantry", 0.4, 0., None);
    assert_eq!(g.player_gold, 280);
    for e in [first, next] {
        assert_eq!(g.world.get::<&CombatStats>(e).unwrap().armor, old + 2.);
    }
    assert!(!g.queue_production(lab, "vanguard_plating").is_accepted());
}
#[test]
fn deliberate_fire_opens_a_persistent_breach() {
    let mut g = GameState::new();
    g.clear_units();
    let e = g.spawn_definition(
        "terrain_ruins",
        0.,
        0.,
        Some(Building::new("terrain_ruins")),
    );
    let tank = g.spawn_definition("vanguard_howitzer", -0.2, 0., None);
    let (x, y) = g.world_to_grid(glam::Vec3::ZERO);
    assert!(!g.map.is_walkable(x, y));
    g.select_entity_ids(&[tank.to_bits().get()]);
    g.order_attack_target(0., 0.);
    for _ in 0..1200 {
        g.tick()
    }
    assert!(!g.world.contains(e));
    assert!(g.map.is_walkable(x, y));
    assert!(!g.theater.scars.is_empty());
    assert_eq!(
        g.world.get::<&DefinitionRef>(tank).unwrap().0,
        "vanguard_howitzer"
    );
}

#[test]
fn campaign_geography_keeps_resources_and_depots_on_land() {
    let mut failures = vec![];
    for i in 0..10 {
        let mut g = GameState::new();
        assert!(g.load_campaign_mission(i));
        for (_, (u, d)) in g.world.query::<(&Unit, &DefinitionRef)>().iter() {
            let (x, y) = g.world_to_grid(u.position);
            if g.map.is_water(x, y) || !g.map.grid[x as usize][y as usize] {
                failures.push((i + 1, d.0, u.position));
            }
        }
    }
    assert!(failures.is_empty(), "{failures:?}");
}

#[test]
fn opening_workers_can_reach_every_expansion_from_home() {
    for (index, mission) in native::missions::catalogue().built_in().iter().enumerate() {
        let mut game = GameState::new();
        assert!(game.load_campaign_mission(index));
        let worker = mission
            .spawns
            .iter()
            .find(|s| s.def_id == "vanguard_worker")
            .unwrap();
        let home = glam::Vec3::new(worker.x, worker.y, 0.);
        for node in &mission.resources {
            let target = glam::Vec3::new(node.x, node.y, 0.);
            // The seam itself can occupy cells. Route to its working edge.
            let radius = (0.1 * game.map.size() as f32 / game.field_scale).ceil() as i32;
            assert!(
                game.walkable_neighbours(target, radius)
                    .iter()
                    .any(|&edge| game.find_path(home, edge).is_some()),
                "{} has no route to {} at {target:?}",
                mission.name,
                node.def_id
            );
        }
    }
}

#[test]
fn construction_is_faster_with_a_worker_and_production_waits() {
    let mut g = GameState::new();
    g.clear_units();
    g.player_gold = 900;
    g.player_aether = 600;
    assert!(g.place_structure("vanguard_lab", 0.4, 0.3).is_accepted());
    let site = g
        .world
        .query::<&native::world::Construction>()
        .iter()
        .next()
        .unwrap()
        .0;
    assert!(g.queue_production(site, "vanguard_optics").is_accepted());
    g.spawn_definition("vanguard_worker", 0.55, 0.3, None);
    for _ in 0..600 {
        g.tick()
    }
    assert_eq!(
        g.world.get::<&Building>(site).unwrap().queue[0].remaining,
        28.
    );
    for _ in 0..180 {
        g.tick()
    }
    assert!(g.world.get::<&native::world::Construction>(site).is_err());
    assert!(g.world.get::<&Building>(site).unwrap().queue[0].remaining < 28.);
}

#[test]
fn large_map_round_trips_through_studio_map_format() {
    let mut g = GameState::new();
    assert!(g.load_campaign_mission(9));
    let original = g.save_map();
    let mut copy = GameState::new();
    assert!(copy.load_map(&original));
    assert_eq!(copy.map.size(), 512);
    assert_eq!(g.map_water_row_major(), copy.map_water_row_major());
    assert_eq!(g.map_grid_row_major(), copy.map_grid_row_major());
}

#[test]
fn studio_export_preserves_the_plan_without_baking_in_camps() {
    for mission in native::missions::catalogue().all() {
        let mut g = GameState::new();
        let mut source = mission.clone();
        source.world.features.clear();
        source.world.bases.clear();
        g.load_mission_file(&source).unwrap();
        let meta = serde_json::from_value(serde_json::to_value(&mission).unwrap()).unwrap();
        let exported = g.export_current_mission(meta);
        assert_eq!(
            serde_json::to_value(&exported.world).unwrap(),
            serde_json::to_value(&mission.world).unwrap()
        );
        g.load_mission_file(&exported).unwrap();
        assert_eq!(g.map.size(), mission.world.size);
        assert_eq!(
            g.world.query::<&Base>().iter().count(),
            mission.world.bases.len()
        );
        assert_eq!(
            g.world.query::<&Freight>().iter().count(),
            2 * mission.world.bases.len()
        );
    }
}

#[test]
fn gate_passes_allies_and_stops_hostiles_until_destroyed() {
    use native::game::Path;
    let mut g = GameState::new();
    g.clear_units();
    let gate = g.spawn_definition(
        "vanguard_gate",
        0.,
        0.,
        Some(Building::new("vanguard_gate")),
    );
    let ally = g.spawn_definition("vanguard_worker", -0.27, -0.032, None);
    let foe = g.spawn_definition("swarm_hauler", 0.27, 0.032, None);
    for (e, x) in [(ally, 0.32), (foe, -0.32)] {
        g.world
            .insert_one(
                e,
                Path(vec![glam::Vec3::new(
                    x,
                    if e == ally { -0.032 } else { 0.032 },
                    0.,
                )]),
            )
            .unwrap();
    }
    for _ in 0..210 {
        g.tick()
    }
    assert!(g.world.get::<&Unit>(ally).unwrap().position.x > 0.1);
    assert!(g.world.get::<&Unit>(foe).unwrap().position.x > 0.);
    assert!(g.world.get::<&Unit>(foe).unwrap().position.x < 0.055);
    assert!(g.demolish_building(gate));
    for _ in 0..180 {
        g.tick()
    }
    assert!(g.world.get::<&Unit>(foe).unwrap().position.x < 0.);
}

#[test]
fn expansions_cost_banked_income_and_reuse_a_finite_seam() {
    let mut g = GameState::new();
    g.clear_units();
    g.install_world(&WorldPlan {
        bases: vec![BasePlan {
            home: [0.52, 0.4],
            mine: [0.78, 0.4],
            alliance: 1,
            patrol: vec![[0., 0.]],
            interval: 90,
            expansion: Some([-0.6, -0.5]),
        }],
        ..Default::default()
    });
    let original = g.world.query::<&Base>().iter().next().unwrap().0;
    let deposits = g.world.query::<&ResourceNode>().iter().count();
    for _ in 0..12060 {
        g.tick()
    }
    assert_eq!(g.world.query::<&Base>().iter().count(), 2);
    assert_eq!(g.world.query::<&ResourceNode>().iter().count(), deposits);
    let b = g.world.get::<&Base>(original).unwrap();
    assert!(b.spent >= 500);
    assert_eq!(b.delivered, b.spent + b.gold);
}

#[test]
fn patrol_breaks_route_to_engage_and_resumes_after_contact() {
    let mut g = camp();
    for _ in 0..1200 {
        g.tick();
        if g.world.query::<&Orders>().iter().next().is_some() {
            break;
        }
    }
    let patrol = g.world.query::<&Orders>().iter().next().unwrap().0;
    let start = g.world.get::<&Unit>(patrol).unwrap().position;
    let ally = g.spawn_definition("vanguard_worker", start.x, start.y - 0.33, None);
    let hp = g.world.get::<&CombatStats>(ally).unwrap().hp;
    for _ in 0..120 {
        g.tick();
    }
    assert!(g.world.get::<&CombatStats>(ally).unwrap().hp < hp);
    let contact = g.world.get::<&Unit>(patrol).unwrap().position;
    g.world.despawn(ally).unwrap();
    // Check both legs. At the end of three seconds the patrol can already
    // be back at the original contact point on its return trip.
    let mut reached_first = false;
    for _ in 0..180 {
        g.tick();
        let p = g.world.get::<&Unit>(patrol).unwrap().position;
        reached_first |= p.length() < 0.065;
    }
    assert!(contact.x > 0.2 && reached_first);
    assert!(g.world.get::<&Unit>(patrol).unwrap().position.x > 0.18);
}

#[test]
fn attack_move_resumes_after_a_skirmish_and_respects_cliffs() {
    let mut g = GameState::new();
    g.clear_units();
    g.resize_map(256);
    for y in 0..180 {
        g.map.grid[128][y] = false;
    }
    let e = g.spawn_definition("vanguard_infantry", -0.44, 0., None);
    let enemy = g.spawn_definition("swarm_mite", -0.32, 0., None);
    g.select_entity_ids(&[e.to_bits().get()]);
    g.order_attack_move(0.45, 0.);
    for _ in 0..30 {
        g.tick();
    }
    assert!(g.world.get::<&Unit>(e).unwrap().position.x < -0.4);
    let _ = g.world.despawn(enemy);
    for _ in 0..720 {
        g.tick();
        let (x, y) = g.world_to_grid(g.world.get::<&Unit>(e).unwrap().position);
        assert!(g.map.is_walkable(x, y));
    }
    assert!(g.world.get::<&Unit>(e).unwrap().position.x > 0.4);
}

#[test]
fn elevation_cliffs_block_both_planners_until_a_ramp_opens() {
    use native::game::FlowField;
    for n in [96, 384] {
        let mut g = GameState::new();
        g.clear_units();
        g.resize_map(n);
        let mid = n / 2;
        for col in &mut g.map.elevation[..mid] {
            col.fill(0.);
        }
        for col in &mut g.map.elevation[mid..] {
            col.fill(0.8);
        }
        let start = g.grid_to_world((mid as i32 - 5, 12));
        let end = g.grid_to_world((mid as i32 + 5, 12));
        let field = || FlowField::new((mid + 5, 12), end, &g.map);
        assert!(!g.map.clear_line(start, end));
        assert!(!g.map.clear_line(end, start));
        assert!(g.find_path(start, end).is_none());
        assert_eq!(field().integration_field[mid - 5][12], u16::MAX);
        for x in 0..n {
            let h = (0.4 + (x as f32 - mid as f32) * 10. / n as f32).clamp(0., 0.8);
            g.map.elevation[x][mid..mid + 4].fill(h);
        }
        assert!(g.find_path(start, end).is_some());
        assert_ne!(
            FlowField::new((mid + 5, 12), end, &g.map).integration_field[mid - 5][12],
            u16::MAX
        );
        g.map.elevation[mid][13] = 0.;
        assert!(!g.map.can_step(mid as i32 - 1, 12, mid as i32, 13));
    }
}

#[test]
fn wounded_patrols_keep_fighting_and_survive_their_base_loss() {
    let mut g = camp();
    for _ in 0..2700 {
        g.tick();
        if g.world.query::<&Orders>().iter().next().is_some() {
            break;
        }
    }
    let soldier = g
        .world
        .query::<&Orders>()
        .iter()
        .next()
        .map(|(e, _)| e)
        .expect("camp must produce a patrol");
    let home = g.world.query::<&Base>().iter().next().unwrap().0;
    let start = g.world.get::<&Unit>(soldier).unwrap().position;
    let target = g.spawn_definition("vanguard_infantry", start.x - 0.20, start.y, None);
    {
        let mut s = g.world.get::<&mut CombatStats>(soldier).unwrap();
        s.hp = s.max_hp * 0.1;
        s.damage = 0.0;
    }
    g.world.get::<&mut CombatStats>(target).unwrap().damage = 0.0;
    for _ in 0..120 {
        g.tick();
    }
    let after = g.world.get::<&Unit>(soldier).unwrap().position;
    let target_pos = g.world.get::<&Unit>(target).unwrap().position;
    assert!(
        after.distance(target_pos) < start.distance(target_pos),
        "wounded patrol should advance toward the enemy"
    );
    g.world.despawn(home).unwrap();
    g.tick_world();
    assert!(g.world.get::<&Orders>(soldier).is_err());
    g.tick_count += 46 * 60;
    g.tick_world();
    assert!(
        g.world.contains(soldier),
        "survivors must not disappear when their base is lost"
    );
}

#[test]
fn iron_pass_patrol_guards_only_the_western_approach() {
    for rescued in [false, true] {
        let mut g = GameState::new();
        assert!(g.load_campaign_mission(0));
        let rt = g.mission.as_mut().unwrap();
        rt.progress[1].complete = true;
        rt.progress[2].complete = rescued;
        for _ in 0..3 {
            g.spawn_definition("vanguard_infantry", 0.27, 0.63, None);
        }
        g.evaluate_objectives();
        let six = g.theater.truck.unwrap();
        let position = |g: &GameState| g.world.get::<&Unit>(six).unwrap().position;
        assert!((position(&g).x - 0.27).abs() < 0.001);
        for (second, west) in [(22, false), (44, true)] {
            let pos = position(&g);
            for (_, (u, stats)) in g.world.query_mut::<(&mut Unit, &CombatStats)>() {
                if stats.alliance == 0 {
                    u.position = pos;
                }
            }
            g.tick_count = second * 60;
            g.evaluate_objectives();
            g.evaluate_objectives();
            let raiders = g
                .world
                .query::<(&Unit, &native::game::WaveRaider)>()
                .iter()
                .filter(|(_, (u, _))| (u.position.x < -0.2) == west)
                .count();
            assert_eq!(raiders, if west && rescued { 0 } else { 2 });
            assert_eq!(position(&g).x < -0.2, west);
        }
    }
}

#[test]
fn iron_pass_escort_waits_for_three_and_obeys_stop() {
    let mut g = GameState::new();
    assert!(g.load_campaign_mission(0));
    g.mission.as_mut().unwrap().progress[1].complete = true;
    g.evaluate_objectives();
    let six = g.theater.truck.unwrap();
    let pos = |g: &GameState| g.world.get::<&Unit>(six).unwrap().position;
    let start = pos(&g);
    for _ in 0..2 {
        g.spawn_definition("vanguard_infantry", start.x, start.y, None);
    }
    for _ in 0..120 {
        g.tick();
    }
    assert_eq!(pos(&g), start);
    g.spawn_definition("vanguard_infantry", start.x, start.y, None);
    g.select_area(0.24, 0.60, 0.30, 0.66);
    assert_eq!(g.order_attack_target(start.x, start.y), 3);
    for _ in 0..600 {
        g.tick();
    }
    assert!(pos(&g).distance(start) > 0.18);
    assert_eq!(g.order_stop(), 3);
    for _ in 0..450 {
        g.tick();
    }
    let stopped = pos(&g);
    for _ in 0..90 {
        g.tick();
    }
    assert_eq!(pos(&g), stopped);
    assert!(
        g.mission.as_ref().unwrap().progress[3]
            .detail
            .contains("Needs cover")
    );
}

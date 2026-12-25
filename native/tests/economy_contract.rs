//! Slice 4 — economy and production contracts.
//!
//! These cover the three systems that make resources mean something: supply,
//! production, and structure placement. The behaviours asserted here are the
//! ones a player feels, so each test names the rule rather than the code path.

use glam::Vec3;
use native::content;
use native::economy::{Building, ProductionError, ProductionRequest};
use native::game::{Faction, GameState, MAP_SIZE, UnitKind};

/// A unit that costs supply, as production would create it.
///
/// `spawn_unit_archetype` marks units free (the scenario path); anything that
/// should count against the cap has to arrive the way a trained unit does.
fn trained(g: &mut GameState, def_id: &str, x: f32, y: f32) -> hecs::Entity {
    let id: &'static str = content::intern_id(&content::content().require(def_id).id);
    g.spawn_definition(id, x, y, None)
}

/// A base the player owns, on open ground away from the centre obstacle.
fn base_with(gold: u32, aether: u32) -> (GameState, hecs::Entity) {
    let mut g = GameState::new();
    g.clear_units();
    g.map.occupied = vec![vec![false; MAP_SIZE]; MAP_SIZE];
    g.player_gold = gold;
    g.player_aether = aether;

    let hq = g.spawn_unit_archetype(Faction::Vanguard, UnitKind::HeadQuarters, -0.6, -0.6);
    g.spawn_unit_archetype(Faction::Vanguard, UnitKind::Refinery, -0.85, -0.4);
    (g, hq)
}

/// A blank, fully walkable map.
///
/// These tests are about placement rules -- overlap, supply, terrain refusal --
/// so they must not inherit `GameState::new()`'s decorative terrain. It used to
/// be harmless: the default map's water pools and its blocked block sat where
/// these tests did not look. Raising the grid to 64x64 moved both under the
/// assertions without changing a single world coordinate, which is exactly the
/// kind of coupling that makes a resolution change look like a gameplay bug.
fn flat_terrain(g: &mut GameState) {
    g.clear_units();
    g.map.grid = vec![vec![true; MAP_SIZE]; MAP_SIZE];
    g.map.water = vec![vec![false; MAP_SIZE]; MAP_SIZE];
    g.map.occupied = vec![vec![false; MAP_SIZE]; MAP_SIZE];
    g.map.elevation = vec![vec![0.0; MAP_SIZE]; MAP_SIZE];
}

/// Block a square of cells at the centre of the map.
///
/// Sized in cells rather than world units so it covers a tower's footprint at
/// any grid size -- at 20x20 a 4x4 block was already wider than the footprint,
/// and at 64x64 the footprint is 32 cells across, so the old 4x4 no longer
/// blocked the middle of the map at all.
fn block_centre(g: &mut GameState, half_width_cells: i32) {
    let c = (MAP_SIZE / 2) as i32;
    for y in 0..MAP_SIZE as i32 {
        for x in 0..MAP_SIZE as i32 {
            if (x - c).abs() <= half_width_cells && (y - c).abs() <= half_width_cells {
                g.map.grid[x as usize][y as usize] = false;
            }
        }
    }
}

#[test]
fn supply_comes_only_from_buildings_the_player_owns() {
    let (mut g, hq) = base_with(1000, 0);

    // HQ grants 5.
    assert_eq!(g.supply_cap(), 5, "HQ should grant its supply");

    // An enemy structure must not raise the player's cap.
    g.spawn_unit_archetype(Faction::ObsidianOrder, UnitKind::ObsidianTower, 0.6, 0.6);
    assert_eq!(g.supply_cap(), 5, "enemy buildings must not grant supply");

    // Losing the HQ drops the cap to zero.
    assert!(g.demolish_building(hq));
    assert_eq!(
        g.supply_cap(),
        0,
        "cap must fall when the granting building dies"
    );
}

#[test]
fn supply_is_blocked_before_resources() {
    let (mut g, hq) = base_with(1000, 0);

    trained(&mut g, "vanguard_worker", -0.5, -0.5);
    assert_eq!(g.supply_used(), 1);
    assert_eq!(g.supply_remaining(), 4);

    // Cap is 5. Three more workers bring usage to 4, leaving 1 -- one short of
    // what an infantryman costs, so the next order has to be refused.
    trained(&mut g, "vanguard_worker", -0.45, -0.55);
    trained(&mut g, "vanguard_worker", -0.55, -0.55);
    trained(&mut g, "vanguard_worker", -0.45, -0.45);
    assert_eq!(g.supply_used(), 4);
    assert_eq!(g.supply_remaining(), 1);

    let refused = g.queue_production(hq, "vanguard_infantry"); // costs 2 supply
    assert_eq!(
        refused,
        ProductionRequest::Refused(ProductionError::SupplyBlocked),
        "a build that would exceed the cap must be refused"
    );
}

#[test]
fn scenario_given_units_do_not_consume_supply() {
    // Regression: Mission 1 starts with 4 infantry at 2 supply each against a
    // cap of 5. Counting pre-placed units made every production order fail with
    // "supply cap reached" from the first tick, so the mission was unplayable.
    let mut g = GameState::new();
    g.clear_units();
    g.map.occupied = vec![vec![false; MAP_SIZE]; MAP_SIZE];
    g.player_gold = 1000;

    g.spawn_unit_archetype(Faction::Vanguard, UnitKind::HeadQuarters, -0.6, -0.6);
    for _ in 0..4 {
        g.spawn_unit_archetype(Faction::Vanguard, UnitKind::Infantry, -0.5, -0.5);
    }

    assert_eq!(g.supply_cap(), 5, "one headquarters grants five");
    assert_eq!(
        g.supply_used(),
        0,
        "units the scenario placed were never paid for and must not cost supply"
    );
    assert_eq!(g.supply_remaining(), 5);
}

#[test]
fn a_unit_the_player_trains_does_consume_supply() {
    // The counterpart: supply is charged for real production, otherwise the
    // cap would never bind.
    let mut g = GameState::new();
    g.clear_units();
    g.map.occupied = vec![vec![false; MAP_SIZE]; MAP_SIZE];
    g.player_gold = 1000;

    g.spawn_unit_archetype(Faction::Vanguard, UnitKind::HeadQuarters, -0.6, -0.6);
    trained(&mut g, "vanguard_infantry", -0.5, -0.5);

    assert_eq!(g.supply_used(), 2, "a trained infantryman costs two supply");
    assert_eq!(g.supply_remaining(), 3);
}

#[test]
fn a_refused_order_never_touches_the_treasury() {
    let (mut g, hq) = base_with(10, 0); // too poor for a 75-gold infantryman

    let before = g.player_gold;
    let result = g.queue_production(hq, "vanguard_infantry");
    assert_eq!(
        result,
        ProductionRequest::Refused(ProductionError::InsufficientGold)
    );
    assert_eq!(
        g.player_gold, before,
        "a refusal must not charge the player"
    );
}

#[test]
fn production_charges_up_front_and_delivers_after_the_build_time() {
    let (mut g, hq) = base_with(500, 0);

    let workers_before = g
        .world
        .query::<&native::game::DefinitionRef>()
        .iter()
        .count();
    assert_eq!(
        g.queue_production(hq, "vanguard_worker"),
        ProductionRequest::Accepted
    );
    assert_eq!(
        g.player_gold, 450,
        "worker costs 50 gold, charged immediately"
    );

    // Worker build time is 6s; nothing should appear early.
    g.tick();
    assert_eq!(
        g.world
            .query::<&native::game::DefinitionRef>()
            .iter()
            .count(),
        workers_before,
        "nothing is delivered before the build finishes"
    );

    for _ in 0..380 {
        g.tick();
    }
    assert_eq!(
        g.world
            .query::<&native::game::DefinitionRef>()
            .iter()
            .count(),
        workers_before + 1,
        "the finished worker should be delivered to the rally"
    );
}

#[test]
fn cancelling_refunds_only_the_unbuilt_fraction() {
    let (mut g, hq) = base_with(500, 0);
    let _ = g.queue_production(hq, "vanguard_worker"); // 50 gold, 6s

    g.tick();
    let gold = g.player_gold;

    assert_eq!(g.cancel_production(hq), ProductionRequest::Accepted);
    let refunded = g.player_gold - gold;
    assert!(
        refunded < 50,
        "a partly-built unit should not refund the full 50, got {refunded}"
    );
}

#[test]
fn a_building_refuses_units_it_cannot_train() {
    let (mut g, hq) = base_with(1000, 1000);
    let refinery = g.spawn_unit_archetype(Faction::Vanguard, UnitKind::Refinery, -0.85, -0.4);

    assert_eq!(
        g.queue_production(refinery, "vanguard_infantry"),
        ProductionRequest::Refused(ProductionError::NotProducible),
        "a refinery must not train infantry"
    );
    assert_eq!(g.player_gold, 1000, "refusal is free");

    // And the HQ can train a worker.
    assert!(g.queue_production(hq, "vanguard_worker").is_accepted());
}

#[test]
fn structures_claim_cells_and_block_placement_overlap() {
    let mut g = GameState::new();
    flat_terrain(&mut g);
    g.player_gold = 2000;

    assert_eq!(
        g.place_structure("vanguard_refinery", -0.5, -0.5),
        ProductionRequest::Accepted
    );

    // Directly on top of it: refused.
    assert_eq!(
        g.place_structure("vanguard_barracks", -0.5, -0.5),
        ProductionRequest::Refused(ProductionError::BlockedTerrain)
    );

    // Clear ground: accepted.
    assert_eq!(
        g.place_structure("vanguard_barracks", 0.5, 0.5),
        ProductionRequest::Accepted
    );
}

#[test]
fn structures_cannot_be_placed_on_terrain_or_off_the_map() {
    let mut g = GameState::new();
    flat_terrain(&mut g);
    // Wider than a tower footprint at any grid size, so the refusal below is
    // about the terrain rather than about how many cells a footprint spans.
    block_centre(&mut g, 24);
    g.player_gold = 2000;

    assert_eq!(
        g.place_structure("vanguard_tower", 0.0, 0.0),
        ProductionRequest::Refused(ProductionError::BlockedTerrain),
        "must not build on terrain"
    );
    // Off the edge: the footprint does not fit.
    assert_eq!(
        g.place_structure("vanguard_tower", -0.99, -0.99),
        ProductionRequest::Refused(ProductionError::BlockedTerrain)
    );
}

#[test]
fn demolition_returns_the_cells_to_the_terrain() {
    let mut g = GameState::new();
    g.clear_units();
    g.map.occupied = vec![vec![false; MAP_SIZE]; MAP_SIZE];
    g.player_gold = 2000;

    let r = g.spawn_unit_archetype(Faction::Vanguard, UnitKind::Refinery, -0.5, -0.5);
    let blocked = {
        let (cx, cy) = g.world_to_grid(Vec3::new(-0.5, -0.5, 0.0));
        g.map.occupied[cx as usize][cy as usize]
    };
    assert!(blocked, "a refinery should occupy its centre cell");

    assert!(g.demolish_building(r));
    let free = {
        let (cx, cy) = g.world_to_grid(Vec3::new(-0.5, -0.5, 0.0));
        g.map.is_walkable(cx, cy)
    };
    assert!(free, "demolition should hand the cells back to the terrain");
}

#[test]
fn a_failed_demolition_keeps_the_footprint_reserved() {
    // The footprint used to be released *before* the despawn, so a despawn that
    // failed left a building standing on ground the map believed was free: the
    // player could then place a second structure on top of the first, with
    // neither aware of the other. Refusing the demolition is the honest outcome.
    let mut g = GameState::new();
    let r = g.spawn_unit_archetype(Faction::Vanguard, UnitKind::Refinery, -0.5, -0.5);

    // A despawn of an entity that is already gone fails, which is exactly the
    // case the old ordering mishandled.
    assert!(g.demolish_building(r));
    assert!(
        !g.demolish_building(r),
        "demolishing the same building twice must report failure, not succeed"
    );

    // And the ground it stood on must not have been handed out a second time.
    let (cx, cy) = g.world_to_grid(Vec3::new(-0.5, -0.5, 0.0));
    assert!(
        g.map.is_walkable(cx, cy),
        "the cell is legitimately free once, after the successful demolition"
    );
}

#[test]
fn placing_a_structure_raises_supply_when_the_definition_grants_it() {
    let mut g = GameState::new();
    flat_terrain(&mut g);
    g.player_gold = 5000;

    assert_eq!(g.supply_cap(), 0, "an empty map grants no supply");
    assert!(
        g.place_structure("vanguard_barracks", -0.5, -0.5)
            .is_accepted()
    );
    assert_eq!(g.supply_cap(), 5, "a barracks grants 5 supply");
}

#[test]
fn every_producible_unit_has_a_route_into_the_world() {
    // Guards the contract between the content table and the spawn path: if a
    // rule names something that cannot be spawned, the button lies.
    let table = content::content();
    for building in table.all().iter().filter(|d| d.is_structure()) {
        for unit in table.produces(&building.id) {
            assert!(
                unit.build_time > 0.0,
                "{} is producible from {} but has no build time",
                unit.id,
                building.id
            );
            assert!(
                !unit.is_structure(),
                "{} should be placed, not trained from {}",
                unit.id,
                building.id
            );
        }
    }
}

#[test]
fn buildings_start_empty_and_default_to_no_rally() {
    let b = Building::new("vanguard_barracks");
    assert!(b.queue.is_empty());
    assert_eq!(b.rally, None);
    assert!(!b.is_refinery());
    assert!(Building::new(native::economy::REFINERY_DEF_ID).is_refinery());
}

#[test]
fn a_supply_depot_raises_the_cap_and_the_cap_still_has_a_ceiling() {
    let mut g = GameState::new();
    flat_terrain(&mut g);
    g.player_gold = 100_000;

    let hq = g.spawn_unit_archetype(Faction::Vanguard, UnitKind::HeadQuarters, -0.6, -0.6);
    let base = g.supply_cap();
    assert_eq!(base, 5, "a headquarters is the opening supply cap");

    // A depot is the player's lever on the cap, so it has to actually move it.
    assert!(
        g.place_structure("vanguard_supply_depot", 0.4, 0.4)
            .is_accepted()
    );
    let with_one = g.supply_cap();
    assert_eq!(
        with_one,
        base + 10,
        "a depot should add 10, got {base} -> {with_one}"
    );

    // And the cap is a ceiling, not a suggestion. Without one, gold buys its way
    // past every fight and base layout stops mattering.
    // Spaced wider than a depot's own radius, or the placements are refused as
    // overlapping and the test silently builds fewer than it thinks.
    let mut placed = 1;
    for i in 0..40 {
        let x = -0.9 + (i % 6) as f32 * 0.34;
        let y = -0.9 + (i / 6) as f32 * 0.34;
        if g.place_structure("vanguard_supply_depot", x, y)
            .is_accepted()
        {
            placed += 1;
        }
    }
    assert!(
        placed * 10 + 5 > native::economy::MAX_PLAYER_SUPPLY,
        "the fixture must build past the ceiling to test it; only placed {placed}"
    );
    assert_eq!(
        g.supply_cap(),
        native::economy::MAX_PLAYER_SUPPLY,
        "supply must be capped however many depots are built, at {placed} depots"
    );
    let _ = hq;
}

// ---------------------------------------------------------------------------
// The resource model: minerals are open, gas is not.
// ---------------------------------------------------------------------------

fn resource_scene() -> (
    GameState,
    hecs::Entity,
    hecs::Entity,
    hecs::Entity,
    hecs::Entity,
) {
    let mut g = GameState::new();
    flat_terrain(&mut g);
    g.player_gold = 5000;
    g.player_aether = 0;
    let mine = g.spawn_unit_archetype(Faction::Neutral, UnitKind::Mine, 0.0, 0.4);
    let vent = g.spawn_unit_archetype(Faction::Neutral, UnitKind::AetherRift, 0.0, -0.4);
    let worker = g.spawn_unit_archetype(Faction::Vanguard, UnitKind::Worker, -0.3, 0.0);
    let refinery = g.spawn_unit_archetype(Faction::Vanguard, UnitKind::Refinery, 0.0, -0.4);
    (g, mine, vent, worker, refinery)
}

#[test]
fn minerals_are_open_to_any_number_of_collectors() {
    let (g, mine, _, worker_a, _) = resource_scene();
    let mut g = g;
    let worker_b = g.spawn_unit_archetype(Faction::Vanguard, UnitKind::Worker, -0.3, 0.1);

    // No structure, no proximity, no cap: a field is a field.
    assert!(g.order_collect(worker_a, mine).is_ok());
    assert!(g.order_collect(worker_b, mine).is_ok());
    assert_eq!(
        g.collectors_on(mine),
        2,
        "minerals take as many as you send"
    );
}

#[test]
fn gas_refuses_a_worker_and_says_why() {
    let (g, _, vent, worker, _) = resource_scene();
    let g = g;
    let err = g
        .check_collect(worker, vent)
        .expect_err("a worker cannot draw gas");
    assert_eq!(err, native::economy::Refusal::WrongCollector);
    // The sentence is the feature: "invalid order" tells the player nothing.
    assert_eq!(err.reason(), "that needs a refinery beside it");
}

#[test]
fn a_refinery_beside_a_vent_draws_from_it_and_only_one_may() {
    let (mut g, _, vent, _, refinery) = resource_scene();
    let second = g.spawn_unit_archetype(Faction::Vanguard, UnitKind::Refinery, 0.05, -0.4);

    assert!(
        g.order_collect(refinery, vent).is_ok(),
        "a vent admits a refinery"
    );

    let err = g
        .order_collect(second, vent)
        .expect_err("a vent takes exactly one collector");
    assert_eq!(err, native::economy::Refusal::Saturated);
    assert_eq!(err.reason(), "something is already drawing from that");
}

#[test]
fn a_refinery_too_far_from_the_vent_is_refused() {
    let (mut g, _, vent, _, _) = resource_scene();
    let far = g.spawn_unit_archetype(Faction::Vanguard, UnitKind::Refinery, 0.9, 0.9);

    let err = g
        .order_collect(far, vent)
        .expect_err("a refinery has to be built next to the vent");
    assert_eq!(err, native::economy::Refusal::OutOfRange);
    assert_eq!(err.reason(), "build closer to it first");
}

#[test]
fn an_attached_refinery_banks_aether_without_a_trip_home() {
    let (mut g, _, vent, _, refinery) = resource_scene();
    g.order_collect(refinery, vent).expect("attach");

    for _ in 0..120 {
        g.tick();
    }
    assert!(
        g.player_aether > 0,
        "an attached refinery should bank aether, got {}",
        g.player_aether
    );
    // Drawn, not carried: a building has no hold and does not walk.
    assert!(
        g.world.get::<&native::economy::Cargo>(refinery).is_err(),
        "a refinery must not gain cargo it could never deliver"
    );
}

#[test]
fn one_right_click_repeats_deliveries_until_another_order() {
    let (mut g, mine, _, worker, _) = resource_scene();
    g.world.insert_one(worker, native::game::Selected).unwrap();
    let before = g.player_gold;
    assert_eq!(g.order_attack_target(0.0, 0.4), 1);
    for _ in 0..2400 {
        g.tick();
        if g.player_gold >= before + 2 * native::economy::CARGO_CAPACITY {
            break;
        }
    }
    assert_eq!(g.player_gold, before + 2 * native::economy::CARGO_CAPACITY);
    assert_eq!(g.collectors_on(mine), 1);

    g.order_attack_target(-0.6, 0.0);
    assert_eq!(g.collectors_on(mine), 0);
    assert_eq!(g.order_attack_target(0.0, 0.4), 1);
    assert_eq!(g.collectors_on(mine), 1);
    g.order_stop();
    assert_eq!(g.collectors_on(mine), 0);
    assert_eq!(g.order_attack_target(0.0, 0.4), 1);
    assert_eq!(g.collectors_on(mine), 1);
}

#[test]
fn a_spent_resource_refuses_everyone() {
    let (g, mine, vent, worker, refinery) = resource_scene();
    {
        let mut res = g
            .world
            .get::<&mut native::game::ResourceNode>(mine)
            .unwrap();
        res.amount_remaining = 0;
    }
    assert_eq!(
        g.check_collect(worker, mine).unwrap_err(),
        native::economy::Refusal::Depleted
    );
    // The vent is untouched, so it is still collectable: a full node refusing a
    // second reason would hide the real one.
    assert!(g.check_collect(refinery, vent).is_ok());
}

#[test]
fn field_orders_refinery_depot_and_rally() {
    let mut g = GameState::new();
    flat_terrain(&mut g);
    g.player_gold = 1000;
    g.player_aether = 0;
    let vent = g.spawn_unit_archetype(Faction::Neutral, UnitKind::AetherRift, -0.76, -0.80);
    assert!(
        g.place_structure("vanguard_refinery", -0.76, -0.80)
            .is_accepted()
    );
    assert_eq!(g.collectors_on(vent), 1);
    g.tick();
    assert_eq!(g.player_aether, 5);
    assert!(
        g.place_structure("vanguard_supply_depot", 0.5, 0.6)
            .is_accepted()
    );
    assert_eq!(g.supply_cap(), 10);
    let hq = g.spawn_unit_archetype(Faction::Vanguard, UnitKind::HeadQuarters, -0.6, 0.6);
    assert!(g.set_rally_point(hq, 0.4, 0.0).is_accepted());
    assert!(g.queue_production(hq, "vanguard_worker").is_accepted());
    g.tick_production(7.0);
    let (id, pos) = g
        .world
        .query::<(&native::game::Unit, &native::economy::Cargo)>()
        .iter()
        .map(|(id, (u, _))| (id, u.position))
        .next()
        .unwrap();
    assert!(pos.distance(Vec3::new(-0.6, 0.6, 0.0)) < 0.2);
    for _ in 0..1800 {
        g.tick();
    }
    assert!(
        g.world
            .get::<&native::game::Unit>(id)
            .unwrap()
            .position
            .distance(Vec3::new(0.4, 0., 0.))
            < 0.06
    );
    g.world.insert_one(id, native::game::Selected).unwrap();
    g.spawn_unit_archetype(Faction::Neutral, UnitKind::Mine, 0.0, 0.0);
    assert_eq!(g.order_attack_target(0.12, 0.0), 1);
    assert!(
        g.place_structure("vanguard_supply_depot", 0.65, -0.6)
            .is_accepted()
    );
    assert!(g.world.get::<&native::game::FlowTarget>(id).is_ok());
}

#[test]
fn queued_recruits_reserve_supply_until_cancelled_or_delivered() {
    let (mut g, hq) = base_with(500, 0);
    for _ in 0..2 {
        assert!(g.queue_production(hq, "vanguard_infantry").is_accepted());
    }
    assert_eq!(g.supply_remaining(), 1);
    assert_eq!(
        g.queue_production(hq, "vanguard_infantry").error(),
        Some(ProductionError::SupplyBlocked)
    );
    g.cancel_production(hq);
    assert_eq!(g.supply_remaining(), 3);
    g.tick_production(60.0);
    assert_eq!(g.supply_remaining(), 3);
}

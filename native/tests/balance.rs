//! Combat mechanics & RTS balance verification suite.
//!
//! Runs deterministic headless simulations of 1v1 duels, squad counter
//! matchups, armor mitigation, attack-rate differentiation, three-faction
//! battles, destroyed-building footprint cleanup, scripted wave marching,
//! and campaign opening viability.

use native::economy::Building;
use native::game::{CombatStats, GameState, Unit};

fn empty_arena() -> GameState {
    let mut g = GameState::new();
    g.clear_units();
    // Clear default terrain ridge so duels take place on flat open ground.
    for row in &mut g.map.grid {
        row.fill(true);
    }
    for row in &mut g.map.occupied {
        row.fill(false);
    }
    for row in &mut g.map.water {
        row.fill(false);
    }
    for row in &mut g.map.elevation {
        row.fill(0.0);
    }
    g
}

fn alive_count(g: &GameState, alliance: u8) -> usize {
    g.world
        .query::<&CombatStats>()
        .iter()
        .filter(|(_, s)| s.alliance == alliance && s.hp > 0.0)
        .count()
}

fn total_hp(g: &GameState, alliance: u8) -> f32 {
    g.world
        .query::<&CombatStats>()
        .iter()
        .filter(|(_, s)| s.alliance == alliance && s.hp > 0.0)
        .map(|(_, s)| s.hp)
        .sum()
}

fn step_seconds(g: &mut GameState, seconds: f32) {
    let ticks = (seconds * 60.0).round() as usize;
    for _ in 0..ticks {
        g.tick();
    }
}

#[test]
fn armor_mitigates_light_swarm_damage_with_minimum_floor() {
    let mut g = empty_arena();
    let tank = g.spawn_definition("vanguard_tank", 0.0, 0.0, None);
    let tank_max_hp = g.world.get::<&CombatStats>(tank).unwrap().max_hp;

    // 4 Crimson Mites (damage 5 vs Tank armor 5 => 1 damage per hit) swarm the Tank.
    for (x, y) in [(-0.08, 0.0), (0.08, 0.0), (0.0, -0.08), (0.0, 0.08)] {
        g.spawn_definition("swarm_mite", x, y, None);
    }

    step_seconds(&mut g, 15.0);

    assert_eq!(
        alive_count(&g, 1),
        0,
        "Ironclad Siege Tank should wipe out four light Mites"
    );
    let remaining_hp = g
        .world
        .get::<&CombatStats>(tank)
        .map(|s| s.hp)
        .unwrap_or(0.0);
    assert!(
        remaining_hp >= tank_max_hp * 0.70,
        "Armor 5 should shrug off Mite bites (1 dmg/hit); tank finished with {remaining_hp}/{tank_max_hp} HP"
    );
}

#[test]
fn attack_intervals_differ_between_fast_and_slow_units() {
    let mut fast_arena = empty_arena();
    let target_a = fast_arena.spawn_definition("vanguard_headquarters", 0.0, 0.0, None);
    fast_arena.spawn_definition("swarm_mite", 0.09, 0.0, None);
    // Disable HQ counterfire so we measure only Mite fire cadence.
    fast_arena
        .world
        .get::<&mut CombatStats>(target_a)
        .unwrap()
        .damage = 0.0;
    fast_arena
        .world
        .get::<&mut CombatStats>(target_a)
        .unwrap()
        .armor = 0.0;

    let mut slow_arena = empty_arena();
    let target_b = slow_arena.spawn_definition("vanguard_headquarters", 0.0, 0.0, None);
    slow_arena.spawn_definition("obsidian_colossus", 0.20, 0.0, None);
    slow_arena
        .world
        .get::<&mut CombatStats>(target_b)
        .unwrap()
        .damage = 0.0;
    slow_arena
        .world
        .get::<&mut CombatStats>(target_b)
        .unwrap()
        .armor = 0.0;

    // Over 6.0 seconds:
    // - Mite (interval 0.65s): fires ~10 shots (50 dmg).
    // - Colossus (interval 1.50s): fires ~5 shots (150 dmg).
    step_seconds(&mut fast_arena, 6.0);
    step_seconds(&mut slow_arena, 6.0);

    let mite_dmg_dealt = fast_arena
        .world
        .get::<&CombatStats>(target_a)
        .unwrap()
        .max_hp
        - fast_arena.world.get::<&CombatStats>(target_a).unwrap().hp;
    let colossus_dmg_dealt = slow_arena
        .world
        .get::<&CombatStats>(target_b)
        .unwrap()
        .max_hp
        - slow_arena.world.get::<&CombatStats>(target_b).unwrap().hp;

    let mite_shots = (mite_dmg_dealt / 5.0).round() as u32;
    let colossus_shots = (colossus_dmg_dealt / 30.0).round() as u32;

    assert!(
        (9..=11).contains(&mite_shots),
        "Mite (0.65s cooldown) should fire ~10 times in 6s, got {mite_shots} shots ({mite_dmg_dealt} dmg)"
    );
    assert!(
        (4..=6).contains(&colossus_shots),
        "Colossus (1.50s cooldown) should fire ~5 times in 6s, got {colossus_shots} shots ({colossus_dmg_dealt} dmg)"
    );
    assert!(
        mite_shots > colossus_shots,
        "Fast-attacking Mite ({mite_shots} shots) must fire strictly faster than slow Colossus ({colossus_shots} shots)"
    );
}

#[test]
fn infantry_beats_single_spawnling_but_loses_to_two() {
    // 1 Infantry vs 1 Spawnling at engagement distance (0.18 -> Infantry shoots first as Spawnling closes)
    let mut duel_1v1 = empty_arena();
    duel_1v1.spawn_definition("vanguard_infantry", -0.09, 0.0, None);
    duel_1v1.spawn_definition("swarm_spawnling", 0.09, 0.0, None);
    step_seconds(&mut duel_1v1, 15.0);
    assert_eq!(
        alive_count(&duel_1v1, 0),
        1,
        "Infantry should beat a lone Spawnling"
    );
    assert_eq!(alive_count(&duel_1v1, 1), 0);

    // 1 Infantry vs 2 Spawnlings at melee/close range -> Swarm numbers overwhelm lone Infantry
    let mut duel_1v2 = empty_arena();
    duel_1v2.spawn_definition("vanguard_infantry", -0.06, 0.0, None);
    duel_1v2.spawn_definition("swarm_spawnling", 0.06, -0.04, None);
    duel_1v2.spawn_definition("swarm_spawnling", 0.06, 0.04, None);
    step_seconds(&mut duel_1v2, 15.0);
    assert_eq!(
        alive_count(&duel_1v2, 0),
        0,
        "Two Spawnlings closing on a lone Infantry should overwhelm it"
    );
    assert!(alive_count(&duel_1v2, 1) >= 1);
}

#[test]
fn tech_weapon_counters_heavy_obsidian_armor_better_than_infantry() {
    // Two Vanguard Infantry vs one Obsidian Warden (armor 5 reduces infantry 11 -> 6 dmg)
    let mut inf_test = empty_arena();
    inf_test.spawn_definition("vanguard_infantry", -0.14, -0.04, None);
    inf_test.spawn_definition("vanguard_infantry", -0.14, 0.04, None);
    inf_test.spawn_definition("obsidian_warden", 0.08, 0.0, None);
    step_seconds(&mut inf_test, 22.0);
    let warden_hp_vs_inf = total_hp(&inf_test, 2);

    // Two Tech Weapons vs one Obsidian Warden (22 dmg - 5 armor = 17 dmg at 0.33 sniper range)
    let mut tech_test = empty_arena();
    tech_test.spawn_definition("vanguard_tech_weapon", -0.18, -0.04, None);
    tech_test.spawn_definition("vanguard_tech_weapon", -0.18, 0.04, None);
    tech_test.spawn_definition("obsidian_warden", 0.12, 0.0, None);
    step_seconds(&mut tech_test, 22.0);
    let warden_hp_vs_tech = total_hp(&tech_test, 2);

    assert_eq!(
        alive_count(&tech_test, 2),
        0,
        "Two anti-armor Tech Weapons should destroy an Obsidian Warden"
    );
    assert!(
        alive_count(&tech_test, 0) >= 1,
        "At least one Tech Weapon should survive focusing down a Warden"
    );
    assert!(
        warden_hp_vs_tech < warden_hp_vs_inf
            || alive_count(&tech_test, 0) > alive_count(&inf_test, 0),
        "Tech Weapons must outperform basic Infantry against heavy Obsidian armor (warden HP left: tech={warden_hp_vs_tech}, inf={warden_hp_vs_inf})"
    );
}

#[test]
fn late_game_tiers_paladin_beats_ravager_and_two_tanks_defeat_colossus() {
    // Solar Paladin vs Crimson Ravager
    let mut hero_duel = empty_arena();
    hero_duel.spawn_definition("vanguard_paladin", -0.10, 0.0, None);
    hero_duel.spawn_definition("swarm_ravager", 0.10, 0.0, None);
    step_seconds(&mut hero_duel, 18.0);
    assert_eq!(
        alive_count(&hero_duel, 0),
        1,
        "Solar Paladin should defeat a Crimson Ravager 1v1"
    );
    assert_eq!(alive_count(&hero_duel, 1), 0);

    // Single Tank vs Obsidian Colossus (Colossus is an apex boss unit and wins 1v1)
    let mut boss_1v1 = empty_arena();
    boss_1v1.spawn_definition("vanguard_tank", -0.12, 0.0, None);
    boss_1v1.spawn_definition("obsidian_colossus", 0.12, 0.0, None);
    step_seconds(&mut boss_1v1, 25.0);
    assert_eq!(
        alive_count(&boss_1v1, 2),
        1,
        "Apex Obsidian Colossus should win a 1v1 against a single Tank"
    );
    assert_eq!(alive_count(&boss_1v1, 0), 0);

    // Two Tanks vs Obsidian Colossus -> Tanks prevail cleanly
    let mut boss_2v1 = empty_arena();
    boss_2v1.spawn_definition("vanguard_tank", -0.14, -0.05, None);
    boss_2v1.spawn_definition("vanguard_tank", -0.14, 0.05, None);
    boss_2v1.spawn_definition("obsidian_colossus", 0.12, 0.0, None);
    step_seconds(&mut boss_2v1, 25.0);
    assert_eq!(
        alive_count(&boss_2v1, 2),
        0,
        "Two Ironclad Siege Tanks should defeat an Obsidian Colossus"
    );
    assert!(alive_count(&boss_2v1, 0) >= 1);
}

#[test]
fn crimson_swarm_and_obsidian_order_fight_each_other_in_three_faction_combat() {
    let mut g = empty_arena();
    // No Vanguard units at all — pure Crimson Swarm (1) vs Obsidian Order (2) skirmish!
    g.spawn_definition("swarm_ravager", -0.14, 0.0, None);
    g.spawn_definition("swarm_spawnling", -0.16, 0.06, None);
    g.spawn_definition("swarm_spawnling", -0.16, -0.06, None);

    g.spawn_definition("obsidian_warden", 0.14, 0.0, None);
    g.spawn_definition("obsidian_sentinel", 0.16, 0.06, None);

    let swarm_start = total_hp(&g, 1);
    let obsidian_start = total_hp(&g, 2);

    step_seconds(&mut g, 28.0);

    let swarm_end = total_hp(&g, 1);
    let obsidian_end = total_hp(&g, 2);

    assert!(
        swarm_end < swarm_start,
        "Obsidian Order must actively engage and damage Crimson Swarm ({swarm_end} vs {swarm_start})"
    );
    assert!(
        obsidian_end < obsidian_start,
        "Crimson Swarm must actively engage and damage Obsidian Order ({obsidian_end} vs {obsidian_start})"
    );
    assert!(
        alive_count(&g, 1) == 0 || alive_count(&g, 2) == 0,
        "Three-faction skirmish should fight to a decisive outcome"
    );
}

#[test]
fn destroyed_structure_releases_its_occupied_footprint_cells() {
    let mut g = empty_arena();
    let tower = g.spawn_definition(
        "obsidian_tower",
        0.0,
        0.0,
        Some(Building::new("obsidian_tower")),
    );
    let (cx, cy) = g.world_to_grid(glam::Vec3::ZERO);
    assert!(
        g.map.occupied[cx as usize][cy as usize],
        "Living structure must mark its center grid cell occupied"
    );

    // Put a pair of Tanks right next to the tower and weaken the tower so it falls in combat.
    g.world.get::<&mut CombatStats>(tower).unwrap().hp = 20.0;
    g.spawn_definition("vanguard_tank", -0.18, 0.0, None);
    g.spawn_definition("vanguard_tank", -0.18, 0.06, None);

    step_seconds(&mut g, 2.0);

    assert_eq!(alive_count(&g, 2), 0, "Tower should be destroyed in combat");
    assert!(
        !g.map.occupied[cx as usize][cy as usize],
        "Destroyed structure must clear its occupied cells so units do not hit invisible walls"
    );
}

#[test]
fn scripted_mission_wave_marches_toward_player_forces() {
    let mut g = GameState::new();
    g.clear_units();
    g.load_mission("mission_1_siege_of_iron_pass")
        .expect("mission 1 loads");

    // The enemy base trains this wave from gold its own haulers delivered, so
    // it arrives after the t=30s call-up rather than exactly on it.
    let hostiles = |g: &GameState| -> std::collections::HashSet<hecs::Entity> {
        g.world
            .query::<(&Unit, &CombatStats)>()
            .iter()
            .filter(|(_, (u, s))| s.alliance == 1 && s.damage > 0.0 && u.speed > 0.0)
            .map(|(id, _)| id)
            .collect()
    };
    let spent = |g: &GameState| -> u32 {
        g.world
            .query::<&native::world::Base>()
            .iter()
            .map(|(_, b)| b.spent)
            .sum()
    };
    step_seconds(&mut g, 29.9);
    let (garrison, spent_before) = (hostiles(&g), spent(&g));
    let mut wave = std::collections::HashSet::new();
    for _ in 0..30 {
        step_seconds(&mut g, 1.0);
        wave = hostiles(&g).difference(&garrison).copied().collect();
        if !wave.is_empty() {
            break;
        }
    }
    assert!(
        spent(&g) > spent_before,
        "the enemy base must pay for its wave"
    );
    let wave_units: Vec<(hecs::Entity, glam::Vec3)> = wave
        .iter()
        .map(|id| (*id, g.world.get::<&Unit>(*id).unwrap().position))
        .collect();
    assert!(
        !wave_units.is_empty(),
        "Mission 1 Wave 1 should be fielded within 30s of its call-up"
    );

    // Find the centroid of the player's starting camp.
    let player_positions: Vec<glam::Vec3> = g
        .world
        .query::<(&Unit, &CombatStats)>()
        .iter()
        .filter(|(_, (_, s))| s.alliance == 0 && s.hp > 0.0)
        .map(|(_, (u, _))| u.position)
        .collect();
    let player_center =
        player_positions.iter().copied().sum::<glam::Vec3>() / player_positions.len() as f32;

    let initial_avg_dist = wave_units
        .iter()
        .map(|(_, pos)| (*pos - player_center).length())
        .sum::<f32>()
        / wave_units.len() as f32;

    // Step 12 seconds and confirm the wave actually marched across the map toward the player!
    step_seconds(&mut g, 12.0);

    let current_positions: Vec<glam::Vec3> = wave_units
        .iter()
        .filter_map(|(id, _)| g.world.get::<&Unit>(*id).ok().map(|u| u.position))
        .collect();
    let final_avg_dist = if current_positions.is_empty() {
        0.0
    } else {
        current_positions
            .iter()
            .map(|pos| (*pos - player_center).length())
            .sum::<f32>()
            / current_positions.len() as f32
    };

    assert!(
        final_avg_dist < initial_avg_dist - 0.15,
        "Scripted wave should march toward the player base (start dist {initial_avg_dist:.3} -> after 12s {final_avg_dist:.3})"
    );
}

#[test]
fn starting_forces_across_all_ten_missions_survive_opening_window() {
    let missions: Vec<String> = native::missions::catalogue()
        .built_in()
        .into_iter()
        .map(|m| m.id)
        .collect();
    assert_eq!(missions.len(), 10);

    for mission_id in missions {
        let mut g = GameState::new();
        g.clear_units();
        g.load_mission(&mission_id)
            .unwrap_or_else(|e| panic!("mission {mission_id} failed to load: {e}"));

        let initial_player = alive_count(&g, 0);
        // Let the opening 15 seconds play out untouched (player reading briefing/setting up eco).
        step_seconds(&mut g, 15.0);
        let after_15s = alive_count(&g, 0);

        assert!(
            after_15s > 0 && after_15s >= initial_player.saturating_sub(2),
            "Mission {mission_id} must not wipe the player during the opening 15s (started {initial_player}, left {after_15s})"
        );
    }
}

#[test]
fn mission_3_starting_bastion_repels_wave_1_without_losing_hq() {
    let mut g = GameState::new();
    g.clear_units();
    g.load_mission("mission_3_hold_the_line")
        .expect("mission 3 loads");

    // Let Wave 1 spawn at t=20s and assault the fortified river ridge for 20s.
    step_seconds(&mut g, 40.0);

    let hq_alive = g
        .world
        .query::<(&Building, &CombatStats)>()
        .iter()
        .any(|(_, (b, s))| b.def_id == "vanguard_headquarters" && s.hp > 0.0);
    assert!(
        hq_alive,
        "Mission 3's starting garrison & tower should withstand Wave 1 without losing the HQ"
    );
    assert!(
        alive_count(&g, 0) >= 6,
        "Mission 3's fortified starting perimeter should comfortably survive Wave 1 (left {})",
        alive_count(&g, 0)
    );
}

#[test]
fn combat_and_orders_emit_vfx_bursts_pings_flashes_and_audio_events() {
    let mut g = empty_arena();
    let tank = g.spawn_definition("vanguard_tank", -0.10, 0.0, None);
    let mite = g.spawn_definition("swarm_mite", 0.05, 0.0, None);

    // Select the tank and issue an attack-move order -> should emit an OrderPing & audio cue.
    g.select_at(-0.10, 0.0);
    let ordered = g.order_attack_move(0.10, 0.0);
    assert_eq!(ordered, 1);
    assert!(
        !g.order_pings.is_empty(),
        "attack-move order should spawn a ground confirmation ping"
    );
    let order_audio = g.drain_audio_events_json();
    assert!(
        order_audio.contains("order_attack"),
        "expected order_attack cue, got {order_audio}"
    );
    assert_eq!(
        g.drain_audio_events_json(),
        "[]",
        "draining audio events twice must return empty"
    );

    // Tick once -> both fire, hit flashes are applied, weapon_fire audio queued.
    g.tick();
    assert!(
        g.world.get::<&native::game::HitFlash>(mite).is_ok()
            || g.world.get::<&native::game::HitFlash>(tank).is_ok(),
        "damaged unit must carry a HitFlash component"
    );
    let fire_audio = g.drain_audio_events_json();
    assert!(
        fire_audio.contains("weapon_fire"),
        "expected weapon_fire cue, got {fire_audio}"
    );

    // Step until the mite dies -> should emit a CombatBurst explosion and unit_death audio cue.
    let mut saw_burst = false;
    let mut saw_death_audio = false;
    for _ in 0..180 {
        g.tick();
        if !g.bursts.is_empty() {
            saw_burst = true;
        }
        let batch = g.drain_audio_events_json();
        if batch.contains("unit_death") {
            saw_death_audio = true;
        }
        if saw_burst && saw_death_audio {
            break;
        }
    }
    assert!(saw_burst, "unit death must spawn a CombatBurst explosion");
    assert!(
        saw_death_audio,
        "unit death must emit a unit_death audio cue"
    );
}

#[test]
fn fog_of_war_reveals_within_sight_and_retains_explored_memory() {
    let mut g = empty_arena();
    let scout = g.spawn_definition("vanguard_scout", -0.60, -0.60, None);
    g.set_fog_of_war(true);

    assert!(
        g.is_visible_to_player(glam::Vec3::new(-0.60, -0.60, 0.0)),
        "scout's own tile must be in active sight"
    );
    assert!(
        !g.is_explored_by_player(glam::Vec3::new(0.75, 0.75, 0.0)),
        "far opposite corner must start unexplored"
    );

    // Move scout to the far corner and recompute vision.
    g.world.get::<&mut Unit>(scout).unwrap().position = glam::Vec3::new(0.75, 0.75, 0.0);
    g.recompute_visibility();

    assert!(
        g.is_visible_to_player(glam::Vec3::new(0.75, 0.75, 0.0)),
        "scout's new location must now be in active sight"
    );
    assert!(
        !g.is_visible_to_player(glam::Vec3::new(-0.60, -0.60, 0.0)),
        "vacated tile should no longer have active sight"
    );
    assert!(
        g.is_explored_by_player(glam::Vec3::new(-0.60, -0.60, 0.0)),
        "vacated tile must remain explored (fog memory)"
    );
}

#[test]
fn signature_abilities_splash_aura_paladin_heal_and_worker_repair() {
    // 1. Tank splash damage hits a second adjacent hostile on the very first shot.
    let mut splash_arena = empty_arena();
    splash_arena.spawn_definition("vanguard_tank", -0.18, 0.0, None);
    let primary = splash_arena.spawn_definition("swarm_broodling", 0.04, 0.0, None);
    let bystander = splash_arena.spawn_definition("swarm_broodling", 0.09, 0.02, None);
    let start_hp = splash_arena
        .world
        .get::<&CombatStats>(bystander)
        .unwrap()
        .hp;
    splash_arena.tick();
    let primary_hp = splash_arena.world.get::<&CombatStats>(primary).unwrap().hp;
    let bystander_hp = splash_arena
        .world
        .get::<&CombatStats>(bystander)
        .unwrap()
        .hp;
    assert!(primary_hp < start_hp, "tank should damage primary target");
    assert!(
        bystander_hp < start_hp,
        "tank shell splash must damage adjacent hostile ({bystander_hp} vs {start_hp})"
    );

    // 2. Vanguard Commander +20% aura increases nearby Infantry shot damage.
    let mut no_aura = empty_arena();
    no_aura.spawn_definition("vanguard_infantry", -0.12, 0.0, None);
    let t_no = no_aura.spawn_definition("obsidian_sentinel", 0.06, 0.0, None);
    no_aura.tick();
    let dmg_no_aura = no_aura.world.get::<&CombatStats>(t_no).unwrap().max_hp
        - no_aura.world.get::<&CombatStats>(t_no).unwrap().hp;

    let mut with_aura = empty_arena();
    with_aura.spawn_definition("vanguard_infantry", -0.12, 0.0, None);
    with_aura.spawn_definition("vanguard_commander", -0.34, 0.0, None); // within 0.26 of infantry, out of range of target (0.40 > 0.25)
    let t_yes = with_aura.spawn_definition("obsidian_sentinel", 0.06, 0.0, None);
    with_aura.tick();
    let dmg_with_aura = with_aura.world.get::<&CombatStats>(t_yes).unwrap().max_hp
        - with_aura.world.get::<&CombatStats>(t_yes).unwrap().hp;
    assert!(
        dmg_with_aura > dmg_no_aura,
        "Commander aura must boost nearby Infantry damage ({dmg_with_aura} vs {dmg_no_aura})"
    );

    // 3. Solar Paladin radiant heal pulse heals wounded ally within 4 seconds.
    let mut heal_arena = empty_arena();
    heal_arena.spawn_definition("vanguard_paladin", 0.0, 0.0, None);
    let wounded = heal_arena.spawn_definition("vanguard_infantry", 0.12, 0.0, None);
    heal_arena
        .world
        .get::<&mut CombatStats>(wounded)
        .unwrap()
        .hp = 40.0;
    step_seconds(&mut heal_arena, 4.1);
    let healed_hp = heal_arena.world.get::<&CombatStats>(wounded).unwrap().hp;
    assert!(
        healed_hp >= 57.5,
        "Paladin heal pulse should heal wounded ally by +18 HP (got {healed_hp})"
    );

    // 4. Idle Harvester repairs adjacent damaged friendly building.
    let mut repair_arena = empty_arena();
    let hq = repair_arena.spawn_definition(
        "vanguard_headquarters",
        0.0,
        0.0,
        Some(Building::new("vanguard_headquarters")),
    );
    repair_arena.world.get::<&mut CombatStats>(hq).unwrap().hp = 200.0;
    repair_arena.spawn_definition("vanguard_worker", 0.14, 0.0, None);
    step_seconds(&mut repair_arena, 2.0);
    let repaired_hp = repair_arena.world.get::<&CombatStats>(hq).unwrap().hp;
    assert!(
        repaired_hp >= 218.0,
        "Idle worker adjacent to damaged HQ should repair it (got {repaired_hp})"
    );
}

#[test]
fn skirmish_ai_spawns_raiding_waves_and_control_groups_recall_live_units() {
    let mut g = empty_arena();
    let u1 = g.spawn_definition("vanguard_infantry", -0.60, -0.60, None);
    let u2 = g.spawn_definition("vanguard_tank", -0.52, -0.60, None);
    let enemy_hive =
        g.spawn_definition("swarm_hive", 0.65, 0.65, Some(Building::new("swarm_hive")));

    // Control group recall selects exact live player entities and ignores enemy IDs.
    let selected = g.select_entity_ids(&[
        u1.to_bits().get(),
        u2.to_bits().get(),
        enemy_hive.to_bits().get(),
    ]);
    assert_eq!(
        selected, 2,
        "control group must select only player-owned live units"
    );

    // Autonomous Skirmish AI wave director spawns WaveRaiders at t = 22s.
    g.skirmish_ai_enabled = true;
    let hostiles_before = alive_count(&g, 1);
    step_seconds(&mut g, 22.5);
    let hostiles_after = alive_count(&g, 1);
    assert!(
        hostiles_after > hostiles_before,
        "Skirmish AI should spawn escalating enemy waves ({hostiles_before} -> {hostiles_after})"
    );
    assert!(
        g.last_alert_pos.is_some(),
        "Skirmish AI wave spawn should record a battlefield alert coordinate"
    );
}

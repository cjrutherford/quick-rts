//! Unit chatter: per-faction order cues and text barks are presentation data.

use native::content::{FactionId, content};
use native::game::{GameState, Selected};

fn arena() -> GameState {
    let mut g = GameState::new();
    g.clear_units();
    for row in &mut g.map.grid {
        row.fill(true);
    }
    for row in &mut g.map.occupied {
        row.fill(false);
    }
    g
}

/// Spawn and select directly: `select_at` only picks the player's own units,
/// and the point here is the voice of every faction.
fn spawn_selected(g: &mut GameState, def: &'static str, x: f32, y: f32) {
    let e = g.spawn_definition(def, x, y, None);
    g.world.insert_one(e, Selected).unwrap();
}

fn drain(g: &mut GameState) -> Vec<serde_json::Value> {
    serde_json::from_str(&g.drain_audio_events_json()).unwrap()
}

fn first_of(events: &[serde_json::Value], kind: &str) -> serde_json::Value {
    events
        .iter()
        .find(|e| e["kind"] == kind)
        .unwrap_or_else(|| panic!("no {kind} event in {events:?}"))
        .clone()
}

#[test]
fn stop_and_hold_emit_distinct_voiced_cues() {
    let mut g = arena();
    spawn_selected(&mut g, "swarm_mite", 0.0, 0.0);

    assert_eq!(g.order_stop(), 1);
    let ev = drain(&mut g);
    let stop = first_of(&ev, "order_stop");
    assert_eq!(stop["voice"], "swarm");
    assert_eq!(stop["unit"], "swarm_mite");
    assert!(ev.iter().all(|e| e["kind"] != "order_hold"));

    assert_eq!(g.order_hold(), 1);
    let ev = drain(&mut g);
    let hold = first_of(&ev, "order_hold");
    assert_eq!(hold["voice"], "swarm");
    assert!(ev.iter().all(|e| e["kind"] != "order_stop"));
}

#[test]
fn move_attack_and_gather_carry_the_leading_units_voice() {
    let mut g = arena();
    spawn_selected(&mut g, "obsidian_sentinel", 0.0, 0.0);
    g.move_selected(0.3, 0.3);
    let mv = first_of(&drain(&mut g), "order_move");
    assert_eq!(mv["voice"], "obsidian");
    assert_eq!(mv["unit"], "obsidian_sentinel");

    g.order_attack_move(0.2, 0.2);
    let atk = first_of(&drain(&mut g), "order_attack");
    assert_eq!(atk["voice"], "obsidian");

    let mut g = arena();
    spawn_selected(&mut g, "vanguard_worker", -0.3, 0.0);
    g.spawn_definition("gold_mine", 0.3, 0.0, None);
    g.move_selected(0.3, 0.0);
    let ev = drain(&mut g);
    let gather = first_of(&ev, "order_gather");
    assert_eq!(gather["voice"], "vanguard");
    assert_eq!(gather["unit"], "vanguard_worker");
    assert!(ev.iter().all(|e| e["kind"] != "order_move"));
}

#[test]
fn non_order_cues_omit_voice_fields() {
    let mut g = arena();
    g.push_audio("radio_message", 0, false);
    let ev = drain(&mut g);
    assert!(ev[0].get("voice").is_none());
    assert!(ev[0].get("unit").is_none());
}

#[test]
fn every_faction_unit_has_barks_and_only_workers_gather() {
    let c = content();
    for d in c.all() {
        let in_faction = matches!(
            d.faction,
            FactionId::Vanguard | FactionId::CrimsonSwarm | FactionId::ObsidianOrder
        );
        // Prospectors belong to enemy bases and upgrades are research, so
        // neither ever takes a player's order.
        let never_ordered = matches!(
            d.id.as_str(),
            "swarm_hauler" | "obsidian_hauler" | "vanguard_plating" | "vanguard_optics"
        );
        if d.immobile || !in_faction || never_ordered {
            continue;
        }
        for key in ["move", "attack", "stop", "hold", "select"] {
            let lines = d
                .barks
                .get(key)
                .unwrap_or_else(|| panic!("{} lacks {key}", d.id));
            assert!(lines.len() >= 3, "{} {key} needs 3+ lines", d.id);
            assert!(lines.iter().all(|l| !l.trim().is_empty()));
        }
        assert_eq!(
            d.barks.contains_key("gather"),
            matches!(d.role, native::content::Role::Worker),
            "gather barks are for workers only: {}",
            d.id
        );
    }
}

#[test]
fn barks_are_optional_when_parsing_definitions() {
    let c = content();
    let mut v = serde_json::to_value(c.get("gold_mine").unwrap()).unwrap();
    assert!(v.get("barks").is_none(), "empty barks are not serialised");
    v.as_object_mut().unwrap().remove("barks");
    let parsed: native::content::UnitDefinition = serde_json::from_value(v).unwrap();
    assert!(parsed.barks.is_empty());
}

#[test]
fn first_contact_is_audible_at_high_zoom_and_rearms_after_quiet() {
    let mut g = arena();
    g.set_camera(-0.75, -0.75, 8.0);
    g.spawn_definition("vanguard_infantry", 0.65, 0.65, None);
    g.spawn_definition("swarm_ravager", 0.70, 0.65, None);
    g.tick();
    let events = drain(&mut g);
    assert_eq!(first_of(&events, "engaged")["unit"], "vanguard_infantry");
    assert!(first_of(&events, "weapon_fire")["gain"].as_f64().unwrap() >= 0.21);
    for _ in 0..90 {
        g.tick();
    }
    let sustained = drain(&mut g);
    first_of(&sustained, "weapon_fire");
    assert!(sustained.iter().all(|e| e["kind"] != "engaged"));
    g.tick_count += 360;
    for _ in 0..90 {
        g.tick();
    }
    first_of(&drain(&mut g), "engaged");
}

#[test]
fn rival_factions_fighting_do_not_report_player_contact() {
    let mut g = arena();
    g.spawn_definition("obsidian_sentinel", 0.0, 0.0, None);
    g.spawn_definition("swarm_ravager", 0.05, 0.0, None);
    g.tick();
    let events = drain(&mut g);
    first_of(&events, "weapon_fire");
    assert!(events.iter().all(|e| e["kind"] != "engaged"));
}

#[test]
fn incoming_hits_are_audible_without_revealing_hidden_shooters() {
    use native::game::CombatStats;
    let mut g = arena();
    let player = g.spawn_definition("vanguard_supply_truck", -0.15, 0.0, None);
    for x in [0.60, 0.65] {
        let enemy = g.spawn_definition("obsidian_colossus", x, 0.0, None);
        g.world.get::<&mut CombatStats>(enemy).unwrap().attack_range = 1.0;
    }
    g.set_fog_of_war(true);
    g.set_camera(0.0, 0.0, 2.0);
    let before = g.world.get::<&CombatStats>(player).unwrap().hp;
    g.tick();
    assert!(g.world.get::<&CombatStats>(player).unwrap().hp < before);
    let cues = drain(&mut g);
    assert!(!cues.iter().any(|e| e["kind"] == "weapon_fire"));
    let mut hits = cues.iter().filter(|e| e["kind"] == "weapon_impact");
    let hit = hits.next().unwrap();
    assert_eq!(hit["alliance"], 0);
    assert!(hit["pan"].as_f64().unwrap() < 0.0);
    assert!(
        hits.next().is_none(),
        "overlapping strikes should be mixed once"
    );
}

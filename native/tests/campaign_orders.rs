//! Campaign acceptance runs. Only player orders change the simulation.
use native::{
    economy::Building,
    game::{CombatStats, DefinitionRef, GameState, GameStatus, Unit},
    missions,
};
const GOALS: [(f32, f32); 10] = [
    (-0.2, 0.1),
    (0.85, 0.1),
    (-0.34, -0.34),
    (0.05, 0.05),
    (-0.1, 0.0),
    (-0.15, 0.),
    (0.8, 0.04),
    (0., 0.),
    (0.22, 0.22),
    (0., 0.),
];
// Gather and train every three seconds, regroup every nine, then sweep the
// known bases once the capture is locked. No reading hidden enemy positions.
fn play(i: usize, gather: bool) -> GameStatus {
    let mut g = GameState::new();
    assert!(g.load_campaign_mission(i));
    g.set_fog_of_war(true);
    let m = &missions::catalogue().all()[i];
    let mine = m
        .resources
        .iter()
        .find(|r| r.def_id == "gold_mine")
        .unwrap();
    let mut goal = GOALS[i];
    let mut sec: usize = 0;
    let mut trained = 0;
    let mut depots = 0;
    while sec < 1250 && g.check_game_status() == GameStatus::Playing {
        if sec.is_multiple_of(3) {
            let mut army = vec![];
            let mut workers = vec![];
            let mut factories = vec![];
            for (id, (s, d)) in g.world.query::<(&CombatStats, &DefinitionRef)>().iter() {
                if s.alliance != 0 {
                    continue;
                }
                if g.world.get::<&Building>(id).is_ok() {
                    if matches!(d.0, "vanguard_headquarters" | "vanguard_barracks") {
                        factories.push(id)
                    }
                } else if d.0 == "vanguard_worker" {
                    workers.push(id.to_bits().get())
                } else {
                    army.push(id.to_bits().get())
                }
            }
            if i == 9 && gather && sec == 0 {
                assert!(
                    g.place_structure("vanguard_refinery", 0.66, -0.78)
                        .is_accepted()
                );
            }
            if sec == 0 && gather {
                g.select_entity_ids(&workers);
                g.order_attack_target(mine.x, mine.y);
            }
            // In the finale defend the Crown through the convergence before
            // splitting off to clear the flanks. Mission 9 lists spending first.
            let p = &g.mission.as_ref().unwrap().progress;
            // Deliver first, then send the escort up to the second receiver.
            if i == 1 && p[1].complete {
                goal = (0.23, 0.71);
            }
            // Light the ford beacons sequentially before regrouping at base.
            if i == 2 {
                goal = if !p[2].complete {
                    (-0.62, 0.21)
                } else if p[1].complete && !p[3].complete {
                    (0.59, -0.33)
                } else {
                    GOALS[i]
                };
            }
            if sec > 0
                && (i != 9 || sec >= 120)
                && matches!(i, 3 | 4 | 5 | 7 | 8 | 9)
                && p[usize::from(i == 8)].complete
            {
                let route: &[(f32, f32)] = match i {
                    5 => &[(0.76, -0.14), (0.68, 0.62)],
                    7 => &[(-0.56, 0.74), (0.76, 0.22), (0., -0.34)],
                    8 => &[(0.46, 0.72), (0.72, 0.46), (0.72, 0.72)],
                    9 => &[(-0.44, 0.44), (-0.72, 0.72), (0.45, 0.36), (0.72, 0.72)],
                    _ => &[(0.72, 0.7)],
                };
                goal = route[(sec / (14.0 * g.field_scale) as usize) % route.len()];
            }
            // Follow the currently signalled phase. Send one engineer with the
            // escort while the remaining workers continue supplying the base.
            let route: &[usize] = match i {
                0 => &[3],
                1 => &[2, 4, 5],
                2 => &[5, 6],
                3 => &[3, 4, 5],
                4 => &[3, 4, 5],
                5 => &[3, 4, 5, 6, 7],
                6 => &[3, 4, 5, 6],
                7 => &[3, 4, 5, 6],
                8 => &[3, 4, 5, 6, 7],
                _ => &[3, 4, 5, 6, 7, 8],
            };
            let phase = route
                .iter()
                .copied()
                .find(|&j| !p[j].complete && p[j].detail != "waiting");
            let mut engineer = false;
            if let Some(j) = phase
                && (i != 1 || p[1].complete)
                && (i != 5 || p[0].complete)
                && let missions::Objective::Reach { x, y, .. } = m.objectives[j]
            {
                goal = (x, y);
                engineer = i == 6 && j <= 4;
            }
            if engineer && let Some(worker) = workers.first() {
                army.push(*worker);
            }
            if i == 6 && phase.is_none() && !p[0].complete {
                goal = GOALS[i];
            }
            if (g.supply_remaining() < 3 || sec == 0) && depots < 3 {
                for (x, y) in [
                    (-0.28, -0.32),
                    (-0.24, -0.86),
                    (-0.88, -0.1),
                    (-0.12, -0.42),
                    (0.51, -0.86),
                    (-0.85, -0.86),
                ] {
                    if g.place_structure("vanguard_supply_depot", x, y)
                        .is_accepted()
                    {
                        depots += 1;
                        break;
                    }
                }
            }
            for id in factories {
                g.set_rally_point(id, goal.0, goal.1);
                let unit = if i >= 8 && g.player_aether >= 75 {
                    if g.world.get::<&Building>(id).unwrap().def_id == "vanguard_headquarters" {
                        "vanguard_paladin"
                    } else {
                        "vanguard_tank"
                    }
                } else {
                    "vanguard_infantry"
                };
                if g.queue_production(id, unit).is_accepted() {
                    trained += 1
                }
            }
            if sec.is_multiple_of(9) {
                g.select_entity_ids(&army);
                if i == 0 && phase.is_none() {
                    g.order_attack_target(goal.0, goal.1);
                } else {
                    g.order_attack_move(goal.0, goal.1);
                }
            }
        }
        for _ in 0..60 {
            g.tick();
            if g.check_game_status() != GameStatus::Playing {
                break;
            }
        }
        sec += 1;
    }
    let status = g.check_game_status();
    let left = g
        .world
        .query::<&CombatStats>()
        .iter()
        .filter(|(_, s)| s.alliance == 0)
        .count();
    eprintln!(
        "M{} gather={gather} {status:?} {sec}s trained={trained} left={left} spent={} {:?}",
        i + 1,
        g.player_gold_spent,
        g.mission
            .as_ref()
            .unwrap()
            .progress
            .iter()
            .map(|p| &p.detail)
            .collect::<Vec<_>>()
    );
    if status == GameStatus::Playing {
        for (_, (u, s, d)) in g
            .world
            .query::<(&Unit, &CombatStats, &DefinitionRef)>()
            .iter()
            .filter(|(_, (_, s, _))| matches!(s.alliance, 1 | 2))
            .take(5)
        {
            eprintln!(
                "{} {} {:.2} {:.2}",
                s.alliance, d.0, u.position.x, u.position.y
            )
        }
    }
    status
}
#[test]
fn campaign_orders() {
    assert_eq!(missions::catalogue().all().len(), GOALS.len());
    let mut failed = vec![];
    for i in 0..GOALS.len() {
        if play(i, true) != GameStatus::Victory {
            failed.push(i + 1)
        }
    }
    assert!(failed.is_empty(), "{failed:?}");
}
#[test]
fn opening_budget() {
    // A player can still give tactical orders and spend the starting treasury.
    // The later waves should punish skipping the economy across the whole act.
    let wins = (0..GOALS.len())
        .filter(|&i| play(i, false) == GameStatus::Victory)
        .collect::<Vec<_>>();
    assert!(
        wins.iter().filter(|&&i| i >= 5).count() < 3,
        "too many Act II wins without gathering: {wins:?}"
    );
}

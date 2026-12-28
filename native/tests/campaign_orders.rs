//! Campaign acceptance runs. Only player orders change the simulation.
use native::{
    economy::Building,
    game::{CombatStats, DefinitionRef, GameState, GameStatus, Unit},
    missions,
};
const GOALS: [(f32, f32); 10] = [
    (-0.2, 0.1),
    (0.78, 0.1),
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
    let home = m
        .spawns
        .iter()
        .find(|s| s.def_id == "vanguard_headquarters")
        .unwrap();
    let mut towers = 0;
    let defend = matches!(i, 1 | 2 | 3 | 6 | 7 | 9);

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
                5 => &[3, 4, 5, 6, 7, 2],
                6 => &[3, 4, 5, 6],
                7 => &[1, 2, 3, 4],
                8 => &[3, 4, 5, 6, 7, 2],
                _ => &[3, 4, 5, 6, 7, 2, 8],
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
                goal = if i == 0
                    && let Some(id) = g.theater.truck
                {
                    let pos = g.world.get::<&Unit>(id).unwrap().position;
                    (pos.x, pos.y)
                } else {
                    (x, y)
                };
                engineer = i == 6 && j <= 4;
            }
            if engineer && let Some(worker) = workers.first() {
                army.push(*worker);
            }
            if i == 6 && phase.is_none() && !p[0].complete {
                goal = GOALS[i];
            }
            // The column leaves headquarters exposed on long crossings.
            // Build overlapping fields of fire on the approaches to dispatch.
            if defend && towers < 5 && g.player_gold >= 140 {
                for (dx, dy) in [
                    (0., 0.13),
                    (0.13, 0.),
                    (-0.13, 0.),
                    (0.10, 0.10),
                    (-0.10, 0.10),
                    (0.10, -0.10),
                    (-0.10, -0.10),
                    (0., -0.13),
                    (0.18, 0.08),
                ] {
                    if g.place_structure("vanguard_tower", home.x + dx, home.y + dy)
                        .is_accepted()
                    {
                        towers += 1;
                        break;
                    }
                }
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
                if defend && towers < 4 && g.player_gold < 230 && sec < 60 {
                    continue;
                }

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
            // Keep a response squad near dispatch during the long pushes.
            // Intercept only contacts spotted within sight of our own buildings.
            if gather && (matches!(i, 1 | 3) || (i == 9 && sec >= 300)) {
                let h = glam::Vec3::new(home.x, home.y, 0.);
                let mut responders: Vec<_> = g
                    .world
                    .query::<(&Unit, &CombatStats, &DefinitionRef)>()
                    .iter()
                    .filter(|(_, (_, s, d))| {
                        s.alliance == 0
                            && (d.0 == "vanguard_infantry"
                                || (i == 9 && matches!(d.0, "vanguard_tank" | "vanguard_paladin")))
                    })
                    .map(|(id, (u, _, _))| (id.to_bits().get(), u.position.distance(h)))
                    .collect();
                responders.sort_by(|a, b| a.1.total_cmp(&b.1));
                let reserve: Vec<_> = responders
                    .into_iter()
                    .take(army.len().saturating_sub(8).min(8))
                    .map(|(id, _)| id)
                    .collect();
                army.retain(|id| !reserve.contains(id));
                let threat = g
                    .world
                    .query::<(&Unit, &CombatStats)>()
                    .iter()
                    .filter(|(_, (u, s))| {
                        matches!(s.alliance, 1 | 2)
                            && g.is_visible_to_player(u.position)
                            && u.position.distance(h) < 0.4
                    })
                    .map(|(_, (u, _))| u.position)
                    .min_by(|a, b| a.distance(h).total_cmp(&b.distance(h)))
                    .unwrap_or(h + glam::Vec3::new(0.06, 0.07, 0.));
                g.select_entity_ids(&reserve);
                g.order_attack_move(threat.x, threat.y);
            }
            if sec.is_multiple_of(9) {
                g.select_entity_ids(&army);
                if i == 0 {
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
        "M{} gather={gather} {status:?} {sec}s trained={trained} left={left} towers={towers} spent={} {:?}",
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
macro_rules! campaign_order_test {
    ($name:ident, $chapter:literal) => {
        #[test]
        fn $name() {
            assert_eq!(play($chapter - 1, true), GameStatus::Victory);
        }
    };
}
campaign_order_test!(campaign_orders_01, 1);
campaign_order_test!(campaign_orders_02, 2);
campaign_order_test!(campaign_orders_03, 3);
campaign_order_test!(campaign_orders_04, 4);
campaign_order_test!(campaign_orders_05, 5);
campaign_order_test!(campaign_orders_06, 6);
campaign_order_test!(campaign_orders_07, 7);
campaign_order_test!(campaign_orders_08, 8);
campaign_order_test!(campaign_orders_09, 9);
campaign_order_test!(campaign_orders_10, 10);
#[test]
fn opening_budget() {
    // A player can still give tactical orders and spend the starting treasury.
    // The later waves should punish skipping the economy across the whole act.
    assert_eq!(missions::catalogue().all().len(), GOALS.len());
    // Only the last five chapters count toward this economy check.
    let runs: Vec<_> = (5..GOALS.len())
        .map(|i| std::thread::spawn(move || (i, play(i, false))))
        .collect();
    let wins: Vec<_> = runs
        .into_iter()
        .map(|run| run.join().unwrap())
        .filter_map(|(i, status)| (status == GameStatus::Victory).then_some(i))
        .collect();
    assert!(
        wins.len() < 3,
        "too many Act II wins without gathering: {wins:?}"
    );
}

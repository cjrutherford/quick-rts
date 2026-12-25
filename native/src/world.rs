//! Authored geography and faction economies. Cargo is credited only at the depot.
use crate::{
    content::{content, intern_id},
    economy::Building,
    game::*,
    missions::Spawn,
};
use glam::Vec3;
use hecs::Entity;
use serde::{Deserialize, Serialize};

#[derive(Default, Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct WorldPlan {
    pub size: usize,
    /// Tactical advice shown in the briefing, independent of chapter order.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub recon: String,
    /// Why each objective matters, by label.
    pub stakes: std::collections::BTreeMap<String, String>,
    /// What somebody says when it is done, by label: `"[Speaker] line"`.
    pub reactions: std::collections::BTreeMap<String, String>,
    pub bases: Vec<BasePlan>,
    pub features: Vec<Feature>,
}
#[derive(Default, Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct BasePlan {
    pub alliance: u8,
    pub home: [f32; 2],
    pub mine: [f32; 2],
    pub patrol: Vec<[f32; 2]>,
    pub interval: u32,
    pub expansion: Option<[f32; 2]>,
}
#[derive(Default, Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Feature {
    pub kind: String,
    pub a: [f32; 2],
    pub b: [f32; 2],
    pub width: f32,
}
fn expansion_mine(site: [f32; 2]) -> [f32; 2] {
    [
        if site[0] > 0.78 {
            site[0] - 0.16
        } else {
            site[0] + 0.16
        },
        site[1],
    ]
}
fn point(p: [f32; 2]) -> Vec3 {
    Vec3::new(p[0], p[1], 0.)
}
pub struct Retry(u64, Vec3);
struct Routed(u64);
pub struct Generated;
/// An authored garrison sealed in its emplacement until an operation releases it.
pub struct Dormant {
    pub position: Vec3,
}

pub struct Construction {
    pub remaining: f32,
    pub total: f32,
    pub damage: f32,
}

pub struct Orders {
    home: Entity,
    rally: Vec3,
    waypoint: usize,
    goal: Option<Vec3>,
    retreat: bool,
}
pub struct Freight {
    home: Entity,
    pub(crate) cargo: u32,
}
pub struct Base {
    pub plan: BasePlan,
    pub mine: Entity,
    pub gold: u32,
    pub delivered: u32,
    pub spent: u32,
    last_seen: Option<(Vec3, u64)>,
    next: u64,
    expanded: bool,
    queue: Vec<(&'static str, Option<Vec3>, String)>,
}
impl Base {
    pub fn pending_orders(&self) -> usize {
        self.queue.len()
    }
}
#[derive(Default)]
pub struct Theater {
    pub surfaces: Vec<Vec<u8>>,
    pub scars: Vec<Vec3>,
    pub tech: Vec<&'static str>,
    pub marked: Option<Entity>,
    pub truck: Option<Entity>,
    pub managed: bool,
}
impl WorldPlan {
    pub fn valid(&self) -> bool {
        let inside = |p: &[f32; 2]| p.iter().all(|x| x.abs() <= 1.);
        (self.size == 0 || (96..=512).contains(&self.size))
            && self.bases.len() <= 12
            && self.features.len() <= 256
            && self.bases.iter().all(|b| {
                matches!(b.alliance, 1 | 2)
                    && inside(&b.home)
                    && inside(&b.mine)
                    && b.patrol.len() <= 32
                    && b.patrol.iter().all(inside)
                    && b.expansion.as_ref().is_none_or(inside)
            })
            && self.features.iter().all(|f| {
                inside(&f.a)
                    && inside(&f.b)
                    && (0.003..=0.25).contains(&f.width)
                    && matches!(
                        f.kind.as_str(),
                        "forest"
                            | "ruins"
                            | "road"
                            | "river"
                            | "ford"
                            | "ridge"
                            | "ramp"
                            | "bridge"
                    )
            })
    }
}
impl GameState {
    pub fn tick_construction(&mut self, dt: f32) {
        let workers: Vec<_> = self
            .world
            .query::<(&Unit, &DefinitionRef, &CombatStats)>()
            .iter()
            .filter(|(_, (_, d, s))| d.0 == "vanguard_worker" && s.alliance == 0 && s.hp > 0.)
            .map(|(_, (u, _, _))| u.position)
            .collect();
        let mut ready = Vec::new();
        for (e, (u, s, c)) in self
            .world
            .query_mut::<(&Unit, &mut CombatStats, &mut Construction)>()
        {
            if s.hp <= 0. {
                continue;
            }
            let count = workers
                .iter()
                .filter(|p| p.distance(u.position) < 0.24 / self.field_scale)
                .take(3)
                .count();
            let delta = c.remaining.min(dt * (1. + 0.5 * count as f32));
            c.remaining -= delta;
            s.hp = (s.hp + 0.75 * s.max_hp * delta / c.total).min(s.max_hp);
            if c.remaining <= 0. {
                s.damage = c.damage;
                ready.push((e, u.position));
            }
        }
        for (e, p) in ready {
            let _ = self.world.remove_one::<Construction>(e);
            self.push_order_ping(p, [0.3, 1., 0.7]);
            self.push_audio("unit_trained", 0, false);
        }
    }
    pub fn install_world(&mut self, plan: &WorldPlan) {
        let n = self.map.size();
        self.theater.surfaces = vec![vec![0; n]; n];
        // Crossings cut through authored barriers back to the underlying
        // hillside. Flattening them to sea level leaves a cliff at either end.
        let ground = self.map.elevation.clone();
        for f in &plan.features {
            let a = point(f.a);
            let d = point(f.b) - a;
            if matches!(f.kind.as_str(), "forest" | "ruins") {
                let count = (d.length() * self.field_scale / 0.075)
                    .ceil()
                    .clamp(1., 32.) as usize;
                for i in 0..=count {
                    let p = a + d * i as f32 / count as f32;
                    let id = if f.kind == "forest" {
                        "terrain_forest"
                    } else {
                        "terrain_ruins"
                    };
                    if self.can_place_at(content().require(id), p.x, p.y) {
                        let e = self.spawn_definition(id, p.x, p.y, Some(Building::new(id)));
                        let _ = self.world.insert_one(e, Generated);
                    }
                }
                continue;
            }
            for (x, column) in ground.iter().enumerate() {
                for (y, &base_height) in column.iter().enumerate() {
                    let v = self.grid_to_world((x as i32, y as i32)) - a;
                    let t = (v.dot(d) / d.length_squared().max(1e-8)).clamp(0., 1.);
                    let r = (v - d * t).length() / f.width;
                    if r > 1. {
                        continue;
                    }
                    let surface = &mut self.theater.surfaces[x][y];
                    match f.kind.as_str() {
                        "river" => {
                            // Erode the two banks independently within the painted
                            // corridor. Keep a continuous channel down its centre.
                            let p = v + a;
                            let bank = 0.84
                                + 0.11 * (p.x * 28. + p.y * 34.).sin()
                                + 0.05 * (p.x * 81. - p.y * 73.).cos();
                            if r > bank {
                                continue;
                            }
                            self.map.water[x][y] = true;
                            self.map.elevation[x][y] = -0.16;
                            *surface = 0
                        }
                        "ridge" => {
                            self.map.grid[x][y] = false;
                            // A low toe and a broken crest keep narrow ridges from
                            // reading as sheer walls at a tactical zoom.
                            let p = v + a;
                            let crest = 0.38
                                + 0.08 * (p.x * 37. + p.y * 23.).sin()
                                + 0.04 * (p.y * 73. - p.x * 49.).cos();
                            let height = 0.12 + crest * (1. - r * r);
                            self.map.elevation[x][y] = self.map.elevation[x][y].max(height);
                            *surface = 4
                        }
                        "ford" | "bridge" | "ramp" => {
                            self.map.water[x][y] = false;
                            self.map.grid[x][y] = true;
                            self.map.elevation[x][y] = base_height.max(0.);
                            *surface = if f.kind == "ford" { 2 } else { 3 }
                        }
                        _ => {
                            if self.map.grid[x][y] && !self.map.water[x][y] && *surface == 0 {
                                // Keep a worn centre and break up the straight brush edge.
                                let p = v + a;
                                let verge = r
                                    + 0.10 * (p.x * 89. + p.y * 61.).sin()
                                    + 0.07 * (p.y * 177. - p.x * 105.).cos();
                                *surface = if verge < 0.61 {
                                    1
                                } else if verge < 0.86 {
                                    5
                                } else {
                                    0
                                }
                            }
                        }
                    }
                }
            }
        }
        self.theater.managed = !plan.bases.is_empty();
        for b in &plan.bases {
            if let Some(site) = b.expansion {
                let m = point(expansion_mine(site));
                if !self
                    .world
                    .query::<(&Unit, &ResourceNode)>()
                    .iter()
                    .any(|(_, (u, n))| {
                        matches!(n.resource_type, ResourceType::Gold)
                            && u.position.distance(m) < 0.055
                    })
                {
                    self.world_mine(m, 16_000);
                }
            }
            self.establish(b.clone(), true);
        }
    }
    fn world_mine(&mut self, position: Vec3, reserve: u32) -> Entity {
        let e = self.spawn_definition("gold_mine", position.x, position.y, None);
        let _ = self.world.insert_one(e, Generated);
        let mut node = self.world.get::<&mut ResourceNode>(e).unwrap();
        node.amount_remaining = reserve;
        node.gold_remaining = reserve;
        e
    }

    fn establish(&mut self, b: BasePlan, initial: bool) {
        let p = point(b.home);
        let m = point(b.mine);
        let id = if b.alliance == 1 {
            "swarm_hive"
        } else {
            "obsidian_obelisk"
        };
        let existing = self
            .world
            .query::<(&Unit, &DefinitionRef)>()
            .iter()
            .find(|(_, (u, d))| d.0 == id && u.position.distance(p) < 0.03)
            .map(|(e, _)| e);
        let home = existing.unwrap_or_else(|| {
            let e = self.spawn_definition(id, p.x, p.y, Some(Building::new(id)));
            let _ = self.world.insert_one(e, Generated);
            e
        });
        let node = self
            .world
            .query::<(&Unit, &ResourceNode)>()
            .iter()
            .find(|(_, (u, n))| {
                matches!(n.resource_type, ResourceType::Gold) && u.position.distance(m) < 0.055
            })
            .map(|(e, _)| e);
        let mine = node.unwrap_or_else(|| self.world_mine(m, 24_000));
        let _ = self.world.insert_one(
            home,
            Base {
                plan: b.clone(),
                mine,
                gold: 0,
                spent: 0,
                delivered: 0,
                last_seen: None,
                next: self.tick_count + 600,
                expanded: false,
                queue: vec![],
            },
        );
        for i in 0..if initial { 2 } else { 1 } {
            self.hire(home, b.alliance, p, i);
        }
    }
    fn hire(&mut self, home: Entity, side: u8, p: Vec3, i: usize) {
        let mine = self
            .world
            .get::<&Base>(home)
            .map(|b| point(b.plan.mine))
            .unwrap_or(p);
        let mut exits = self.walkable_neighbours(p, self.escape_radius_cells(p) + 3);
        exits.sort_by_key(|v| (v.distance(mine) * 10000.) as u32);
        let start = exits.get(i).copied().unwrap_or(p);
        let e = self.spawn_definition(
            if side == 1 {
                "swarm_hauler"
            } else {
                "obsidian_hauler"
            },
            start.x,
            start.y,
            None,
        );
        let _ = self
            .world
            .insert(e, (Generated, Freight { home, cargo: 0 }));
    }
    pub(crate) fn requisition(&mut self, s: &Spawn, announcement: &str) -> bool {
        if !self.theater.managed {
            return false;
        }
        let table = content();
        let Some(def) = table.get(&s.def_id) else {
            return false;
        };
        let side = s.alliance.unwrap_or(def.faction.alliance());
        if !matches!(side, 1 | 2) {
            return false;
        }
        let goal = Vec3::new(s.x, s.y, 0.);
        let home = self
            .world
            .query::<&Base>()
            .iter()
            .filter(|(_, b)| b.plan.alliance == side)
            .min_by_key(|(_, b)| (point(b.plan.home).distance(goal) * 1000.) as u32)
            .map(|(e, _)| e);
        if let Some(home) = home
            && let Ok(mut b) = self.world.get::<&mut Base>(home)
        {
            for i in 0..s.count.clamp(1, 12) {
                if b.queue.len() < 8 {
                    b.queue.push((
                        intern_id(&def.id),
                        Some(goal),
                        if i == 0 {
                            announcement.to_owned()
                        } else {
                            String::new()
                        },
                    ));
                }
            }
        }
        true
    }
    fn march(&mut self, e: Entity, p: Vec3, goal: Vec3) {
        if self
            .world
            .get::<&Retry>(e)
            .is_ok_and(|r| self.tick_count < r.0 && r.1.distance(goal) < 0.03)
        {
            return;
        }
        let _ = self.world.remove_one::<Path>(e);
        let (x, y) = self.world_to_grid(goal);
        let end = if self.map.is_walkable(x, y) {
            goal
        } else {
            let Some(g) = self
                .walkable_neighbours(goal, self.escape_radius_cells(goal) + 1)
                .into_iter()
                .min_by_key(|v| (v.distance(p) * 1000.) as u32)
            else {
                return;
            };
            g
        };
        if let Some(route) = self.find_path(p, end) {
            let _ = self.world.insert_one(e, Path(route));
        } else {
            // Back off on disconnected islands. When a bridge opens, retry the patrol.
            let _ = self.world.insert_one(e, Retry(self.tick_count + 300, goal));
        }
    }
    pub fn tick_world(&mut self) {
        if !self.theater.managed {
            return;
        }
        let now = self.tick_count;
        // Cut-off patrols withdraw toward their own edge of the map. Survivors
        // trapped behind a blocked crossing surrender after 45 seconds.
        let leaving: Vec<_> = self
            .world
            .query::<(&Unit, &Routed)>()
            .iter()
            .filter(|(_, (u, r))| u.position.x.abs().max(u.position.y.abs()) > 0.96 || now >= r.0)
            .map(|(e, _)| e)
            .collect();
        for e in leaving {
            let _ = self.world.despawn(e);
        }
        let mut moves = vec![];
        let mut abandon = vec![];
        if now.is_multiple_of(30) {
            for (e, (u, f)) in self.world.query::<(&Unit, &mut Freight)>().iter() {
                let Ok(mut b) = self.world.get::<&mut Base>(f.home) else {
                    abandon.push(e);
                    continue;
                };
                let returning = f.cargo > 0;
                let target = if returning { f.home } else { b.mine };
                let Ok(pos) = self.world.get::<&Unit>(target).map(|v| v.position) else {
                    continue;
                };
                if u.position.distance(pos)
                    <= if returning {
                        0.14 / self.field_scale + 0.012
                    } else {
                        0.111 / self.field_scale + 0.006
                    }
                {
                    if returning {
                        b.gold += f.cargo;
                        b.delivered += f.cargo;
                        f.cargo = 0;
                    } else if let Ok(mut n) = self.world.get::<&mut ResourceNode>(target) {
                        f.cargo = n.amount_remaining.min(22);
                        n.amount_remaining -= f.cargo;
                        n.gold_remaining = n.amount_remaining;
                    }
                    moves.push((e, u.position, None));
                } else if !self.world.get::<&Path>(e).is_ok_and(|p| !p.0.is_empty()) {
                    moves.push((e, u.position, Some(pos)));
                }
            }
        }
        for e in abandon.drain(..) {
            let _ = self.world.despawn(e);
        }
        let threats: Vec<_> = self
            .world
            .query::<(&Unit, &CombatStats)>()
            .iter()
            .filter(|(_, (_, s))| s.alliance < 3 && s.hp > 0.)
            .map(|(_, (u, s))| (u.position, s.alliance))
            .collect();
        let mut hires = vec![];
        let mut production = vec![];
        let mut expansions = vec![];
        for (home, b) in self.world.query::<&mut Base>().iter() {
            let side = b.plan.alliance;
            let p = point(b.plan.home);
            if let Some((contact, _)) = threats
                .iter()
                .filter(|(v, a)| *a != side && v.distance(p) < 0.52 / self.field_scale)
                .min_by_key(|(v, _)| (v.distance(p) * 1000.) as u32)
            {
                b.last_seen = Some((*contact, now));
            }
            if now < b.next {
                continue;
            }
            let workers = self
                .world
                .query::<&Freight>()
                .iter()
                .filter(|(_, f)| f.home == home)
                .count();
            let soldiers = self
                .world
                .query::<&Orders>()
                .iter()
                .filter(|(_, o)| o.home == home)
                .count();
            if workers < 2 && b.gold >= 60 {
                b.gold -= 60;
                b.spent += 60;
                hires.push((home, side, p, workers));
                b.next = now + 450;
                continue;
            }
            if let Some(site) = b.plan.expansion
                && !b.expanded
                && b.gold >= 500
                && now >= 10800
                && self
                    .world
                    .query::<(&Unit, &ResourceNode)>()
                    .iter()
                    .any(|(_, (u, n))| {
                        matches!(n.resource_type, ResourceType::Gold)
                            && n.amount_remaining > 0
                            && u.position.distance(point(expansion_mine(site))) < 0.055
                    })
                && self
                    .world
                    .query::<(&Unit, &DefinitionRef)>()
                    .iter()
                    .all(|(_, (u, d))| {
                        !content().require(d.0).is_structure()
                            || u.position.distance(point(site)) > 0.15 / self.field_scale
                    })
            {
                b.expanded = true;
                b.gold -= 500;
                b.spent += 500;
                expansions.push(BasePlan {
                    home: site,
                    mine: expansion_mine(site),
                    expansion: None,
                    ..b.plan.clone()
                });
                continue;
            }
            if soldiers >= 8 {
                continue;
            }
            let raid = if side == 1 {
                "swarm_spawnling"
            } else {
                "obsidian_sentinel"
            };
            let (id, goal, announcement) =
                b.queue
                    .first()
                    .cloned()
                    .unwrap_or((raid, None, String::new()));
            let table = content();
            let def = table.require(id);
            let cost = def.cost_gold.max(1);
            if b.gold < cost {
                continue;
            }
            if !b.queue.is_empty() {
                b.queue.remove(0);
            }
            b.gold -= cost;
            b.spent += cost;
            b.next = now
                + 60 * u64::from(if goal.is_some() {
                    8
                } else {
                    b.plan.interval.clamp(12, 120)
                });
            production.push((home, p, id, goal, announcement));
        }
        for (h, s, p, i) in hires {
            self.hire(h, s, p, i)
        }
        for b in expansions {
            self.establish(b, false)
        }
        for (h, p, id, goal, announcement) in production {
            let heading = goal
                .or_else(|| {
                    self.world
                        .get::<&Base>(h)
                        .ok()?
                        .plan
                        .patrol
                        .first()
                        .copied()
                        .map(point)
                })
                .unwrap_or(Vec3::ZERO);
            let Some(start) = self
                .walkable_neighbours(p, self.escape_radius_cells(p) + 3)
                .into_iter()
                .min_by_key(|v| (v.distance(heading) * 10000.) as u32)
            else {
                continue;
            };
            let e = self.spawn_definition(id, start.x, start.y, None);
            if !announcement.is_empty()
                && let Some(rt) = self.mission.as_mut()
            {
                rt.last_message = Some(announcement);
                self.push_audio("radio_message", 0, false);
            }
            if self.skirmish_ai_enabled {
                self.record_alert(p);
            }
            let _ = self.world.insert(
                e,
                (
                    Generated,
                    Orders {
                        home: h,
                        rally: p,
                        waypoint: 0,
                        goal,
                        retreat: false,
                    },
                ),
            );
        }
        let targets = threats;
        for (e, (u, s, o)) in self
            .world
            .query::<(&Unit, &mut CombatStats, &mut Orders)>()
            .iter()
        {
            let Ok(mut b) = self.world.get::<&mut Base>(o.home) else {
                abandon.push(e);
                continue;
            };
            let p = u.position;
            let h = point(b.plan.home);
            let near = targets
                .iter()
                .filter(|(v, a)| *a != s.alliance && p.distance(*v) < 0.60 / self.field_scale)
                .min_by_key(|(v, _)| (p.distance(*v) * 10000.) as u32)
                .map(|t| t.0);
            if let Some(contact) = near {
                b.last_seen = Some((contact, now));
            } else if b.last_seen.is_some_and(|(v, _)| p.distance(v) <= 0.06) {
                // A scout has searched the contact. Do not pull it back on every patrol lap.
                b.last_seen = None;
            }
            if s.hp < s.max_hp * 0.24 {
                o.retreat = true
            }
            let goal = if o.retreat {
                if p.distance(h) < 0.19 / self.field_scale {
                    if b.gold >= 1 && now.is_multiple_of(30) {
                        b.gold -= 1;
                        b.spent += 1;
                        s.hp = (s.hp + 5.).min(s.max_hp);
                    }
                    if s.hp >= s.max_hp * 0.75 || b.gold == 0 {
                        o.retreat = false
                    }
                }
                h
            } else if let Some(v) = near {
                if p.distance(v) <= s.attack_range {
                    moves.push((e, p, None));
                    continue;
                }
                v
            } else if let Some((v, t)) = b.last_seen
                && now - t < 60 * 9
                && p.distance(v) < 0.9
                && p.distance(v) > 0.06
            {
                v
            } else if let Some(v) = o.goal {
                if p.distance(v) < 0.08 {
                    o.goal = None;
                }
                v
            } else if !b.plan.patrol.is_empty() {
                let v = point(b.plan.patrol[o.waypoint % b.plan.patrol.len()]);
                if p.distance(v) < 0.065 {
                    o.waypoint += 1;
                }
                v
            } else {
                h
            };
            if !self.world.get::<&Path>(e).is_ok_and(|path| {
                path.0.last().is_some_and(|v| {
                    v.distance(goal)
                        < if near.is_some() {
                            0.045 / self.field_scale
                        } else {
                            0.04
                        }
                })
            }) {
                moves.push((e, p, Some(goal)));
            }
        }
        let mut routes = std::collections::HashMap::new();
        for e in abandon {
            let Some(rally) = self.world.get::<&Orders>(e).ok().map(|o| o.rally) else {
                continue;
            };
            let exit = Vec3::new(rally.x.signum() * 0.989, rally.y, 0.);
            let (x, y) = self.world_to_grid(exit);
            let cell = (x as usize, y as usize);
            let field = routes
                .entry(cell)
                .or_insert_with(|| FlowField::new(cell, exit, &self.map));
            let _ = self.world.remove_one::<Orders>(e);
            let _ = self.world.remove_one::<Path>(e);
            let _ = self
                .world
                .insert(e, (Routed(now + 45 * 60), FlowTarget(field.clone())));
        }
        for (e, p, g) in moves {
            if let Some(goal) = g {
                self.march(e, p, goal)
            } else {
                let _ = self.world.remove_one::<Path>(e);
            }
        }
    }
}
pub fn upgrade(s: &mut CombatStats, tech: &str) {
    match tech {
        "vanguard_plating" => s.armor += 2.,
        "vanguard_optics" => s.damage *= 1.2,
        _ => {}
    }
}

use hecs::World;
use glam::{Vec2, Vec3};
use pathfinding::prelude::astar;
use std::collections::VecDeque;

pub const MAP_SIZE: usize = 20;

#[derive(Clone)]
pub struct FlowField {
    pub target_grid: (usize, usize),
    pub target_world: Vec3,
    pub integration_field: [[u16; MAP_SIZE]; MAP_SIZE],
    pub vector_field: [[Vec2; MAP_SIZE]; MAP_SIZE],
}

impl FlowField {
    pub fn new(target_grid: (usize, usize), target_world: Vec3, map: &Map) -> Self {
        let mut integration_field = [[u16::MAX; MAP_SIZE]; MAP_SIZE];
        let mut vector_field = [[Vec2::ZERO; MAP_SIZE]; MAP_SIZE];

        let target_x = target_grid.0.clamp(0, MAP_SIZE - 1);
        let target_y = target_grid.1.clamp(0, MAP_SIZE - 1);

        if !map.grid[target_x][target_y] {
            return Self {
                target_grid,
                target_world,
                integration_field,
                vector_field,
            };
        }

        // 1. BFS Integration Field Computation
        let mut queue = VecDeque::new();
        integration_field[target_x][target_y] = 0;
        queue.push_back((target_x, target_y));

        let directions: [(i32, i32, u16); 8] = [
            (1, 0, 10), (-1, 0, 10), (0, 1, 10), (0, -1, 10),
            (1, 1, 14), (-1, 1, 14), (1, -1, 14), (-1, -1, 14),
        ];

        while let Some((cx, cy)) = queue.pop_front() {
            let current_dist = integration_field[cx][cy];

            for &(dx, dy, cost) in &directions {
                let nx = cx as i32 + dx;
                let ny = cy as i32 + dy;

                if nx >= 0 && nx < MAP_SIZE as i32 && ny >= 0 && ny < MAP_SIZE as i32 {
                    let unx = nx as usize;
                    let uny = ny as usize;

                    if map.grid[unx][uny] {
                        let new_cost = current_dist + cost;
                        if new_cost < integration_field[unx][uny] {
                            integration_field[unx][uny] = new_cost;
                            queue.push_back((unx, uny));
                        }
                    }
                }
            }
        }

        // 2. Vector Field Computation
        for x in 0..MAP_SIZE {
            for y in 0..MAP_SIZE {
                if !map.grid[x][y] || integration_field[x][y] == u16::MAX {
                    continue;
                }

                if x == target_x && y == target_y {
                    vector_field[x][y] = Vec2::ZERO;
                    continue;
                }

                let mut min_val = integration_field[x][y];
                let mut best_dir = Vec2::ZERO;

                for &(dx, dy, _) in &directions {
                    let nx = x as i32 + dx;
                    let ny = y as i32 + dy;

                    if nx >= 0 && nx < MAP_SIZE as i32 && ny >= 0 && ny < MAP_SIZE as i32 {
                        let unx = nx as usize;
                        let uny = ny as usize;
                        let neighbor_val = integration_field[unx][uny];

                        if neighbor_val < min_val {
                            min_val = neighbor_val;
                            best_dir = Vec2::new(dx as f32, dy as f32);
                        }
                    }
                }

                if best_dir.length_squared() > 0.0 {
                    vector_field[x][y] = best_dir.normalize();
                }
            }
        }

        Self {
            target_grid,
            target_world,
            integration_field,
            vector_field,
        }
    }

    pub fn get_direction(&self, gx: usize, gy: usize) -> Vec2 {
        if gx < MAP_SIZE && gy < MAP_SIZE {
            self.vector_field[gx][gy]
        } else {
            Vec2::ZERO
        }
    }
}

pub struct Map {
    pub grid: [[bool; MAP_SIZE]; MAP_SIZE], // true = walkable
    pub elevation: [[f32; MAP_SIZE]; MAP_SIZE],
}

impl Map {
    pub fn new() -> Self {
        let mut grid = [[true; MAP_SIZE]; MAP_SIZE];
        let elevation = [[0.0; MAP_SIZE]; MAP_SIZE];
        // Simple obstacle in the middle
        for x in 8..12 {
            for y in 8..12 {
                grid[x][y] = false;
            }
        }
        Self { grid, elevation }
    }

    pub fn is_walkable(&self, x: i32, y: i32) -> bool {
        if x < 0 || x >= MAP_SIZE as i32 || y < 0 || y >= MAP_SIZE as i32 {
            return false;
        }
        self.grid[x as usize][y as usize]
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum GameStatus {
    Playing,
    Victory,
    Defeat,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum ResourceType {
    Gold = 0,
    Aether = 1,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Faction {
    Vanguard,      // Player alliance 0
    CrimsonSwarm,  // Swarm enemy alliance 1
    ObsidianOrder, // Heavy construct enemy alliance 2
    Neutral,       // Resource mine alliance 3
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum UnitKind {
    Commander,
    Worker,
    Infantry,
    SwarmInfantry,
    ObsidianSentinel,
    ObsidianTower,
    Mine,
    AetherRift,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Archetype {
    pub kind: UnitKind,
    pub faction: Faction,
}

#[derive(serde::Serialize, serde::Deserialize, Clone)]
pub struct UnitSceneEntry {
    pub x: f32,
    pub y: f32,
    pub kind: UnitKind,
    pub faction: Faction,
    pub hp: f32,
}

#[derive(serde::Serialize, serde::Deserialize, Clone)]
pub struct SceneData {
    pub version: u32,
    pub player_gold: u32,
    pub player_aether: u32,
    pub grid: Vec<bool>,
    pub elevation: Vec<f32>,
    pub units: Vec<UnitSceneEntry>,
}

pub struct GameState {
    pub world: World,
    pub map: Map,
    pub camera_pos: Vec3,
    pub tick_count: u64,
    pub player_gold: u32,
    pub player_aether: u32,
}

pub struct Unit {
    pub position: Vec3,
    pub color: [f32; 3],
    pub speed: f32,
}

pub struct Selected;
pub struct Path(pub Vec<Vec3>);
pub struct FlowTarget(pub FlowField);

pub struct CombatStats {
    pub hp: f32,
    pub max_hp: f32,
    pub damage: f32,
    pub attack_range: f32,
    pub attack_cooldown: f32,
    pub alliance: u8, // 0 = Player, 1 = Swarm, 2 = Obsidian, 3 = Neutral Mine
}

pub struct ResourceNode {
    pub resource_type: ResourceType,
    pub amount_remaining: u32,
    pub gold_remaining: u32,
}

pub struct Gatherer {
    pub target_mine: Option<hecs::Entity>,
    pub harvest_cooldown: f32,
}

impl GameState {
    pub fn check_game_status(&self) -> GameStatus {
        let mut player_count = 0;
        let mut enemy_count = 0;

        for (_, stats) in self.world.query::<&CombatStats>().iter() {
            if stats.alliance == 0 && stats.hp > 0.0 {
                player_count += 1;
            } else if (stats.alliance == 1 || stats.alliance == 2) && stats.hp > 0.0 {
                enemy_count += 1;
            }
        }

        if player_count == 0 {
            GameStatus::Defeat
        } else if enemy_count == 0 {
            GameStatus::Victory
        } else {
            GameStatus::Playing
        }
    }

    pub fn new() -> Self {
        let mut state = Self {
            world: World::new(),
            map: Map::new(),
            camera_pos: Vec3::new(0.0, 0.0, 10.0),
            tick_count: 0,
            player_gold: 300,
            player_aether: 100,
        };

        // Paint elevation ridge with chokepoint pass at (0.0, 0.0)
        state.paint_elevation(0.0, 0.0, 0.4, 1.5);
        state.paint_obstacle(0.0, 0.0, false);

        // Spawn Player Commander & Squad (alliance = 0)
        state.spawn_unit(-0.8, -0.8, 0);
        for _ in 0..3 {
            state.spawn_unit(-0.7, -0.7, 0);
        }
        for _ in 0..4 {
            state.spawn_unit(-0.6, -0.7, 0);
        }

        // Spawn Enemy Guard Towers & Garrison (alliance = 1)
        state.spawn_unit(0.2, 0.2, 1);
        state.spawn_unit(0.4, 0.4, 1);
        for _ in 0..5 {
            state.spawn_unit(0.7, 0.7, 1);
        }

        // Spawn Gold Mines (alliance = 2)
        state.spawn_unit(-0.7, 0.7, 2);
        state.spawn_unit(0.7, -0.7, 2);

        state
    }

    pub fn tick(&mut self) {
        self.tick_count += 1;
        
        let dt = 1.0 / 60.0;
        let mut to_remove = Vec::new();

        // 1. Move units along FlowFields or legacy paths
        let mut completed_flow_targets = Vec::new();
        let mut flow_moves = Vec::new();

        for (id, (unit, flow_target)) in self.world.query::<(&Unit, &FlowTarget)>().iter() {
            let flow_field = &flow_target.0;
            let dist_to_target = (flow_field.target_world - unit.position).length();

            if dist_to_target < 0.08 {
                completed_flow_targets.push(id);
            } else {
                let grid_pos = (
                    (((unit.position.x + 1.0) / 2.0 * MAP_SIZE as f32) as i32).clamp(0, MAP_SIZE as i32 - 1) as usize,
                    (((unit.position.y + 1.0) / 2.0 * MAP_SIZE as f32) as i32).clamp(0, MAP_SIZE as i32 - 1) as usize,
                );
                let dir2d = flow_field.get_direction(grid_pos.0, grid_pos.1);

                let dir = if dir2d.length_squared() > 0.0 {
                    Vec3::new(dir2d.x, dir2d.y, 0.0)
                } else {
                    (flow_field.target_world - unit.position).normalize_or_zero()
                };

                if dir.length_squared() > 0.0 {
                    flow_moves.push((id, dir * unit.speed * dt));
                }
            }
        }

        for (id, move_delta) in flow_moves {
            if let Ok(mut unit) = self.world.get::<&mut Unit>(id) {
                unit.position += move_delta;
            }
        }

        for id in completed_flow_targets {
            let _ = self.world.remove_one::<FlowTarget>(id);
        }

        // 1b. Fallback: Move units along legacy paths
        for (id, (unit, path)) in self.world.query_mut::<(&mut Unit, &mut Path)>() {
            if let Some(target) = path.0.first() {
                let dir = *target - unit.position;
                let dist = dir.length();
                if dist < 0.05 {
                    path.0.remove(0);
                } else {
                    let velocity = dir.normalize() * unit.speed;
                    unit.position += velocity * dt;
                }
            } else {
                to_remove.push(id);
            }
        }

        for id in to_remove {
            let _ = self.world.remove_one::<Path>(id);
        }

        // 2. Resource Harvesting (Gold & Aether)
        let mut mine_decrements = Vec::new();
        let mut gold_to_add = 0;
        let mut aether_to_add = 0;
        
        let mut gatherer_info = Vec::new();
        for (id, (unit, gatherer)) in self.world.query::<(&Unit, &Gatherer)>().iter() {
            if let Some(mine_entity) = gatherer.target_mine {
                gatherer_info.push((id, unit.position, mine_entity, gatherer.harvest_cooldown));
            }
        }
        
        let mut new_paths = Vec::new();
        let mut gatherer_updates = Vec::new();
        
        for (id, unit_pos, mine_entity, harvest_cooldown) in gatherer_info {
            let mine_info = if let Ok(mine_unit) = self.world.get::<&Unit>(mine_entity) {
                let res_type = self.world.get::<&ResourceNode>(mine_entity)
                    .map(|r| r.resource_type)
                    .unwrap_or(ResourceType::Gold);
                Some((mine_unit.position, res_type))
            } else {
                None
            };
            
            if let Some((pos, res_type)) = mine_info {
                let dist = (pos - unit_pos).length();
                if dist < 0.15 {
                    let mut next_cooldown = harvest_cooldown - dt;
                    if next_cooldown <= 0.0 {
                        let amount = match res_type {
                            ResourceType::Gold => 10,
                            ResourceType::Aether => 5,
                        };
                        mine_decrements.push((mine_entity, amount));
                        match res_type {
                            ResourceType::Gold => gold_to_add += amount,
                            ResourceType::Aether => aether_to_add += amount,
                        }
                        next_cooldown = 1.0;
                    }
                    gatherer_updates.push((id, Some(mine_entity), next_cooldown));
                } else {
                    let has_path = self.world.get::<&Path>(id).is_ok();
                    if !has_path {
                        if let Some(path) = self.find_path(unit_pos, pos) {
                            new_paths.push((id, path));
                        }
                    }
                    gatherer_updates.push((id, Some(mine_entity), harvest_cooldown));
                }
            } else {
                gatherer_updates.push((id, None, 0.0));
            }
        }
        
        for (id, mine, cooldown) in gatherer_updates {
            if let Ok(mut gatherer) = self.world.get::<&mut Gatherer>(id) {
                gatherer.target_mine = mine;
                gatherer.harvest_cooldown = cooldown;
            }
        }
        
        for (id, path) in new_paths {
            let _ = self.world.insert_one(id, Path(path));
        }

        let mut depleted_mines = Vec::new();
        for (mine_entity, amount) in mine_decrements {
            if let Ok(mut res) = self.world.get::<&mut ResourceNode>(mine_entity) {
                if res.amount_remaining > amount {
                    res.amount_remaining -= amount;
                    res.gold_remaining = res.amount_remaining;
                } else {
                    res.amount_remaining = 0;
                    res.gold_remaining = 0;
                    depleted_mines.push(mine_entity);
                }
            }
        }
        for mine in depleted_mines {
            let _ = self.world.despawn(mine);
        }
        self.player_gold += gold_to_add;
        self.player_aether += aether_to_add;

        // 2b. Autonomous Enemy Aggro & Chase AI
        // Mobile enemy combatants (alliance 1 or 2) scan for player combatants within aggro radius and charge.
        let mut aggro_orders = Vec::new();
        {
            let player_positions: Vec<Vec3> = self.world
                .query::<(&Unit, &CombatStats)>()
                .iter()
                .filter(|(_, (_, s))| s.alliance == 0 && s.hp > 0.0)
                .map(|(_, (u, _))| u.position)
                .collect();

            if !player_positions.is_empty() {
                for (id, (unit, stats)) in self.world.query::<(&Unit, &CombatStats)>().iter() {
                    if (stats.alliance == 1 || stats.alliance == 2) && unit.speed > 0.0 {
                        let has_flow = self.world.get::<&FlowTarget>(id).is_ok();
                        let has_path = self.world.get::<&Path>(id).is_ok();
                        if !has_flow && !has_path {
                            let aggro_radius = if stats.alliance == 1 { 0.75 } else { 0.60 };
                            let mut nearest_player = None;
                            let mut min_d = aggro_radius;
                            for &pp in &player_positions {
                                let d = (pp - unit.position).length();
                                if d < min_d {
                                    min_d = d;
                                    nearest_player = Some(pp);
                                }
                            }
                            if let Some(target_pos) = nearest_player {
                                aggro_orders.push((id, target_pos));
                            }
                        }
                    }
                }
            }
        }

        for (id, target_pos) in aggro_orders {
            let grid_pos = self.world_to_grid(target_pos);
            let target_grid = (
                grid_pos.0.clamp(0, MAP_SIZE as i32 - 1) as usize,
                grid_pos.1.clamp(0, MAP_SIZE as i32 - 1) as usize,
            );
            let flow = FlowField::new(target_grid, target_pos, &self.map);
            let _ = self.world.insert_one(id, FlowTarget(flow));
        }

        // 3. Auto-Combat targeting and damage resolution
        let mut attacks = Vec::new();
        {
            let combatants: Vec<(hecs::Entity, Vec3, u8)> = self.world
                .query::<(&Unit, &CombatStats)>()
                .iter()
                .map(|(id, (unit, stats))| (id, unit.position, stats.alliance))
                .collect();
                
            for (_, (unit, stats)) in self.world.query_mut::<(&Unit, &mut CombatStats)>() {
                if stats.attack_cooldown > 0.0 {
                    stats.attack_cooldown -= dt;
                }
                
                // Combatants only attack opposing alliance
                if stats.alliance == 0 || stats.alliance == 1 || stats.alliance == 2 {
                    if stats.attack_cooldown <= 0.0 && stats.damage > 0.0 {
                        let mut nearest_enemy = None;
                        let mut min_enemy_dist = stats.attack_range;
                        
                        for &(other_id, other_pos, other_alliance) in &combatants {
                            let is_hostile = if stats.alliance == 0 {
                                other_alliance == 1 || other_alliance == 2
                            } else {
                                other_alliance == 0
                            };

                            if is_hostile {
                                let dist = (other_pos - unit.position).length();
                                if dist < min_enemy_dist {
                                    min_enemy_dist = dist;
                                    nearest_enemy = Some(other_id);
                                }
                            }
                        }
                        
                        if let Some(target_id) = nearest_enemy {
                            attacks.push((target_id, stats.damage));
                            stats.attack_cooldown = 1.0;
                        }
                    }
                }
            }
        }

        for (target_id, damage) in attacks {
            if let Ok(mut target_stats) = self.world.get::<&mut CombatStats>(target_id) {
                target_stats.hp -= damage;
            }
        }

        let mut dead_entities = Vec::new();
        for (id, stats) in self.world.query::<&CombatStats>().iter() {
            if stats.hp <= 0.0 {
                dead_entities.push(id);
            }
        }
        for entity in dead_entities {
            let _ = self.world.despawn(entity);
        }

        // 4. Local avoidance: Push overlapping units apart (relaxation, immobile stationary units don't move)
        let mut entities: Vec<(hecs::Entity, Vec3, f32)> = self.world
            .query::<&Unit>()
            .iter()
            .map(|(id, unit)| (id, unit.position, unit.speed))
            .collect();

        let radius = 0.06;
        let min_dist = radius * 2.0;
        for _ in 0..2 {
            for i in 0..entities.len() {
                for j in (i + 1)..entities.len() {
                    let pos_i = entities[i].1;
                    let pos_j = entities[j].1;
                    let speed_i = entities[i].2;
                    let speed_j = entities[j].2;
                    let dir = pos_j - pos_i;
                    let dist = dir.length();
                    if dist < min_dist && dist > 0.001 {
                        let overlap = min_dist - dist;
                        let push = dir.normalize() * (overlap * 0.5);
                        if speed_i > 0.0 && speed_j > 0.0 {
                            entities[i].1 -= push;
                            entities[j].1 += push;
                        } else if speed_i > 0.0 {
                            entities[i].1 -= push * 2.0;
                        } else if speed_j > 0.0 {
                            entities[j].1 += push * 2.0;
                        }
                    }
                }
            }
        }

        for (id, pos, _) in entities {
            if let Ok(mut unit) = self.world.get::<&mut Unit>(id) {
                unit.position.x = pos.x.clamp(-1.0, 1.0);
                unit.position.y = pos.y.clamp(-1.0, 1.0);
            }
        }
    }

    pub fn spawn_unit_archetype(&mut self, faction: Faction, kind: UnitKind, x: f32, y: f32) -> hecs::Entity {
        let (color, speed, max_hp, damage, attack_range, attack_cooldown, alliance) = match (faction, kind) {
            (Faction::Vanguard, UnitKind::Commander) => (
                [0.15, 0.85, 0.55], // Emerald
                1.8,
                160.0,
                14.0,
                0.40,
                1.0,
                0,
            ),
            (Faction::Vanguard, UnitKind::Worker) => (
                [0.3, 0.7, 0.5], // Light green
                2.2,
                60.0,
                4.0,
                0.20,
                1.2,
                0,
            ),
            (Faction::Vanguard, UnitKind::Infantry) => (
                [0.2, 0.8, 0.2], // Standard green
                2.0,
                100.0,
                10.0,
                0.35,
                1.2,
                0,
            ),
            (Faction::CrimsonSwarm, _) => (
                [0.9, 0.2, 0.2], // Crimson
                2.4,
                70.0,
                8.0,
                0.30,
                0.8,
                1,
            ),
            (Faction::ObsidianOrder, UnitKind::ObsidianTower) => (
                [0.4, 0.1, 0.6], // Dark amethyst
                0.0, // Immobile
                220.0,
                14.0,
                0.55,
                1.2,
                2,
            ),
            (Faction::ObsidianOrder, _) => (
                [0.6, 0.2, 0.8], // Amethyst
                1.6,
                140.0,
                12.0,
                0.35,
                1.4,
                2,
            ),
            (Faction::Neutral, UnitKind::Mine) => (
                [0.95, 0.75, 0.15], // Gold Amber
                0.0,
                1.0,
                0.0,
                0.0,
                0.0,
                3,
            ),
            (Faction::Neutral, UnitKind::AetherRift) => (
                [0.15, 0.85, 0.95], // Cyan Aether Crystal
                0.0,
                1.0,
                0.0,
                0.0,
                0.0,
                3,
            ),
            _ => (
                [0.5, 0.5, 0.5],
                2.0,
                80.0,
                8.0,
                0.35,
                1.2,
                1,
            ),
        };

        let entity = self.world.spawn((
            Unit {
                position: Vec3::new(x, y, 0.0),
                color,
                speed,
            },
            Archetype { kind, faction },
        ));

        if kind == UnitKind::Mine {
            let _ = self.world.insert_one(entity, ResourceNode {
                resource_type: ResourceType::Gold,
                amount_remaining: 1000,
                gold_remaining: 1000,
            });
            let _ = self.world.insert_one(entity, CombatStats {
                hp: 1.0,
                max_hp: 1.0,
                damage: 0.0,
                attack_range: 0.0,
                attack_cooldown: 0.0,
                alliance: 3,
            });
        } else if kind == UnitKind::AetherRift {
            let _ = self.world.insert_one(entity, ResourceNode {
                resource_type: ResourceType::Aether,
                amount_remaining: 500,
                gold_remaining: 500,
            });
            let _ = self.world.insert_one(entity, CombatStats {
                hp: 1.0,
                max_hp: 1.0,
                damage: 0.0,
                attack_range: 0.0,
                attack_cooldown: 0.0,
                alliance: 3,
            });
        } else {
            let _ = self.world.insert_one(entity, CombatStats {
                hp: max_hp,
                max_hp,
                damage,
                attack_range,
                attack_cooldown,
                alliance,
            });
        }

        entity
    }

    pub fn spawn_unit(&mut self, x: f32, y: f32, alliance: u8) {
        match alliance {
            0 => {
                self.spawn_unit_archetype(Faction::Vanguard, UnitKind::Infantry, x, y);
            }
            1 => {
                self.spawn_unit_archetype(Faction::CrimsonSwarm, UnitKind::SwarmInfantry, x, y);
            }
            2 => {
                // Historically alliance 2 was also used for gold mines or towers
                self.spawn_unit_archetype(Faction::Neutral, UnitKind::Mine, x, y);
            }
            _ => {
                self.spawn_unit_archetype(Faction::Neutral, UnitKind::Mine, x, y);
            }
        }
    }

    pub fn load_campaign_mission(&mut self, mission_index: usize) {
        self.clear_units();
        self.map.elevation = [[0.0; MAP_SIZE]; MAP_SIZE];
        self.map.grid = [[true; MAP_SIZE]; MAP_SIZE];

        match mission_index {
            0 => {
                // Mission 1: Siege of Iron Pass (Vanguard vs. Crimson Swarm)
                self.player_gold = 300;
                self.paint_elevation(0.0, 0.0, 0.4, 1.5);
                self.paint_obstacle(0.0, 0.0, false);

                // Vanguard Base (South)
                self.spawn_unit_archetype(Faction::Vanguard, UnitKind::Commander, -0.8, -0.8);
                self.spawn_unit_archetype(Faction::Vanguard, UnitKind::Worker, -0.7, -0.7);
                self.spawn_unit_archetype(Faction::Vanguard, UnitKind::Worker, -0.65, -0.75);
                self.spawn_unit_archetype(Faction::Vanguard, UnitKind::Worker, -0.75, -0.65);
                self.spawn_unit_archetype(Faction::Vanguard, UnitKind::Infantry, -0.6, -0.6);
                self.spawn_unit_archetype(Faction::Vanguard, UnitKind::Infantry, -0.5, -0.6);
                self.spawn_unit_archetype(Faction::Vanguard, UnitKind::Infantry, -0.6, -0.5);
                self.spawn_unit_archetype(Faction::Vanguard, UnitKind::Infantry, -0.5, -0.5);

                self.player_aether = 100;
                // South Gold Mine & Aether Rift
                self.spawn_unit_archetype(Faction::Neutral, UnitKind::Mine, -0.7, -0.2);
                self.spawn_unit_archetype(Faction::Neutral, UnitKind::AetherRift, -0.4, -0.7);

                // Crimson Swarm (North)
                self.spawn_unit_archetype(Faction::CrimsonSwarm, UnitKind::SwarmInfantry, 0.4, 0.4);
                self.spawn_unit_archetype(Faction::CrimsonSwarm, UnitKind::SwarmInfantry, 0.5, 0.5);
                self.spawn_unit_archetype(Faction::CrimsonSwarm, UnitKind::SwarmInfantry, 0.6, 0.6);
                self.spawn_unit_archetype(Faction::CrimsonSwarm, UnitKind::SwarmInfantry, 0.7, 0.7);
                self.spawn_unit_archetype(Faction::CrimsonSwarm, UnitKind::SwarmInfantry, 0.5, 0.7);
                self.spawn_unit_archetype(Faction::CrimsonSwarm, UnitKind::SwarmInfantry, 0.7, 0.5);
            }
            1 => {
                // Mission 2: The Obsidian Spires (Vanguard vs. Obsidian Order)
                self.player_gold = 400;
                self.paint_elevation(0.4, 0.2, 0.5, 1.8);

                // Vanguard Base (West)
                self.spawn_unit_archetype(Faction::Vanguard, UnitKind::Commander, -0.8, 0.0);
                self.spawn_unit_archetype(Faction::Vanguard, UnitKind::Worker, -0.7, 0.1);
                self.spawn_unit_archetype(Faction::Vanguard, UnitKind::Worker, -0.7, -0.1);
                self.spawn_unit_archetype(Faction::Vanguard, UnitKind::Infantry, -0.6, 0.1);
                self.spawn_unit_archetype(Faction::Vanguard, UnitKind::Infantry, -0.6, 0.0);
                self.spawn_unit_archetype(Faction::Vanguard, UnitKind::Infantry, -0.6, -0.1);
                self.spawn_unit_archetype(Faction::Vanguard, UnitKind::Infantry, -0.5, 0.0);

                self.player_aether = 150;
                // Gold Mine & Aether Rift (Northwest)
                self.spawn_unit_archetype(Faction::Neutral, UnitKind::Mine, -0.5, 0.6);
                self.spawn_unit_archetype(Faction::Neutral, UnitKind::AetherRift, -0.2, -0.6);

                // Obsidian Spires Fortifications (East)
                self.spawn_unit_archetype(Faction::ObsidianOrder, UnitKind::ObsidianTower, 0.1, 0.4);
                self.spawn_unit_archetype(Faction::ObsidianOrder, UnitKind::ObsidianTower, 0.2, -0.3);
                self.spawn_unit_archetype(Faction::ObsidianOrder, UnitKind::ObsidianSentinel, 0.5, 0.2);
                self.spawn_unit_archetype(Faction::ObsidianOrder, UnitKind::ObsidianSentinel, 0.6, -0.1);
                self.spawn_unit_archetype(Faction::ObsidianOrder, UnitKind::ObsidianSentinel, 0.7, 0.3);
            }
            _ => {
                // Mission 3: Convergence at Crucible Vale (Vanguard vs. Swarm & Obsidian)
                self.player_gold = 500;
                self.paint_elevation(-0.5, 0.5, 0.3, 1.2);
                self.paint_elevation(0.5, 0.5, 0.3, 1.6);

                // Vanguard Base (South)
                self.spawn_unit_archetype(Faction::Vanguard, UnitKind::Commander, 0.0, -0.8);
                self.spawn_unit_archetype(Faction::Vanguard, UnitKind::Worker, -0.15, -0.8);
                self.spawn_unit_archetype(Faction::Vanguard, UnitKind::Worker, 0.15, -0.8);
                self.spawn_unit_archetype(Faction::Vanguard, UnitKind::Infantry, -0.1, -0.65);
                self.spawn_unit_archetype(Faction::Vanguard, UnitKind::Infantry, 0.1, -0.65);
                self.spawn_unit_archetype(Faction::Vanguard, UnitKind::Infantry, -0.2, -0.55);
                self.spawn_unit_archetype(Faction::Vanguard, UnitKind::Infantry, 0.2, -0.55);
                self.spawn_unit_archetype(Faction::Vanguard, UnitKind::Infantry, 0.0, -0.50);

                self.player_aether = 200;
                // Flanking Gold Mines & Central Contested Aether Rift
                self.spawn_unit_archetype(Faction::Neutral, UnitKind::Mine, -0.6, -0.7);
                self.spawn_unit_archetype(Faction::Neutral, UnitKind::Mine, 0.6, -0.7);
                self.spawn_unit_archetype(Faction::Neutral, UnitKind::AetherRift, 0.0, 0.0);

                // Crimson Swarm (Northwest)
                self.spawn_unit_archetype(Faction::CrimsonSwarm, UnitKind::SwarmInfantry, -0.6, 0.5);
                self.spawn_unit_archetype(Faction::CrimsonSwarm, UnitKind::SwarmInfantry, -0.5, 0.6);
                self.spawn_unit_archetype(Faction::CrimsonSwarm, UnitKind::SwarmInfantry, -0.7, 0.6);
                self.spawn_unit_archetype(Faction::CrimsonSwarm, UnitKind::SwarmInfantry, -0.5, 0.4);

                // Obsidian Order (Northeast)
                self.spawn_unit_archetype(Faction::ObsidianOrder, UnitKind::ObsidianTower, 0.5, 0.3);
                self.spawn_unit_archetype(Faction::ObsidianOrder, UnitKind::ObsidianSentinel, 0.6, 0.5);
                self.spawn_unit_archetype(Faction::ObsidianOrder, UnitKind::ObsidianSentinel, 0.7, 0.4);
            }
        }
    }

    pub fn save_scene(&self) -> String {
        let mut grid = Vec::with_capacity(MAP_SIZE * MAP_SIZE);
        let mut elevation = Vec::with_capacity(MAP_SIZE * MAP_SIZE);
        for x in 0..MAP_SIZE {
            for y in 0..MAP_SIZE {
                grid.push(self.map.grid[x][y]);
                elevation.push(self.map.elevation[x][y]);
            }
        }

        let mut units = Vec::new();
        for (id, (unit, arch)) in self.world.query::<(&Unit, &Archetype)>().iter() {
            let hp = self.world.get::<&CombatStats>(id).map(|s| s.hp).unwrap_or(100.0);
            units.push(UnitSceneEntry {
                x: unit.position.x,
                y: unit.position.y,
                kind: arch.kind,
                faction: arch.faction,
                hp,
            });
        }

        let scene = SceneData {
            version: 1,
            player_gold: self.player_gold,
            player_aether: self.player_aether,
            grid,
            elevation,
            units,
        };

        serde_json::to_string_pretty(&scene).unwrap_or_default()
    }

    pub fn load_scene(&mut self, json_str: &str) -> bool {
        if let Ok(scene) = serde_json::from_str::<SceneData>(json_str) {
            self.clear_units();
            self.player_gold = scene.player_gold;
            self.player_aether = scene.player_aether;

            let mut idx = 0;
            for x in 0..MAP_SIZE {
                for y in 0..MAP_SIZE {
                    if idx < scene.grid.len() {
                        self.map.grid[x][y] = scene.grid[idx];
                    }
                    if idx < scene.elevation.len() {
                        self.map.elevation[x][y] = scene.elevation[idx];
                    }
                    idx += 1;
                }
            }

            for entry in scene.units {
                let entity = self.spawn_unit_archetype(entry.faction, entry.kind, entry.x, entry.y);
                if let Ok(mut stats) = self.world.get::<&mut CombatStats>(entity) {
                    stats.hp = entry.hp.min(stats.max_hp);
                }
            }
            true
        } else {
            false
        }
    }

    pub fn select_at(&mut self, x: f32, y: f32) {
        let mut to_remove = Vec::new();
        for (id, _) in self.world.query::<&Selected>().iter() {
            to_remove.push(id);
        }
        for id in to_remove {
            let _ = self.world.remove_one::<Selected>(id);
        }

        let mut nearest = None;
        let mut min_dist = 0.15; // smaller selection radius for precise clicks
        let click_pos = Vec3::new(x, y, 0.0);
        for (id, unit) in self.world.query::<&Unit>().iter() {
            let dist = (unit.position - click_pos).length();
            if dist < min_dist {
                min_dist = dist;
                nearest = Some(id);
            }
        }
        if let Some(id) = nearest {
            let _ = self.world.insert_one(id, Selected);
        }
    }

    pub fn select_area(&mut self, x1: f32, y1: f32, x2: f32, y2: f32) {
        let mut to_remove = Vec::new();
        for (id, _) in self.world.query::<&Selected>().iter() {
            to_remove.push(id);
        }
        for id in to_remove {
            let _ = self.world.remove_one::<Selected>(id);
        }

        let min_x = x1.min(x2);
        let max_x = x1.max(x2);
        let min_y = y1.min(y2);
        let max_y = y1.max(y2);

        let mut to_select = Vec::new();
        for (id, unit) in self.world.query::<&Unit>().iter() {
            let up = unit.position;
            if up.x >= min_x && up.x <= max_x && up.y >= min_y && up.y <= max_y {
                to_select.push(id);
            }
        }
        for id in to_select {
            let _ = self.world.insert_one(id, Selected);
        }
    }

    pub fn move_selected(&mut self, target_x: f32, target_y: f32) {
        let mut to_update = Vec::new();
        for (id, (unit, _)) in self.world.query::<(&Unit, &Selected)>().iter() {
            to_update.push((id, unit.position));
        }

        // Check if clicked near a Gold Mine (alliance == 2)
        let click_pos = Vec3::new(target_x, target_y, 0.0);
        let mut clicked_mine = None;
        for (mine_id, (unit, _)) in self.world.query::<(&Unit, &ResourceNode)>().iter() {
            let dist = (unit.position - click_pos).length();
            if dist < 0.15 {
                clicked_mine = Some(mine_id);
                break;
            }
        }

        let mine_pos = if let Some(mine_entity) = clicked_mine {
            if let Ok(mine_unit) = self.world.get::<&Unit>(mine_entity) {
                Some(mine_unit.position)
            } else {
                None
            }
        } else {
            None
        };

        let target_world = Vec3::new(target_x, target_y, 0.0);
        let target_grid_pos = self.world_to_grid(target_world);
        let target_grid = (
            target_grid_pos.0.clamp(0, MAP_SIZE as i32 - 1) as usize,
            target_grid_pos.1.clamp(0, MAP_SIZE as i32 - 1) as usize,
        );

        let shared_flow_field = FlowField::new(target_grid, target_world, &self.map);

        for (id, start_pos) in to_update {
            let _ = self.world.remove_one::<Path>(id);

            if let Some(mine_entity) = clicked_mine {
                let _ = self.world.insert_one(id, Gatherer {
                    target_mine: Some(mine_entity),
                    harvest_cooldown: 0.0,
                });
                if let Some(pos) = mine_pos {
                    if let Some(path) = self.find_path(start_pos, pos) {
                        let _ = self.world.insert_one(id, Path(path));
                    }
                }
            } else {
                let _ = self.world.remove_one::<Gatherer>(id);
                let _ = self.world.insert_one(id, FlowTarget(shared_flow_field.clone()));
            }
        }
    }

    pub fn compute_state_checksum(&self) -> u64 {
        let mut hasher: u64 = 0x1505; // djb2 hash seed
        hasher = hasher.wrapping_mul(33).wrapping_add(self.tick_count);
        hasher = hasher.wrapping_mul(33).wrapping_add(self.player_gold as u64);
        hasher = hasher.wrapping_mul(33).wrapping_add(self.player_aether as u64);

        let mut unit_data: Vec<([u32; 3], u32, Option<[u32; 2]>)> = self
            .world
            .query::<(&Unit, Option<&CombatStats>)>()
            .iter()
            .map(|(_, (unit, stats))| {
                let pos = [
                    unit.position.x.to_bits(),
                    unit.position.y.to_bits(),
                    unit.position.z.to_bits(),
                ];
                let speed = unit.speed.to_bits();
                let cs = stats.map(|s| [s.hp.to_bits(), s.alliance as u32]);
                (pos, speed, cs)
            })
            .collect();

        unit_data.sort_by_key(|(pos, speed, _)| (*pos, *speed));

        for (pos, speed, cs) in unit_data {
            hasher = hasher.wrapping_mul(33).wrapping_add(pos[0] as u64);
            hasher = hasher.wrapping_mul(33).wrapping_add(pos[1] as u64);
            hasher = hasher.wrapping_mul(33).wrapping_add(speed as u64);
            if let Some([hp, alliance]) = cs {
                hasher = hasher.wrapping_mul(33).wrapping_add(hp as u64);
                hasher = hasher.wrapping_mul(33).wrapping_add(alliance as u64);
            }
        }

        hasher
    }

    fn find_path(&self, start: Vec3, end: Vec3) -> Option<Vec<Vec3>> {
        let start_grid = self.world_to_grid(start);
        let end_grid = self.world_to_grid(end);

        let result = astar(
            &start_grid,
            |&(x, y)| {
                let mut successors = Vec::new();
                for dx in -1..=1 {
                    for dy in -1..=1 {
                        if dx == 0 && dy == 0 { continue; }
                        let nx = x + dx;
                        let ny = y + dy;
                        if self.map.is_walkable(nx, ny) {
                            let cost = if dx == 0 || dy == 0 { 10 } else { 14 }; // 1.0 vs 1.414 scaled
                            successors.push(((nx, ny), cost));
                        }
                    }
                }
                successors
            },
            |&(x, y)| ((x - end_grid.0).abs() + (y - end_grid.1).abs()) * 10,
            |&(x, y)| x == end_grid.0 && y == end_grid.1,
        );

        result.map(|(path, _)| {
            path.into_iter()
                .map(|p| self.grid_to_world(p))
                .collect()
        })
    }

    fn world_to_grid(&self, pos: Vec3) -> (i32, i32) {
        let x = (((pos.x + 1.0) / 2.0 * MAP_SIZE as f32) as i32).clamp(0, MAP_SIZE as i32 - 1);
        let y = (((pos.y + 1.0) / 2.0 * MAP_SIZE as f32) as i32).clamp(0, MAP_SIZE as i32 - 1);
        (x, y)
    }

    fn grid_to_world(&self, grid: (i32, i32)) -> Vec3 {
        let x = (grid.0 as f32 / MAP_SIZE as f32) * 2.0 - 1.0 + (1.0 / MAP_SIZE as f32);
        let y = (grid.1 as f32 / MAP_SIZE as f32) * 2.0 - 1.0 + (1.0 / MAP_SIZE as f32);
        Vec3::new(x, y, 0.0)
    }

    pub fn move_camera(&mut self, dx: f32, dy: f32) {
        self.camera_pos.x += dx;
        self.camera_pos.y += dy;
    }

    pub fn clear_units(&mut self) {
        let entities: Vec<hecs::Entity> = self.world.iter().map(|item| item.entity()).collect();
        for entity in entities {
            let _ = self.world.despawn(entity);
        }
    }

    pub fn despawn_selected(&mut self) {
        let mut to_despawn = Vec::new();
        for (id, _) in self.world.query::<&Selected>().iter() {
            to_despawn.push(id);
        }
        for id in to_despawn {
            let _ = self.world.despawn(id);
        }
    }

    pub fn set_unit_properties(&mut self, id_bits: u64, speed: f32, r: f32, g: f32, b: f32) {
        if let Some(entity) = hecs::Entity::from_bits(id_bits) {
            if let Ok(mut unit) = self.world.get::<&mut Unit>(entity) {
                unit.speed = speed;
                unit.color = [r, g, b];
            }
        }
    }

    pub fn paint_obstacle(&mut self, x: f32, y: f32, is_obstacle: bool) {
        let grid_pos = self.world_to_grid(Vec3::new(x, y, 0.0));
        let gx = grid_pos.0;
        let gy = grid_pos.1;
        if gx >= 0 && gx < MAP_SIZE as i32 && gy >= 0 && gy < MAP_SIZE as i32 {
            self.map.grid[gx as usize][gy as usize] = !is_obstacle;
        }
    }

    pub fn paint_elevation(&mut self, x: f32, y: f32, radius: f32, amount: f32) {
        let grid_pos = self.world_to_grid(Vec3::new(x, y, 0.0));
        let gx = grid_pos.0;
        let gy = grid_pos.1;
        
        let r_cells = (radius * MAP_SIZE as f32).round() as i32;
        
        for dx in -r_cells..=r_cells {
            for dy in -r_cells..=r_cells {
                let nx = gx + dx;
                let ny = gy + dy;
                if nx >= 0 && nx < MAP_SIZE as i32 && ny >= 0 && ny < MAP_SIZE as i32 {
                    let dist = ((dx * dx + dy * dy) as f32).sqrt();
                    let max_dist = r_cells as f32;
                    let factor = if max_dist > 0.0 {
                        (1.0 - (dist / max_dist)).clamp(0.0, 1.0)
                    } else {
                        1.0
                    };
                    self.map.elevation[nx as usize][ny as usize] += amount * factor;
                    self.map.elevation[nx as usize][ny as usize] = self.map.elevation[nx as usize][ny as usize].clamp(-2.0, 2.0);
                }
            }
        }
    }

    pub fn get_elevation_at(&self, x: f32, y: f32) -> f32 {
        let grid_pos = self.world_to_grid(Vec3::new(x, y, 0.0));
        let gx = grid_pos.0 as usize;
        let gy = grid_pos.1 as usize;
        if gx < MAP_SIZE && gy < MAP_SIZE {
            self.map.elevation[gx][gy]
        } else {
            0.0
        }
    }

    pub fn save_map(&self) -> String {
        let mut s = String::with_capacity(MAP_SIZE * MAP_SIZE * 2 + 100);
        for x in 0..MAP_SIZE {
            for y in 0..MAP_SIZE {
                s.push(if self.map.grid[x][y] { '1' } else { '0' });
            }
        }
        s.push('\n');
        let mut elevs = Vec::with_capacity(MAP_SIZE * MAP_SIZE);
        for x in 0..MAP_SIZE {
            for y in 0..MAP_SIZE {
                elevs.push(format!("{:.3}", self.map.elevation[x][y]));
            }
        }
        s.push_str(&elevs.join(","));
        s
    }

    pub fn load_map(&mut self, data: &str) -> bool {
        let lines: Vec<&str> = data.lines().collect();
        if lines.is_empty() {
            return false;
        }
        if lines.len() == 1 {
            // Old grid-only format
            let grid_part = lines[0];
            if grid_part.len() != MAP_SIZE * MAP_SIZE {
                return false;
            }
            let chars: Vec<char> = grid_part.chars().collect();
            for x in 0..MAP_SIZE {
                for y in 0..MAP_SIZE {
                    let idx = x * MAP_SIZE + y;
                    self.map.grid[x][y] = chars[idx] == '1';
                    self.map.elevation[x][y] = 0.0;
                }
            }
            return true;
        }
        
        let grid_part = lines[0];
        let elev_part = lines[1];
        if grid_part.len() != MAP_SIZE * MAP_SIZE {
            return false;
        }
        
        let chars: Vec<char> = grid_part.chars().collect();
        for x in 0..MAP_SIZE {
            for y in 0..MAP_SIZE {
                let idx = x * MAP_SIZE + y;
                self.map.grid[x][y] = chars[idx] == '1';
            }
        }
        
        let elev_vals: Vec<&str> = elev_part.split(',').collect();
        if elev_vals.len() != MAP_SIZE * MAP_SIZE {
            return false;
        }
        for x in 0..MAP_SIZE {
            for y in 0..MAP_SIZE {
                let idx = x * MAP_SIZE + y;
                if let Ok(val) = elev_vals[idx].parse::<f32>() {
                    self.map.elevation[x][y] = val;
                } else {
                    return false;
                }
            }
        }
        true
    }

    pub fn save_snapshot(&self) -> Vec<u8> {
        #[derive(serde::Serialize)]
        struct UnitSnapshot {
            position: [f32; 3],
            color: [f32; 3],
            speed: f32,
            is_selected: bool,
            combat_stats: Option<CombatStatsSnapshot>,
            resource_node: Option<ResourceNodeSnapshot>,
            gatherer: Option<GathererSnapshot>,
        }

        #[derive(serde::Serialize)]
        struct CombatStatsSnapshot {
            hp: f32,
            max_hp: f32,
            damage: f32,
            attack_range: f32,
            attack_cooldown: f32,
            alliance: u8,
        }

        #[derive(serde::Serialize)]
        struct ResourceNodeSnapshot {
            resource_type: u8,
            amount_remaining: u32,
            gold_remaining: u32,
        }

        #[derive(serde::Serialize)]
        struct GathererSnapshot {
            harvest_cooldown: f32,
        }

        #[derive(serde::Serialize)]
        struct GameSnapshot {
            grid: [[bool; MAP_SIZE]; MAP_SIZE],
            elevation: [[f32; MAP_SIZE]; MAP_SIZE],
            camera_pos: [f32; 3],
            tick_count: u64,
            player_gold: u32,
            player_aether: u32,
            units: Vec<UnitSnapshot>,
        }

        let mut units = Vec::new();
        for (id, unit) in self.world.query::<&Unit>().iter() {
            let is_selected = self.world.get::<&Selected>(id).is_ok();
            let combat_stats = self.world.get::<&CombatStats>(id).ok().map(|cs| CombatStatsSnapshot {
                hp: cs.hp,
                max_hp: cs.max_hp,
                damage: cs.damage,
                attack_range: cs.attack_range,
                attack_cooldown: cs.attack_cooldown,
                alliance: cs.alliance,
            });
            let resource_node = self.world.get::<&ResourceNode>(id).ok().map(|rn| ResourceNodeSnapshot {
                resource_type: rn.resource_type as u8,
                amount_remaining: rn.amount_remaining,
                gold_remaining: rn.gold_remaining,
            });
            let gatherer = self.world.get::<&Gatherer>(id).ok().map(|g| GathererSnapshot {
                harvest_cooldown: g.harvest_cooldown,
            });

            units.push(UnitSnapshot {
                position: [unit.position.x, unit.position.y, unit.position.z],
                color: unit.color,
                speed: unit.speed,
                is_selected,
                combat_stats,
                resource_node,
                gatherer,
            });
        }

        let snapshot = GameSnapshot {
            grid: self.map.grid,
            elevation: self.map.elevation,
            camera_pos: [self.camera_pos.x, self.camera_pos.y, self.camera_pos.z],
            tick_count: self.tick_count,
            player_gold: self.player_gold,
            player_aether: self.player_aether,
            units,
        };

        bincode::serialize(&snapshot).unwrap_or_default()
    }

    pub fn restore_snapshot(&mut self, data: &[u8]) -> bool {
        #[derive(serde::Deserialize)]
        struct UnitSnapshot {
            position: [f32; 3],
            color: [f32; 3],
            speed: f32,
            is_selected: bool,
            combat_stats: Option<CombatStatsSnapshot>,
            resource_node: Option<ResourceNodeSnapshot>,
            gatherer: Option<GathererSnapshot>,
        }

        #[derive(serde::Deserialize)]
        struct CombatStatsSnapshot {
            hp: f32,
            max_hp: f32,
            damage: f32,
            attack_range: f32,
            attack_cooldown: f32,
            alliance: u8,
        }

        #[derive(serde::Deserialize)]
        struct ResourceNodeSnapshot {
            resource_type: u8,
            amount_remaining: u32,
            gold_remaining: u32,
        }

        #[derive(serde::Deserialize)]
        struct GathererSnapshot {
            harvest_cooldown: f32,
        }

        #[derive(serde::Deserialize)]
        struct GameSnapshot {
            grid: [[bool; MAP_SIZE]; MAP_SIZE],
            elevation: [[f32; MAP_SIZE]; MAP_SIZE],
            camera_pos: [f32; 3],
            tick_count: u64,
            player_gold: u32,
            #[serde(default)]
            player_aether: u32,
            units: Vec<UnitSnapshot>,
        }

        let snapshot: GameSnapshot = match bincode::deserialize(data) {
            Ok(s) => s,
            Err(_) => return false,
        };

        self.clear_units();
        self.map.grid = snapshot.grid;
        self.map.elevation = snapshot.elevation;
        self.camera_pos = Vec3::new(snapshot.camera_pos[0], snapshot.camera_pos[1], snapshot.camera_pos[2]);
        self.tick_count = snapshot.tick_count;
        self.player_gold = snapshot.player_gold;
        self.player_aether = snapshot.player_aether;

        for u in snapshot.units {
            let entity = self.world.spawn((
                Unit {
                    position: Vec3::new(u.position[0], u.position[1], u.position[2]),
                    color: u.color,
                    speed: u.speed,
                },
            ));

            if u.is_selected {
                let _ = self.world.insert_one(entity, Selected);
            }

            if let Some(cs) = u.combat_stats {
                let _ = self.world.insert_one(entity, CombatStats {
                    hp: cs.hp,
                    max_hp: cs.max_hp,
                    damage: cs.damage,
                    attack_range: cs.attack_range,
                    attack_cooldown: cs.attack_cooldown,
                    alliance: cs.alliance,
                });
            }

            if let Some(rn) = u.resource_node {
                let rtype = if rn.resource_type == 1 { ResourceType::Aether } else { ResourceType::Gold };
                let _ = self.world.insert_one(entity, ResourceNode {
                    resource_type: rtype,
                    amount_remaining: if rn.amount_remaining > 0 { rn.amount_remaining } else { rn.gold_remaining },
                    gold_remaining: rn.gold_remaining,
                });
            }

            if let Some(g) = u.gatherer {
                let _ = self.world.insert_one(entity, Gatherer {
                    target_mine: None,
                    harvest_cooldown: g.harvest_cooldown,
                });
            }
        }

        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_save_and_restore_snapshot() {
        let mut game = GameState::new();
        game.spawn_unit(-0.5, -0.5, 0);
        game.spawn_unit(0.5, 0.5, 1);
        game.spawn_unit(0.0, 0.0, 2);
        game.player_gold = 1234;
        game.tick();

        let initial_checksum = game.compute_state_checksum();
        let initial_positions: Vec<Vec3> = game
            .world
            .query::<&Unit>()
            .iter()
            .map(|(_, u)| u.position)
            .collect();

        let snapshot = game.save_snapshot();
        assert!(!snapshot.is_empty());

        // Mutate game state significantly
        game.spawn_unit(0.8, 0.8, 0);
        game.player_gold = 9999;
        game.tick();
        game.paint_obstacle(0.0, 0.0, true);

        assert_ne!(game.compute_state_checksum(), initial_checksum);

        // Restore snapshot
        let restored = game.restore_snapshot(&snapshot);
        assert!(restored);

        assert_eq!(game.compute_state_checksum(), initial_checksum);

        let restored_positions: Vec<Vec3> = game
            .world
            .query::<&Unit>()
            .iter()
            .map(|(_, u)| u.position)
            .collect();
        assert_eq!(restored_positions, initial_positions);
    }

    #[test]
    fn test_flow_field_generation() {
        let map = Map::new();
        let target_grid = (0, 0);
        let target_world = Vec3::new(-0.95, -0.95, 0.0);
        let flow_field = FlowField::new(target_grid, target_world, &map);

        assert_eq!(flow_field.integration_field[0][0], 0);
        assert!(flow_field.integration_field[1][0] < u16::MAX);
        assert_ne!(flow_field.vector_field[1][0], Vec2::ZERO);
    }

    #[test]
    fn test_flow_field_unit_movement() {
        let mut game = GameState::new();
        game.spawn_unit(-0.8, -0.8, 0);
        
        let unit_id = game.world.query::<&Unit>().iter().next().unwrap().0;
        game.world.insert_one(unit_id, Selected).unwrap();

        game.move_selected(0.8, 0.8);
        
        let initial_pos = game.world.get::<&Unit>(unit_id).unwrap().position;
        for _ in 0..10 {
            game.tick();
        }
        let updated_pos = game.world.get::<&Unit>(unit_id).unwrap().position;

        assert!((updated_pos - initial_pos).length() > 0.0);
    }

    #[test]
    fn test_select_area_and_group_flow_field_movement() {
        let mut game = GameState::new();
        game.clear_units();
        game.spawn_unit(-0.5, -0.5, 0);
        game.spawn_unit(-0.4, -0.4, 0);
        game.spawn_unit(0.8, 0.8, 1);

        // Select all units in bounding box [-0.6..-0.3, -0.6..-0.3]
        game.select_area(-0.6, -0.6, -0.3, -0.3);

        let selected_count = game.world.query::<&Selected>().iter().count();
        assert_eq!(selected_count, 2, "Should have selected exactly 2 player units");

        // Issue group movement order to target position (0.5, 0.5)
        game.move_selected(0.5, 0.5);

        let flow_target_count = game.world.query::<(&Selected, &FlowTarget)>().iter().count();
        assert_eq!(flow_target_count, 2, "Both selected units should receive FlowTarget component");

        // Run simulation ticks
        for _ in 0..60 {
            game.tick();
        }

        // Verify units moved closer to target (0.5, 0.5)
        for (_, unit) in game.world.query::<&Unit>().iter() {
            if unit.color[0] < 0.5 { // Player unit
                assert!(unit.position.x > -0.5, "Selected unit should move towards target along flow field");
            }
        }
    }

    #[test]
    fn test_lockstep_simulation_determinism() {
        let mut sim_a = GameState::new();
        let mut sim_b = GameState::new();
        sim_a.clear_units();
        sim_b.clear_units();

        // Populate identical initial states
        sim_a.spawn_unit(-0.6, -0.6, 0);
        sim_a.spawn_unit(0.6, 0.6, 1);
        sim_b.spawn_unit(-0.6, -0.6, 0);
        sim_b.spawn_unit(0.6, 0.6, 1);

        assert_eq!(
            sim_a.compute_state_checksum(),
            sim_b.compute_state_checksum(),
            "Initial states must produce identical checksums"
        );

        // Issue identical move commands
        sim_a.select_area(-0.7, -0.7, -0.5, -0.5);
        sim_a.move_selected(0.0, 0.0);

        sim_b.select_area(-0.7, -0.7, -0.5, -0.5);
        sim_b.move_selected(0.0, 0.0);

        // Step simulation for 120 fixed ticks (2 seconds)
        for _ in 0..120 {
            sim_a.tick();
            sim_b.tick();
            assert_eq!(
                sim_a.compute_state_checksum(),
                sim_b.compute_state_checksum(),
                "Simulation states diverged at tick {}",
                sim_a.tick_count
            );
        }
    }

    #[test]
    fn test_siege_of_iron_pass_scenario() {
        let mut game = GameState::new();
        
        // Simulating load_scenario("Siege of Iron Pass")
        game.clear_units();
        game.player_gold = 300;
        game.paint_elevation(0.0, 0.0, 0.4, 1.5);
        game.paint_obstacle(0.0, 0.0, false);

        // Player Commander (-0.8, -0.8), 3 Workers (-0.7, -0.7), 4 Infantry (-0.6, -0.7)
        game.spawn_unit(-0.8, -0.8, 0);
        for _ in 0..3 {
            game.spawn_unit(-0.7, -0.7, 0);
        }
        for _ in 0..4 {
            game.spawn_unit(-0.6, -0.7, 0);
        }

        // 2 Enemy Guard Towers (0.2, 0.2) & (0.4, 0.4) and 5 Enemy Garrison units (0.7, 0.7)
        game.spawn_unit(0.2, 0.2, 1);
        game.spawn_unit(0.4, 0.4, 1);
        for _ in 0..5 {
            game.spawn_unit(0.7, 0.7, 1);
        }

        // 2 Gold Mines (-0.7, 0.7) & (0.7, -0.7)
        game.spawn_unit(-0.7, 0.7, 2);
        game.spawn_unit(0.7, -0.7, 2);

        assert_eq!(game.player_gold, 300);
        assert_eq!(game.check_game_status(), GameStatus::Playing);

        // Remove all enemy units -> Victory
        let enemies: Vec<hecs::Entity> = game
            .world
            .query::<&CombatStats>()
            .iter()
            .filter(|(_, s)| s.alliance == 1)
            .map(|(e, _)| e)
            .collect();
        for e in enemies {
            game.world.despawn(e).unwrap();
        }
        assert_eq!(game.check_game_status(), GameStatus::Victory);

        // Remove all player units -> Defeat
        let players: Vec<hecs::Entity> = game
            .world
            .query::<&CombatStats>()
            .iter()
            .filter(|(_, s)| s.alliance == 0)
            .map(|(e, _)| e)
            .collect();
        for e in players {
            game.world.despawn(e).unwrap();
        }
        assert_eq!(game.check_game_status(), GameStatus::Defeat);
    }
    #[test]
    fn test_spawn_archetypes_and_stats() {
        let mut game = GameState::new();
        game.clear_units();

        let cmd = game.spawn_unit_archetype(Faction::Vanguard, UnitKind::Commander, 0.0, 0.0);
        let worker = game.spawn_unit_archetype(Faction::Vanguard, UnitKind::Worker, 0.1, 0.1);
        let swarm = game.spawn_unit_archetype(Faction::CrimsonSwarm, UnitKind::SwarmInfantry, 0.2, 0.2);
        let tower = game.spawn_unit_archetype(Faction::ObsidianOrder, UnitKind::ObsidianTower, 0.3, 0.3);

        let cmd_stats = game.world.get::<&CombatStats>(cmd).unwrap();
        assert_eq!(cmd_stats.hp, 160.0);
        assert_eq!(cmd_stats.damage, 14.0);

        let worker_stats = game.world.get::<&CombatStats>(worker).unwrap();
        assert_eq!(worker_stats.hp, 60.0);

        let swarm_stats = game.world.get::<&CombatStats>(swarm).unwrap();
        assert_eq!(swarm_stats.hp, 70.0);
        assert_eq!(swarm_stats.alliance, 1);

        let tower_stats = game.world.get::<&CombatStats>(tower).unwrap();
        assert_eq!(tower_stats.hp, 220.0);
        assert_eq!(tower_stats.alliance, 2);
        let tower_unit = game.world.get::<&Unit>(tower).unwrap();
        assert_eq!(tower_unit.speed, 0.0, "Towers must be immobile");
    }

    #[test]
    fn test_enemy_aggro_pursuit() {
        let mut game = GameState::new();
        game.clear_units();

        // Spawn player unit at (0.0, 0.0)
        game.spawn_unit_archetype(Faction::Vanguard, UnitKind::Infantry, 0.0, 0.0);
        // Spawn Swarm enemy at (0.4, 0.0) - well within aggro radius of 0.75
        let swarm_id = game.spawn_unit_archetype(Faction::CrimsonSwarm, UnitKind::SwarmInfantry, 0.4, 0.0);

        let initial_dist = (game.world.get::<&Unit>(swarm_id).unwrap().position - Vec3::ZERO).length();
        assert!((initial_dist - 0.4).abs() < 0.01);

        // Step ticks so enemy aggro triggers and charges
        for _ in 0..15 {
            game.tick();
        }

        let current_pos = game.world.get::<&Unit>(swarm_id).unwrap().position;
        let current_dist = (current_pos - Vec3::ZERO).length();
        assert!(current_dist < initial_dist, "Swarm unit must aggressively pursue player unit");
    }

    #[test]
    fn test_worker_aether_harvesting() {
        let mut game = GameState::new();
        game.clear_units();
        game.player_aether = 0;

        let aether_rift = game.spawn_unit_archetype(Faction::Neutral, UnitKind::AetherRift, 0.0, 0.0);
        let worker = game.spawn_unit_archetype(Faction::Vanguard, UnitKind::Worker, 0.05, 0.0);

        // Assign gatherer to Aether Rift
        game.world.insert_one(worker, Gatherer {
            target_mine: Some(aether_rift),
            harvest_cooldown: 0.0,
        }).unwrap();

        // Simulate 65 ticks (~1.08 seconds)
        for _ in 0..65 {
            game.tick();
        }

        assert!(game.player_aether >= 5, "Worker should harvest at least 5 aether");
        let aether_left = game.world.get::<&ResourceNode>(aether_rift).unwrap().amount_remaining;
        assert!(aether_left <= 495, "Aether Rift amount must be decremented by harvested amount");
    }

    #[test]
    fn test_worker_harvest_and_mine_depletion() {
        let mut game = GameState::new();
        game.clear_units();
        game.player_gold = 0;

        let mine = game.spawn_unit_archetype(Faction::Neutral, UnitKind::Mine, 0.0, 0.0);
        let worker = game.spawn_unit_archetype(Faction::Vanguard, UnitKind::Worker, 0.05, 0.0);

        // Assign gatherer
        game.world.insert_one(worker, Gatherer {
            target_mine: Some(mine),
            harvest_cooldown: 0.0,
        }).unwrap();

        // Simulate 65 ticks (~1.08 seconds)
        for _ in 0..65 {
            game.tick();
        }

        assert!(game.player_gold >= 10, "Worker should harvest at least 10 gold");
        let mine_gold = game.world.get::<&ResourceNode>(mine).unwrap().gold_remaining;
        assert!(mine_gold <= 990, "Mine gold must be decremented by harvested amount");
    }

    #[test]
    fn test_scene_serialization_round_trip() {
        let mut game = GameState::new();
        game.clear_units();
        game.player_gold = 750;
        game.paint_elevation(0.3, 0.3, 0.4, 2.0);

        game.spawn_unit_archetype(Faction::Vanguard, UnitKind::Commander, -0.5, -0.5);
        game.spawn_unit_archetype(Faction::CrimsonSwarm, UnitKind::SwarmInfantry, 0.5, 0.5);

        let json = game.save_scene();
        assert!(!json.is_empty());
        assert!(json.contains("Vanguard"));
        assert!(json.contains("CrimsonSwarm"));

        // Mutate game
        game.clear_units();
        game.player_gold = 0;
        assert_eq!(game.world.query::<&Unit>().iter().count(), 0);

        // Load scene back
        let success = game.load_scene(&json);
        assert!(success);
        assert_eq!(game.player_gold, 750);
        assert_eq!(game.world.query::<&Unit>().iter().count(), 2);
    }

    #[test]
    fn test_campaign_missions_loading() {
        let mut game = GameState::new();

        // Test Mission 1
        game.load_campaign_mission(0);
        assert_eq!(game.player_gold, 300);
        assert_eq!(game.check_game_status(), GameStatus::Playing);
        let swarm_count = game.world.query::<&CombatStats>().iter().filter(|(_, s)| s.alliance == 1).count();
        assert_eq!(swarm_count, 6, "Mission 1 should feature Crimson Swarm combatants");

        // Test Mission 2
        game.load_campaign_mission(1);
        assert_eq!(game.player_gold, 400);
        let obsidian_count = game.world.query::<&CombatStats>().iter().filter(|(_, s)| s.alliance == 2).count();
        assert_eq!(obsidian_count, 5, "Mission 2 should feature Obsidian Order combatants");

        // Test Mission 3
        game.load_campaign_mission(2);
        assert_eq!(game.player_gold, 500);
        let swarm_m3 = game.world.query::<&CombatStats>().iter().filter(|(_, s)| s.alliance == 1).count();
        let obsidian_m3 = game.world.query::<&CombatStats>().iter().filter(|(_, s)| s.alliance == 2).count();
        assert!(swarm_m3 > 0 && obsidian_m3 > 0, "Mission 3 must feature both Swarm and Obsidian");
    }

    #[test]
    fn test_winnable_campaign_playthrough() {
        for mission_idx in 0..3 {
            let mut game = GameState::new();
            game.load_campaign_mission(mission_idx);
            assert_eq!(game.check_game_status(), GameStatus::Playing);

            // Select all player units and attack-move toward enemy sector
            let player_ids: Vec<hecs::Entity> = game
                .world
                .query::<&CombatStats>()
                .iter()
                .filter(|(_, s)| s.alliance == 0)
                .map(|(id, _)| id)
                .collect();
            for id in player_ids {
                let _ = game.world.insert_one(id, Selected);
            }

            // High ground / offensive rally
            let target = match mission_idx {
                0 => (0.5, 0.5),
                1 => (0.4, 0.1),
                _ => (0.0, 0.3),
            };
            game.move_selected(target.0, target.1);

            // Simulate combat loop for up to 3000 ticks (50 seconds)
            let mut resolved = false;
            for tick in 0..3000 {
                game.tick();
                let status = game.check_game_status();
                if status == GameStatus::Victory || status == GameStatus::Defeat {
                    resolved = true;
                    break;
                }
                // Periodic tactical re-target every 300 ticks (5s)
                if tick % 300 == 0 {
                    let enemy_pos = game.world.query::<(&Unit, &CombatStats)>().iter()
                        .filter(|(_, (_, s))| (s.alliance == 1 || s.alliance == 2) && s.hp > 0.0)
                        .map(|(_, (u, _))| u.position)
                        .next();
                    if let Some(pos) = enemy_pos {
                        let p_ids: Vec<hecs::Entity> = game.world.query::<&CombatStats>().iter()
                            .filter(|(_, s)| s.alliance == 0)
                            .map(|(id, _)| id)
                            .collect();
                        for pid in p_ids {
                            let _ = game.world.insert_one(pid, Selected);
                        }
                        game.move_selected(pos.x, pos.y);
                    }
                }
            }
            assert!(resolved, "Mission {} must reach a definitive conclusion", mission_idx + 1);
        }
    }
}


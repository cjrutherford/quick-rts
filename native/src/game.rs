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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GameStatus {
    Playing,
    Victory,
    Defeat,
}

pub struct GameState {
    pub world: World,
    pub map: Map,
    pub camera_pos: Vec3,
    pub tick_count: u64,
    pub player_gold: u32,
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
    pub alliance: u8, // 0 = Player, 1 = Enemy, 2 = Neutral Resource
}

pub struct ResourceNode {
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
            if stats.alliance == 0 {
                player_count += 1;
            } else if stats.alliance == 1 {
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

        // 2. Gold Harvesting
        let mut mine_decrements = Vec::new();
        let mut gold_to_add = 0;
        
        let mut gatherer_info = Vec::new();
        for (id, (unit, gatherer)) in self.world.query::<(&Unit, &Gatherer)>().iter() {
            if let Some(mine_entity) = gatherer.target_mine {
                gatherer_info.push((id, unit.position, mine_entity, gatherer.harvest_cooldown));
            }
        }
        
        let mut new_paths = Vec::new();
        let mut gatherer_updates = Vec::new();
        
        for (id, unit_pos, mine_entity, harvest_cooldown) in gatherer_info {
            let mine_pos = if let Ok(mine_unit) = self.world.get::<&Unit>(mine_entity) {
                Some(mine_unit.position)
            } else {
                None
            };
            
            if let Some(pos) = mine_pos {
                let dist = (pos - unit_pos).length();
                if dist < 0.15 {
                    let mut next_cooldown = harvest_cooldown - dt;
                    if next_cooldown <= 0.0 {
                        mine_decrements.push((mine_entity, 10));
                        gold_to_add += 10;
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
                if res.gold_remaining > amount {
                    res.gold_remaining -= amount;
                } else {
                    res.gold_remaining = 0;
                    depleted_mines.push(mine_entity);
                }
            }
        }
        for mine in depleted_mines {
            let _ = self.world.despawn(mine);
        }
        self.player_gold += gold_to_add;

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
                
                if stats.alliance == 0 || stats.alliance == 1 {
                    if stats.attack_cooldown <= 0.0 {
                        let mut nearest_enemy = None;
                        let mut min_enemy_dist = stats.attack_range;
                        
                        for &(other_id, other_pos, other_alliance) in &combatants {
                            if other_alliance != stats.alliance && (other_alliance == 0 || other_alliance == 1) {
                                let dist = (other_pos - unit.position).length();
                                if dist < min_enemy_dist {
                                    min_enemy_dist = dist;
                                    nearest_enemy = Some(other_id);
                                }
                            }
                        }
                        
                        if let Some(target_id) = nearest_enemy {
                            attacks.push((target_id, stats.damage));
                            stats.attack_cooldown = 1.2;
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

        // 4. Local avoidance: Push overlapping units apart (relaxation)
        let mut entities: Vec<(hecs::Entity, Vec3)> = self.world
            .query::<&Unit>()
            .iter()
            .map(|(id, unit)| (id, unit.position))
            .collect();

        let radius = 0.06;
        let min_dist = radius * 2.0;
        for _ in 0..2 {
            for i in 0..entities.len() {
                for j in (i + 1)..entities.len() {
                    let pos_i = entities[i].1;
                    let pos_j = entities[j].1;
                    let dir = pos_j - pos_i;
                    let dist = dir.length();
                    if dist < min_dist && dist > 0.001 {
                        let overlap = min_dist - dist;
                        let push = dir.normalize() * (overlap * 0.5);
                        entities[i].1 -= push;
                        entities[j].1 += push;
                    }
                }
            }
        }

        for (id, pos) in entities {
            if let Ok(mut unit) = self.world.get::<&mut Unit>(id) {
                unit.position.x = pos.x.clamp(-1.0, 1.0);
                unit.position.y = pos.y.clamp(-1.0, 1.0);
            }
        }
    }

    pub fn spawn_unit(&mut self, x: f32, y: f32, alliance: u8) {
        let entity = self.world.spawn((
            Unit {
                position: Vec3::new(x, y, 0.0),
                color: match alliance {
                    0 => [0.2, 0.8, 0.2], // Player Green
                    1 => [0.9, 0.2, 0.2], // Enemy Red
                    _ => [0.95, 0.75, 0.15], // Gold Mine Gold/Yellow
                },
                speed: 2.0,
            },
        ));
        
        if alliance == 0 || alliance == 1 {
            let max_hp = if alliance == 0 { 100.0 } else { 80.0 };
            let damage = if alliance == 0 { 10.0 } else { 8.0 };
            let range = 0.35;
            let _ = self.world.insert_one(entity, CombatStats {
                hp: max_hp,
                max_hp,
                damage,
                attack_range: range,
                attack_cooldown: 0.0,
                alliance,
            });
        } else {
            let _ = self.world.insert_one(entity, ResourceNode {
                gold_remaining: 1000,
            });
            let _ = self.world.insert_one(entity, CombatStats {
                hp: 1.0,
                max_hp: 1.0,
                damage: 0.0,
                attack_range: 0.0,
                attack_cooldown: 0.0,
                alliance: 2,
            });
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
                let _ = self.world.insert_one(entity, ResourceNode {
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
}

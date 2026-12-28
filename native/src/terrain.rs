//! Terrain appearance: biomes and the colours they are drawn in.
//!
//! Everything here exists so that **one** function decides what a piece of ground
//! looks like. That matters more than it sounds. The renderer shades terrain in a
//! WGSL shader and the editor's minimap draws it in Dart; the original code had a
//! copy of the palette in each, plus a comment in the shader reminding the next
//! reader to keep them in step. A terrain palette maintained by hand in two
//! languages does not stay in step -- it diverges quietly, and the symptom is a
//! minimap that lies about the map.
//!
//! So the palette lives here, on the CPU, and both consumers are told what to
//! draw:
//!
//! * [GameState::appearance_grid] feeds the renderer's terrain instances, so the
//!   battlefield and the minimap are literally the same numbers.
//! * [GameState::appearance_grid_json] feeds the Dart minimap.
//!
//! The shader keeps only the things that genuinely need to run per pixel:
//! lighting, water motion, and distance fog.
//!
//! # Biomes are derived, never stored
//!
//! A biome is a function of elevation and how steep the ground is, so storing it
//! would create a second source of truth that could contradict the terrain it
//! describes. Author authors place *water*; biomes emerge from what they place.
//!
//! The trade-off is deliberate and worth stating: you cannot paint a "grass on a
//! mountain" biome directly. You paint the mountain, and the grass goes where the
//! mountain is not steep. That is the behaviour a heightmap should have.

use crate::game::GameState;
#[cfg(test)]
use crate::game::MAP_SIZE;
use serde::{Deserialize, Serialize};

/// Regional biome theme giving each campaign map a distinct visual world,
/// palette, water tint, and environmental flora/geology.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MapTheme {
    #[default]
    Temperate,
    Badlands,
    Swamp,
    Obsidian,
    Frost,
    Ashlands,
}

impl MapTheme {
    pub fn as_str(self) -> &'static str {
        match self {
            MapTheme::Temperate => "temperate",
            MapTheme::Badlands => "badlands",
            MapTheme::Swamp => "swamp",
            MapTheme::Obsidian => "obsidian",
            MapTheme::Frost => "frost",
            MapTheme::Ashlands => "ashlands",
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            MapTheme::Temperate => "Alpine Valley",
            MapTheme::Badlands => "Redrock Badlands",
            MapTheme::Swamp => "Sunken Marsh",
            MapTheme::Obsidian => "Basalt Wastes",
            MapTheme::Frost => "Frozen Glacier",
            MapTheme::Ashlands => "Volcanic Caldera",
        }
    }

    pub fn hash_tag(self) -> u64 {
        match self {
            MapTheme::Temperate => 1,
            MapTheme::Badlands => 2,
            MapTheme::Swamp => 3,
            MapTheme::Obsidian => 4,
            MapTheme::Frost => 5,
            MapTheme::Ashlands => 6,
        }
    }
}

/// What kind of ground a cell is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Biome {
    /// Below the waterline. Rendered as a surface, not as ground.
    Water,
    /// Low, flat, and near water: silt and sand.
    Shore,
    /// The default: temperate ground.
    Grass,
    /// Dry, low ground away from water.
    Steppe,
    /// Steep enough that soil gives way to stone.
    Rock,
    /// High ground, above the treeline.
    Highland,
    /// The highest ground.
    Snow,
}

impl Biome {
    /// Stable, short, human-readable name. Used by the editor and the tests.
    pub fn name(self) -> &'static str {
        match self {
            Biome::Water => "water",
            Biome::Shore => "shore",
            Biome::Grass => "grass",
            Biome::Steppe => "steppe",
            Biome::Rock => "rock",
            Biome::Highland => "highland",
            Biome::Snow => "snow",
        }
    }

    /// Base albedo for the default temperate theme, before lighting.
    pub fn color(self) -> [f32; 3] {
        self.color_for_theme(MapTheme::Temperate)
    }

    /// Theme-aware base albedo, before lighting.
    ///
    /// Every theme keeps the three things a player must read apart actually
    /// apart: walkable ground, steep cliffs, and impassable water/lava.
    pub fn color_for_theme(self, theme: MapTheme) -> [f32; 3] {
        match theme {
            MapTheme::Temperate => match self {
                Biome::Water => [0.13, 0.28, 0.42],
                Biome::Shore => [0.66, 0.61, 0.42],
                Biome::Grass => [0.27, 0.47, 0.21],
                Biome::Steppe => [0.52, 0.47, 0.26],
                Biome::Rock => [0.47, 0.43, 0.39],
                Biome::Highland => [0.33, 0.40, 0.30],
                Biome::Snow => [0.90, 0.93, 0.97],
            },
            MapTheme::Badlands => match self {
                Biome::Water => [0.12, 0.38, 0.42],
                Biome::Shore => [0.76, 0.64, 0.42],
                Biome::Grass => [0.62, 0.45, 0.27],
                Biome::Steppe => [0.56, 0.34, 0.20],
                Biome::Rock => [0.46, 0.26, 0.19],
                Biome::Highland => [0.68, 0.46, 0.29],
                Biome::Snow => [0.84, 0.72, 0.56],
            },
            MapTheme::Swamp => match self {
                Biome::Water => [0.10, 0.33, 0.25],
                Biome::Shore => [0.34, 0.38, 0.23],
                Biome::Grass => [0.20, 0.37, 0.22],
                Biome::Steppe => [0.31, 0.36, 0.20],
                Biome::Rock => [0.30, 0.31, 0.29],
                Biome::Highland => [0.26, 0.33, 0.24],
                Biome::Snow => [0.58, 0.64, 0.58],
            },
            MapTheme::Obsidian => match self {
                Biome::Water => [0.24, 0.16, 0.46],
                Biome::Shore => [0.32, 0.27, 0.42],
                Biome::Grass => [0.23, 0.21, 0.30],
                Biome::Steppe => [0.30, 0.25, 0.38],
                Biome::Rock => [0.18, 0.16, 0.24],
                Biome::Highland => [0.35, 0.29, 0.45],
                Biome::Snow => [0.64, 0.58, 0.78],
            },
            MapTheme::Frost => match self {
                Biome::Water => [0.14, 0.40, 0.56],
                Biome::Shore => [0.64, 0.74, 0.82],
                Biome::Grass => [0.74, 0.82, 0.88],
                Biome::Steppe => [0.58, 0.68, 0.76],
                Biome::Rock => [0.36, 0.42, 0.50],
                Biome::Highland => [0.66, 0.75, 0.84],
                Biome::Snow => [0.92, 0.96, 1.00],
            },
            MapTheme::Ashlands => match self {
                Biome::Water => [0.58, 0.20, 0.08],
                Biome::Shore => [0.38, 0.24, 0.19],
                Biome::Grass => [0.26, 0.23, 0.22],
                Biome::Steppe => [0.34, 0.26, 0.22],
                Biome::Rock => [0.20, 0.18, 0.19],
                Biome::Highland => [0.38, 0.28, 0.25],
                Biome::Snow => [0.62, 0.56, 0.54],
            },
        }
    }
}

/// Elevation below which open water is rendered, in the same units as
/// `Map::elevation`.
///
/// Only used for shading the *edge* of a water body; whether a cell is water is
/// the explicit mask, not a comparison against this.
pub const WATER_SHORE_LEVEL: f32 = 0.08;

/// Above this elevation, ground is alpine whatever its steepness.
pub const SNOW_LEVEL: f32 = 1.55;

/// Above this elevation, ground is highland.
pub const HIGHLAND_LEVEL: f32 = 1.05;

/// Above this elevation, ground is dry steppe.
pub const STEPPE_LEVEL: f32 = 0.55;

/// Steepness, in elevation units per cell, above which ground becomes rock.
///
/// Roughly a 30-degree slope on a 20x20 grid. Chosen so that the ridge the
/// missions paint reads as a cliff rather than as a gentle hill -- a pass you can
/// walk over should not look like a wall you cannot.
pub const ROCK_SLOPE: f32 = 0.16;

/// Steepness above which even high ground is bare stone.
pub const CLIFF_SLOPE: f32 = 0.34;

/// How far a cell looks for water when deciding whether it is a shore, in cells.
const SHORE_RANGE: i32 = 2;

/// Classifies a cell from its height and the steepness around it.
///
/// `slope` is elevation change per cell; `near_water` is whether water is within
/// [SHORE_RANGE].
pub fn biome_at(elevation: f32, slope: f32, near_water: bool) -> Biome {
    if elevation <= WATER_SHORE_LEVEL && near_water {
        return Biome::Shore;
    }
    // Snow is checked before steepness on purpose. A steep peak above the snow
    // line is still alpine; reading it as bare rock because it is pointy is how
    // the tallest terrain on the map ends up looking like the least interesting.
    if elevation >= SNOW_LEVEL {
        return Biome::Snow;
    }
    if slope >= CLIFF_SLOPE {
        return Biome::Rock;
    }
    if elevation >= HIGHLAND_LEVEL {
        return Biome::Highland;
    }
    if slope >= ROCK_SLOPE {
        return Biome::Rock;
    }
    if elevation >= STEPPE_LEVEL {
        return Biome::Steppe;
    }
    if near_water {
        Biome::Shore
    } else {
        Biome::Grass
    }
}

/// Steepness around a cell, as the mean absolute elevation change to its four
/// orthogonal neighbours.
///
/// Mean rather than max on purpose. A single noisy cell should not turn a meadow
/// into a cliff, and max makes the biome map flicker as the brush moves.
fn slope_at(game: &GameState, x: usize, y: usize) -> f32 {
    let mut total = 0.0;
    let mut count = 0.0;
    for (dx, dy) in [(1i32, 0i32), (-1, 0), (0, 1), (0, -1)] {
        let nx = x as i32 + dx;
        let ny = y as i32 + dy;
        if nx < 0 || ny < 0 || nx >= game.map.size() as i32 || ny >= game.map.size() as i32 {
            // Off-map counts as flat, so a map edge does not read as a cliff.
            continue;
        }
        total += (game.map.elevation[nx as usize][ny as usize] - game.map.elevation[x][y]).abs();
        count += 1.0;
    }
    if count == 0.0 { 0.0 } else { total / count }
}

/// Whether water is within [SHORE_RANGE] of this cell.
fn near_water(game: &GameState, x: usize, y: usize) -> bool {
    for dy in -SHORE_RANGE..=SHORE_RANGE {
        for dx in -SHORE_RANGE..=SHORE_RANGE {
            let nx = x as i32 + dx;
            let ny = y as i32 + dy;
            if nx < 0 || ny < 0 || nx >= game.map.size() as i32 || ny >= game.map.size() as i32 {
                continue;
            }
            if game.map.water[nx as usize][ny as usize] {
                return true;
            }
        }
    }
    false
}

/// The biome of one cell.
pub fn cell_biome(game: &GameState, x: usize, y: usize) -> Biome {
    if game.map.water[x][y] {
        return Biome::Water;
    }
    // An authored obstacle is bare rock whatever its height: the author put a
    // cliff there on purpose.
    if !game.map.grid[x][y] {
        return Biome::Rock;
    }
    // Surface the actual traversal boundary at any map resolution. Ignore
    // water here so a carved basin still has its natural shoreline.
    let n = game.map.size();
    if [
        (x.saturating_sub(1), y),
        ((x + 1).min(n - 1), y),
        (x, y.saturating_sub(1)),
        (x, (y + 1).min(n - 1)),
    ]
    .into_iter()
    .any(|(u, v)| {
        !game.map.water[u][v]
            && (game.map.elevation[x][y] - game.map.elevation[u][v]).abs()
                > game.map.max_step_rise()
    }) {
        return Biome::Rock;
    }
    biome_at(
        game.map.elevation[x][y],
        slope_at(game, x, y),
        near_water(game, x, y),
    )
}

pub(crate) fn snowy_pass(game: &GameState) -> bool {
    game.map.theme == MapTheme::Frost
        && game
            .mission
            .as_ref()
            .is_some_and(|m| m.mission_id == "mission_1_siege_of_iron_pass")
}

/// The drawn colour of one cell, before lighting.
///
/// Slight per-cell variation keeps a large flat field from reading as one flat
/// wash of paint, which is the tell that gives away a heightmap with no texture.
///
/// The variation is a deterministic hash of the cell coordinates rather than
/// noise, so the same cell always gets the same tint: the minimap and the
/// battlefield agree, and a screenshot taken twice looks the same.
pub fn cell_color(game: &GameState, x: usize, y: usize) -> [f32; 3] {
    let biome = cell_biome(game, x, y);
    let mut base = match game.theater.surfaces.get(x).and_then(|r| r.get(y)) {
        Some(1 | 5) if biome != Biome::Rock => {
            let earth = [0.49, 0.36, 0.22];
            let ground = biome.color_for_theme(game.map.theme);
            let wear = if game.theater.surfaces[x][y] == 1 {
                0.84
            } else {
                0.38
            };
            std::array::from_fn(|i| ground[i] + (earth[i] - ground[i]) * wear)
        }
        Some(s @ (2 | 3)) => {
            let laid = if *s == 2 {
                [0.28, 0.52, 0.54]
            } else {
                [0.54, 0.48, 0.38]
            };
            let ground = biome.color_for_theme(game.map.theme);
            let over = over_water(game, x, y);
            std::array::from_fn(|i| ground[i] + (laid[i] - ground[i]) * over)
        }
        Some(4) => [0.38, 0.35, 0.33],
        _ => biome.color_for_theme(game.map.theme),
    };

    // Wind-polished blue ice between banks of snow. Bake the drifts into the
    // cached ground colors so the compact and full shaders see the same road.
    if snowy_pass(game) && biome != Biome::Water {
        let u = x as f32 / game.map.size() as f32;
        let v = y as f32 / game.map.size() as f32;
        let drift =
            (u * 47. + v * 83. + (v * 69.).sin() * 1.8).sin() + 0.48 * (v * 211. + u * 137.).sin();
        let snow = (0.55 + 0.28 * drift + 0.18 * game.map.elevation[x][y]).clamp(0., 1.);
        let surface = game.theater.surfaces.get(x).and_then(|row| row.get(y));
        base = match surface {
            Some(4) => [0.24, 0.30, 0.41],
            Some(1) if biome != Biome::Rock => [0.40, 0.35, 0.32],
            Some(5) if biome != Biome::Rock => [0.62, 0.62, 0.62],
            Some(2 | 3) => base,
            _ if matches!(biome, Biome::Grass | Biome::Steppe | Biome::Highland) => {
                std::array::from_fn(|i| [0.43, 0.57, 0.70][i] + snow * [0.47, 0.36, 0.27][i])
            }
            _ => base,
        };
    }

    if biome != Biome::Water {
        // +/- 4% tint, stable per cell.
        let mut h = (x as u32).wrapping_mul(0x9E37_79B9) ^ (y as u32).wrapping_mul(0x85EB_CA6B);
        h ^= h >> 15;
        let jitter = ((h & 0xFF) as f32 / 255.0 - 0.5) * 0.08;
        for channel in base.iter_mut() {
            *channel = (*channel * (1.0 + jitter)).clamp(0.0, 1.0);
        }

        // Steep ground is scuffed: rock shows through where the slope is high,
        // which reads as an exposed cliff face without needing extra geometry.
        let slope = slope_at(game, x, y);
        if slope > ROCK_SLOPE && biome != Biome::Rock {
            let t = ((slope - ROCK_SLOPE) / 0.5).clamp(0.0, 0.5);
            for channel in base.iter_mut() {
                *channel = *channel * (1.0 - t * 0.5) + 0.42 * (t * 0.5);
            }
        }
    }

    base
}

/// How much of a crossing is really over the water here, 0..1.
///
/// Crossings are laid as one long capsule that overshoots both banks, and a ford
/// painted across dry sand looks like a spill rather than a way over.
fn over_water(game: &GameState, x: usize, y: usize) -> f32 {
    let n = game.map.size() as i32;
    let reach = n / 10;
    let mut nearest = i32::MAX;
    for (dx, dy) in [(1, 0), (0, 1), (1, 1), (1, -1)] {
        let hit = |sign: i32| {
            (1..=reach).find(|d| {
                let (cx, cy) = (x as i32 + dx * d * sign, y as i32 + dy * d * sign);
                (0..n).contains(&cx)
                    && (0..n).contains(&cy)
                    && game.map.water[cx as usize][cy as usize]
            })
        };
        match (hit(1), hit(-1)) {
            // Water on both sides: this is the middle of the crossing.
            (Some(_), Some(_)) => return 1.0,
            (a, b) => nearest = nearest.min(a.or(b).unwrap_or(i32::MAX)),
        }
    }
    let far = nearest as f32 * 256.0 / n as f32;
    (1.0 - (far - 2.0) / 7.0).clamp(0.0, 1.0)
}

impl GameState {
    /// Per-cell display colours, row-major from the origin corner.
    ///
    /// This is what both the renderer and the minimap use. If they ever disagree,
    /// it is because one of them stopped calling this.
    pub fn appearance_grid(&self) -> Vec<[f32; 3]> {
        let mut out = Vec::with_capacity(self.map.size() * self.map.size());
        for y in 0..self.map.size() {
            for x in 0..self.map.size() {
                out.push(cell_color(self, x, y));
            }
        }
        out
    }

    /// The same grid as JSON, for the Dart minimap.
    ///
    /// A flat RGB triplet list rather than a structure: both consumers only need
    /// three numbers per cell, and anything richer invites them to interpret it
    /// differently, which is the problem this module exists to solve.
    pub fn appearance_grid_json(&self) -> String {
        let mut out = String::with_capacity(self.map.size() * self.map.size() * 14);
        out.push('[');
        for (i, c) in self.appearance_grid().iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            out.push('[');
            for (j, v) in c.iter().enumerate() {
                if j > 0 {
                    out.push(',');
                }
                // Four decimal places: plenty for 8-bit colour, and stable
                // enough that a save/load round trip does not shift the map.
                push_float(&mut out, *v);
            }
            out.push(']');
        }
        out.push(']');
        out
    }

    /// Counts of each biome, for the editor's readout and for tests.
    ///
    /// A map that is 90% rock is not the map the author thought they drew, and
    /// this is the cheapest way to notice.
    pub fn biome_histogram(&self) -> Vec<(&'static str, usize)> {
        let mut counts = [0usize; 7];
        for y in 0..self.map.size() {
            for x in 0..self.map.size() {
                let b = cell_biome(self, x, y);
                counts[biome_index(b)] += 1;
            }
        }
        let all = [
            Biome::Water,
            Biome::Shore,
            Biome::Grass,
            Biome::Steppe,
            Biome::Rock,
            Biome::Highland,
            Biome::Snow,
        ];
        all.iter()
            .enumerate()
            .map(|(i, b)| (b.name(), counts[i]))
            .collect()
    }
}

fn biome_index(b: Biome) -> usize {
    match b {
        Biome::Water => 0,
        Biome::Shore => 1,
        Biome::Grass => 2,
        Biome::Steppe => 3,
        Biome::Rock => 4,
        Biome::Highland => 5,
        Biome::Snow => 6,
    }
}

/// Appends a float with a bounded, deterministic number of decimals.
///
/// Hand-rolled rather than `format!` because this runs for 400 cells and the
/// allocation churn shows up in the allocation budget the CI gate enforces.
fn push_float(out: &mut String, value: f32) {
    let scaled = (value.clamp(0.0, 1.0) * 1000.0).round() as i64;
    let whole = scaled / 1000;
    let frac = scaled % 1000;
    out.push_str(&whole.to_string());
    if frac != 0 {
        out.push('.');
        let mut f = frac;
        // Left-pad to three digits so 0.5 and 0.05 do not both print as ".5".
        let mut digits = [0u8; 3];
        for i in (0..3).rev() {
            digits[i] = b'0' + (f % 10) as u8;
            f /= 10;
        }
        let mut end = 3;
        while end > 0 && digits[end - 1] == b'0' {
            end -= 1;
        }
        out.push_str(std::str::from_utf8(&digits[..end]).unwrap_or(""));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A genuinely blank map.
    ///
    /// [GameState::new] paints a ridge at the origin and a squad of units, which
    /// is right for play and wrong for a test: three of these tests probe near
    /// (0,0) and were measuring the constructor, not their own brush strokes.
    fn flat_map() -> GameState {
        let mut g = GameState::new();
        g.clear_units();
        g.map.grid = vec![vec![true; MAP_SIZE]; MAP_SIZE];
        g.map.elevation = vec![vec![0.0; MAP_SIZE]; MAP_SIZE];
        g.map.water = vec![vec![false; MAP_SIZE]; MAP_SIZE];
        g.map.occupied = vec![vec![false; MAP_SIZE]; MAP_SIZE];
        g
    }

    /// Cell coordinates of a world position.
    fn cell(g: &GameState, x: f32, y: f32) -> (usize, usize) {
        let (gx, gy) = g.world_to_grid(glam::Vec3::new(x, y, 0.0));
        (gx as usize, gy as usize)
    }

    #[test]
    fn a_flat_map_with_no_water_is_grass() {
        let g = flat_map();
        assert_eq!(cell_biome(&g, 5, 5), Biome::Grass);
    }

    #[test]
    fn water_is_water_and_the_shore_beside_it_is_shore() {
        let mut g = flat_map();
        g.paint_water(0.0, 0.0, 0.2, true);
        let centre = g.world_to_grid(glam::Vec3::new(0.0, 0.0, 0.0));
        assert_eq!(
            cell_biome(&g, centre.0 as usize, centre.1 as usize),
            Biome::Water
        );

        // One cell outside the painted pool, which is what the shore band is
        // measured from. Derived rather than written as an offset: the pool radius
        // is 0.2 of the map, so it is 2 cells at 20x20 and 6 at 64x64, and a fixed
        // "+5" was probing inside the pool at one resolution and outside it at
        // another.
        let pool_cells = (0.2 / (2.0 / MAP_SIZE as f32)).round() as usize;
        let (x, y) = (centre.0 as usize + pool_cells + 1, centre.1 as usize);
        assert!(!g.map.water[x][y], "the probe must be dry land");
        assert_eq!(
            cell_biome(&g, x, y),
            Biome::Shore,
            "land by water reads as shore"
        );
    }

    #[test]
    fn height_drives_the_biome_uphill() {
        // Asserted on [biome_at] directly, holding slope constant, because that
        // is the claim: the elevation axis must not go backwards. Painting bumps
        // and reading the result conflated elevation with slope -- a narrow
        // brush raises the centre *and* the steepness, so a tall peak read as
        // rock and the test was really measuring the wrong variable.
        let gentle = 0.02;
        let ramp: Vec<Biome> = (0..=40)
            .map(|i| biome_at(i as f32 * 0.05, gentle, false))
            .collect();

        for pair in ramp.windows(2) {
            assert!(
                severity(pair[0]) <= severity(pair[1]),
                "biome order broke going uphill: {} -> {}",
                pair[0].name(),
                pair[1].name()
            );
        }
        assert_eq!(ramp.first(), Some(&Biome::Grass));
        assert_eq!(ramp.last(), Some(&Biome::Snow));
    }

    #[test]
    fn snow_survives_on_a_steep_face() {
        // A pointy peak above the snow line is alpine, not bare rock. Reading it
        // as rock is how the tallest terrain on the map ends up looking like the
        // least interesting thing on it.
        assert_eq!(biome_at(1.8, 0.9, false), Biome::Snow);
        // ...but the same steepness at sea level is a cliff.
        assert_eq!(biome_at(0.1, 0.9, false), Biome::Rock);
    }

    #[test]
    fn a_broad_hill_reads_as_highland() {
        // The integration check the monotonicity test deliberately is not: a real
        // brush stroke, wide enough that its own slope stays under the cliff
        // threshold, must come out as highland rather than as a pile of rock.
        let mut g = flat_map();
        g.paint_elevation(0.0, 0.0, 0.5, 1.2);
        let (x, y) = cell(&g, 0.0, 0.0);
        assert_eq!(cell_biome(&g, x, y), Biome::Highland);
    }

    #[test]
    fn a_cliff_is_rock_at_any_height() {
        let mut g = flat_map();
        // A sharp wall next to the probe point.
        g.paint_elevation(0.3, 0.0, 0.05, 2.0);
        let (x, y) = cell(&g, 0.25, 0.0);
        assert_eq!(cell_biome(&g, x, y), Biome::Rock);
    }

    #[test]
    fn an_authored_obstacle_is_rock_however_flat() {
        let mut g = flat_map();
        g.paint_obstacle(0.0, 0.0, true);
        let (x, y) = cell(&g, 0.0, 0.0);
        assert_eq!(cell_biome(&g, x, y), Biome::Rock);
    }

    #[test]
    fn water_is_not_walkable() {
        let mut g = flat_map();
        g.paint_water(0.0, 0.0, 0.2, true);
        let (gx, gy) = g.world_to_grid(glam::Vec3::new(0.0, 0.0, 0.0));
        assert!(
            !g.map.is_walkable(gx, gy),
            "a unit must not be able to stand in a lake"
        );
    }

    #[test]
    fn painting_water_erases_elevation_so_the_bed_is_visible() {
        let mut g = flat_map();
        g.paint_elevation(0.0, 0.0, 0.3, 1.5);
        g.paint_water(0.0, 0.0, 0.3, true);
        let (x, y) = cell(&g, 0.0, 0.0);
        assert!(
            g.map.elevation[x][y] < 1.5,
            "water should sit in a basin, not on top of the ridge"
        );
    }

    #[test]
    fn the_colour_grid_is_the_size_of_the_map_and_round_trips() {
        let mut g = flat_map();
        g.paint_water(-0.4, 0.3, 0.15, true);
        g.paint_elevation(0.3, 0.3, 0.2, 1.4);

        let grid = g.appearance_grid();
        assert_eq!(grid.len(), MAP_SIZE * MAP_SIZE);
        for c in &grid {
            for v in c {
                assert!((0.0..=1.0).contains(v), "channel out of range: {v}");
            }
        }

        let json = g.appearance_grid_json();
        let parsed: Vec<Vec<f32>> = serde_json::from_str(&json).expect("valid JSON");
        assert_eq!(parsed.len(), grid.len());
        for (row, original) in parsed.iter().zip(&grid) {
            for (v, expected) in row.iter().zip(original) {
                assert!((v - expected).abs() < 0.002, "{v} vs {expected}");
            }
        }
    }

    #[test]
    fn cells_are_stable_so_two_screenshots_agree() {
        let g = flat_map();
        assert_eq!(
            cell_color(&g, 7, 11),
            cell_color(&g, 7, 11),
            "cell colour must be a pure function of the map"
        );
        // And neighbours differ, or the variation term is doing nothing.
        let neighbours: Vec<_> = [(8, 11), (6, 11), (7, 12), (7, 10)]
            .iter()
            .map(|(x, y)| cell_color(&g, *x, *y))
            .collect();
        assert!(
            neighbours.iter().any(|n| *n != neighbours[0]),
            "neighbouring cells should not all be identically tinted"
        );
    }

    #[test]
    fn the_histogram_accounts_for_every_cell() {
        let mut g = flat_map();
        g.paint_water(0.5, 0.5, 0.1, true);
        let total: usize = g.biome_histogram().iter().map(|(_, n)| n).sum();
        assert_eq!(total, MAP_SIZE * MAP_SIZE);
        assert!(
            g.biome_histogram()
                .iter()
                .any(|(n, c)| *n == "water" && *c > 0)
        );
    }

    fn severity(b: Biome) -> u8 {
        match b {
            Biome::Water => 0,
            Biome::Shore => 1,
            Biome::Grass => 2,
            Biome::Steppe => 3,
            Biome::Highland => 4,
            Biome::Rock => 5,
            Biome::Snow => 6,
        }
    }
}

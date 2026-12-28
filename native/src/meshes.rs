//! Procedural meshes for units and buildings.
//!
//! Everything used to be one pyramid: the same 0.1-wide cone for a worker, a
//! tank, an enemy and a refinery. That is the single biggest thing that makes the
//! battlefield read as a prototype, and the production-readiness plan names it as
//! the top art debt -- "every unit is the same pyramid".
//!
//! Silhouette is what a player identifies a unit by at gameplay zoom, and colour
//! alone cannot carry it: once the camera is pulled back to see the fight, a
//! green wedge and a red wedge are the same shape. So each kind gets its own
//! outline.
//!
//! # Why these are built rather than loaded
//!
//! There is no glTF in this project. Hand-authored vertex arrays -- which is what
//! the pyramid was -- mean every mesh is a wall of `Vertex { ... }` literals with
//! the normals written by hand, and hand-written normals are wrong in a way that
//! is invisible until the lighting looks subtly flat. So shapes are composed from
//! primitives here and normals are computed from the geometry.
//!
//! Normals are **faceted**: one normal per triangle, not per shared vertex. That
//! is a deliberate aesthetic choice as much as a simplification. Smooth normals
//! on a box make it look like a rounded blob; faceted normals keep hard edges
//! crisp, which is what makes a low-poly shape read as *built* rather than
//! *melted*.

use crate::assets::Vertex;

/// Which mesh an entity is drawn with.
///
/// Ordinal values index into [crate::renderer::Renderer]'s mesh table, so the
/// order is part of the contract and must not be reshuffled casually.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MeshKind {
    /// Flat quad: terrain, selection rings, waypoint dots.
    Quad,
    /// Walking worker: hunched, carrying something.
    Worker,
    /// Light infantry: narrow, upright.
    Infantry,
    /// Tank: wide hull with a turret.
    Tank,
    /// Commander: tall, with a mast.
    Commander,
    /// Supply convoy: a lidded drum on a low chassis.
    Convoy,
    /// Resource node: a rough boulder.
    ResourceNode,
    /// Supply depot: a low crate stack. Deliberately the plainest building in
    /// the game -- it does nothing but raise the cap, and it should look like
    /// the storage it is rather than like a thing worth having.
    SupplyDepot,
    /// Headquarters: a broad block with a raised centre.
    Headquarters,
    /// Refinery: stacked tanks with a pipe.
    Refinery,
    /// Barracks: a long low building with a roof ridge.
    Barracks,
    /// Defence tower: a slim column with a platform on top.
    Tower,
    /// Enemy line unit: squat, wide, wedge-fronted.
    Swarm,
    /// The aether rift: a tall, thin, unstable-looking shard.
    AetherRift,
    /// The player's own kind of structure, or a fallback.
    Structure,
    /// Crimson Swarm heavy bio-charger: horned carapace & twin slashing fore-scythes.
    SwarmRavager,
    /// Crimson Swarm organic hatchery: terraced volcanic brood mound & spire ring.
    SwarmHive,
    /// Obsidian Order crystalline warrior: faceted diamond torso & floating pylons.
    ObsidianConstruct,
    /// Obsidian Order obelisk tower: stepped ziggurat & levitating crystal monolith.
    ObsidianMonolith,
    /// Obsidian Order siege walker: broad tripod crystal frame & twin prism lances.
    ObsidianColossus,
    /// Environmental map prop: layered evergreen pine tree.
    PineTree,
    /// Environmental map prop: jagged mossy outcrop boulder cluster.
    Boulder,
    Scout,
    TechWeapon,
    Paladin,
    Warden,
    Mite,
    Broodling,
    Span,
    Pennant,
    FieldTent,
    PowerCore,
    LightHouse,
    Transmitter,
    Rail,
    Rampart,
    Crown,
    Causeway,
    Reeds,
    Howitzer,
    /// Broad-crowned tree, so a wood is not all pines.
    LeafTree,
    Shrub,
    Foundry,
    Lab,
    RescueTruck,
    AlarmBell,
    GateLamp,
    AidStation,
    SnowStake,
}

impl MeshKind {
    /// Every mesh, in table order. The renderer builds one GPU mesh per entry.
    pub fn all() -> &'static [MeshKind] {
        use MeshKind::*;
        &[
            Quad,
            Worker,
            Infantry,
            Tank,
            Commander,
            Convoy,
            ResourceNode,
            SupplyDepot,
            Headquarters,
            Refinery,
            Barracks,
            Tower,
            Swarm,
            AetherRift,
            Structure,
            SwarmRavager,
            SwarmHive,
            ObsidianConstruct,
            ObsidianMonolith,
            ObsidianColossus,
            PineTree,
            Boulder,
            Scout,
            TechWeapon,
            Paladin,
            Warden,
            Mite,
            Broodling,
            Span,
            Pennant,
            FieldTent,
            PowerCore,
            LightHouse,
            Transmitter,
            Rail,
            Rampart,
            Crown,
            Causeway,
            Reeds,
            Howitzer,
            LeafTree,
            Shrub,
            Foundry,
            Lab,
            RescueTruck,
            AlarmBell,
            GateLamp,
            AidStation,
            SnowStake,
        ]
    }

    pub fn label(self) -> &'static str {
        use MeshKind::*;
        match self {
            Quad => "quad",
            Worker => "worker",
            Infantry => "infantry",
            Tank => "tank",
            Commander => "commander",
            Convoy => "convoy",
            ResourceNode => "resource node",
            SupplyDepot => "supply depot",
            Headquarters => "headquarters",
            Refinery => "refinery",
            Barracks => "barracks",
            Tower => "tower",
            Swarm => "swarm",
            AetherRift => "aether rift",
            Structure => "structure",
            SwarmRavager => "swarm ravager",
            SwarmHive => "swarm hive",
            ObsidianConstruct => "obsidian construct",
            ObsidianMonolith => "obsidian monolith",
            ObsidianColossus => "obsidian colossus",
            PineTree => "pine tree",
            Scout => "recon scout",
            TechWeapon => "tech weapon",
            Paladin => "solar paladin",
            Warden => "warden",
            Mite => "mite",
            Broodling => "broodling",
            Boulder => "boulder",
            Span => "span",
            Pennant => "pennant",
            FieldTent => "fieldtent",
            PowerCore => "powercore",
            LightHouse => "lighthouse",
            Transmitter => "transmitter",
            Rail => "rail",
            Rampart => "rampart",
            Crown => "crown",
            Causeway => "causeway",
            Reeds => "reeds",
            Howitzer => "howitzer",
            LeafTree => "leaf tree",
            Shrub => "shrub",
            Foundry => "foundry",
            Lab => "laboratory",
            RescueTruck => "hospital truck",
            AlarmBell => "alarm bell",
            GateLamp => "gate lamp",
            AidStation => "aid station",
            SnowStake => "snow stake",
        }
    }
}

#[derive(Default, Clone, Copy)]
#[repr(u8)]
pub(crate) enum Material {
    #[default]
    Skin = 0,
    Gunmetal = 1,
    Brass = 2,
    Energy = 3,
    Livery = 4,
    /// Horn, canvas and glazed tile: the light neutral.
    Bone = 5,
    /// Dark glazing.
    Glass = 6,
    /// The body colour without the skin's markings, for parts too small to carry them.
    Plain = 7,
    Rock = 8,
    Wood = 9,
    /// Lamplight and furnace heat, the same for every team.
    Glow = 10,
    Ember = 11,
}

#[derive(Default)]
/// Accumulates triangles and derives flat normals as it goes.
pub struct MeshBuilder {
    pub(crate) material: Material,
    materials: Vec<Material>,
    // Local motion channel, shared with vs_main: ±1 legs, 2 weapon, 3 canopy.
    pub(crate) joint: f32,
    joints: Vec<f32>,
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    /// Texture coordinates in unit square space, per vertex.
    ///
    /// These address a mesh's cell in the skin atlas; see [crate::skins]. They
    /// are per-face rather than shared across a solid's corners because the
    /// normals here are flat-shaded per triangle: sharing a UV across an edge
    /// where the normal flips drags the texture across that edge and smears the
    /// skin over the silhouette.
    pub uvs: Vec<[f32; 2]>,
    pub indices: Vec<u32>,
}

impl MeshBuilder {
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds one triangle, computing a face normal from its winding.
    ///
    /// Degenerate triangles -- three points on a line, or a repeated point -- are
    /// dropped. They contribute nothing visible and produce a zero-length normal,
    /// which normalises to NaN and turns the whole triangle black in the shader.
    pub fn triangle(&mut self, a: [f32; 3], b: [f32; 3], c: [f32; 3]) {
        // A unit square across the face. Sloped roof triangles use this, and a
        // square is right for them: it keeps the skin's texel density even across
        // the slope instead of stretching it along the fall line.
        self.uv_triangle(a, b, c, [0.0, 0.0], [1.0, 0.0], [1.0, 1.0]);
    }

    /// A triangle whose texture coordinates are given explicitly, in unit square
    /// space.
    ///
    /// Used for skinning: every primitive here is generated in code rather than
    /// imported, so nothing else can supply UVs. Box faces get a planar
    /// projection via [Self::box_]; roof slopes get this with an explicit square.
    pub fn uv_triangle(
        &mut self,
        a: [f32; 3],
        b: [f32; 3],
        c: [f32; 3],
        ua: [f32; 2],
        ub: [f32; 2],
        uc: [f32; 2],
    ) {
        let normal = face_normal(a, b, c);
        let Some(normal) = normal else {
            return;
        };
        let base = self.positions.len() as u32;
        for (p, uv) in [(a, ua), (b, ub), (c, uc)] {
            self.positions.push(p);
            self.materials.push(self.material);
            self.joints.push(self.joint);
            // The face normal is identical for all three vertices, which is what
            // makes the shading faceted.
            self.normals.push(normal);
            self.uvs.push(uv);
        }
        self.indices.extend([base, base + 1, base + 2]);
    }

    /// An axis-aligned box. The workhorse: most shapes are boxes plus a roof.
    ///
    /// Use the same winding and two-dimensional UVs on all six faces as the
    /// tapered hull. Projecting the vertical walls onto XY collapses a side
    /// to one line of texels.
    pub fn box_(&mut self, min: [f32; 3], max: [f32; 3]) {
        let lo = [min[0], min[1]];
        let hi = [max[0], max[1]];
        self.tapered_box(lo, hi, lo, hi, min[2], max[2]);
    }

    /// A box with a pyramid roof. Used for almost every building, because it reads
    /// as "structure" from directly above where a plain box reads as "nothing".
    pub fn house(&mut self, min: [f32; 3], max: [f32; 3], ridge: f32) {
        self.box_(min, max);
        let [x0, y0, z1] = min;
        let [x1, y1, _] = max;
        let zt = z1 + ridge;
        self.triangle([x0, y0, z1], [x0, y1, z1], [x1, y0, z1]);
        self.triangle([x0, y1, z1], [x1, y1, z1], [x1, y0, z1]);
        self.triangle([x0, y0, z1], [x1, y0, z1], [x1, y0, zt]);
        self.triangle([x0, y0, z1], [x1, y0, zt], [x0, y0, zt]);
        self.triangle([x1, y0, z1], [x1, y1, z1], [x1, y0, zt]);
        self.triangle([x0, y0, z1], [x0, y0, zt], [x1, y0, zt]);
        self.triangle([x0, y1, z1], [x0, y1, zt], [x1, y1, zt]);
        self.triangle([x0, y1, z1], [x1, y1, zt], [x1, y1, z1]);
        self.triangle([x0, y0, z1], [x1, y0, z1], [x0, y0, zt]);
    }

    /// A pyramid -- the shape the old single mesh used for everything. Kept
    /// because a few things genuinely want a spike.
    pub fn pyramid(&mut self, centre: [f32; 2], radius: f32, height: f32) {
        let apex = [centre[0], centre[1], height];
        let corners: Vec<[f32; 3]> = (0..4)
            .map(|i| {
                let a = std::f32::consts::FRAC_PI_2 * i as f32;
                [
                    centre[0] + a.cos() * radius,
                    centre[1] + a.sin() * radius,
                    0.0,
                ]
            })
            .collect();
        for i in 0..4 {
            self.triangle(corners[i], corners[(i + 1) % 4], apex);
        }
    }

    /// A regular prism with `sides` vertical faces and a flat top.
    pub fn prism(&mut self, centre: [f32; 2], radius: f32, height: f32, sides: usize) {
        self.frustum(centre, radius, radius, 0.0, height, sides, 0.0);
    }

    /// A cylinder, which is just a two-sided prism.
    pub fn cylinder(&mut self, centre: [f32; 2], radius: f32, height: f32, sides: usize) {
        self.prism(centre, radius, height, sides);
    }

    /// A cone: a prism whose radius shrinks to nothing at the top.
    pub fn cone(&mut self, centre: [f32; 2], radius: f32, height: f32, sides: usize) {
        self.cone_z(centre, radius, 0.0, height, sides);
    }

    /// A cone rising from `z0` to `z1`.
    pub fn cone_z(&mut self, centre: [f32; 2], radius: f32, z0: f32, z1: f32, sides: usize) {
        let base: Vec<[f32; 3]> = (0..sides)
            .map(|i| {
                let a = std::f32::consts::TAU * i as f32 / sides as f32;
                [
                    centre[0] + a.cos() * radius,
                    centre[1] + a.sin() * radius,
                    z0,
                ]
            })
            .collect();
        let apex = [centre[0], centre[1], z1];
        for i in 0..sides {
            self.triangle(base[i], base[(i + 1) % sides], apex);
        }
    }

    /// A tapered polygonal frustum from `z0` (`r_bot`) to `z1` (`r_top`), with
    /// optional phase rotation `rot` in radians for faceted crystals & armored domes.
    #[allow(clippy::too_many_arguments)]
    pub fn frustum(
        &mut self,
        centre: [f32; 2],
        r_bot: f32,
        r_top: f32,
        z0: f32,
        z1: f32,
        sides: usize,
        rot: f32,
    ) {
        let bot: Vec<[f32; 3]> = (0..sides)
            .map(|i| {
                let a = rot + std::f32::consts::TAU * i as f32 / sides as f32;
                [centre[0] + a.cos() * r_bot, centre[1] + a.sin() * r_bot, z0]
            })
            .collect();
        let top: Vec<[f32; 3]> = (0..sides)
            .map(|i| {
                let a = rot + std::f32::consts::TAU * i as f32 / sides as f32;
                [centre[0] + a.cos() * r_top, centre[1] + a.sin() * r_top, z1]
            })
            .collect();
        for i in 0..sides {
            let j = (i + 1) % sides;
            let u0 = i as f32 / sides as f32;
            let u1 = (i + 1) as f32 / sides as f32;
            self.uv_triangle(bot[i], bot[j], top[j], [u0, 1.0], [u1, 1.0], [u1, 0.0]);
            self.uv_triangle(bot[i], top[j], top[i], [u0, 1.0], [u1, 0.0], [u0, 0.0]);
            if i >= 1 && i + 1 < sides {
                // A shared planar projection keeps the cap continuous across
                // the triangle fan, including rotated polygonal rooftops.
                let uv = |p: [f32; 3]| {
                    let diameter = (2.0 * r_top).max(1e-6);
                    [
                        0.5 + (p[0] - centre[0]) / diameter,
                        0.5 - (p[1] - centre[1]) / diameter,
                    ]
                };
                self.uv_triangle(top[0], top[i], top[j], uv(top[0]), uv(top[i]), uv(top[j]));
            }
        }
    }

    /// A sloped trapezoidal hull/armor block tapering from `bot_min..bot_max` at `z0`
    /// to `top_min..top_max` at `z1`. Gives tanks, bunkers, and armor plates crisp
    /// angled bevels instead of raw rectangular bricks.
    pub fn tapered_box(
        &mut self,
        bot_min: [f32; 2],
        bot_max: [f32; 2],
        top_min: [f32; 2],
        top_max: [f32; 2],
        z0: f32,
        z1: f32,
    ) {
        let b00 = [bot_min[0], bot_min[1], z0];
        let b10 = [bot_max[0], bot_min[1], z0];
        let b11 = [bot_max[0], bot_max[1], z0];
        let b01 = [bot_min[0], bot_max[1], z0];
        let t00 = [top_min[0], top_min[1], z1];
        let t10 = [top_max[0], top_min[1], z1];
        let t11 = [top_max[0], top_max[1], z1];
        let t01 = [top_min[0], top_max[1], z1];

        let q = |m: &mut Self, a: [f32; 3], b: [f32; 3], c: [f32; 3], d: [f32; 3]| {
            m.uv_triangle(a, b, c, [0.0, 1.0], [1.0, 1.0], [1.0, 0.0]);
            m.uv_triangle(a, c, d, [0.0, 1.0], [1.0, 0.0], [0.0, 0.0]);
        };
        q(self, t00, t10, t11, t01); // top
        q(self, b00, b10, t10, t00); // south
        q(self, b10, b11, t11, t10); // east
        q(self, b11, b01, t01, t11); // north
        q(self, b01, b00, t00, t01); // west
        q(self, b00, b01, b11, b10); // bottom
    }

    /// Replaces the flat normals of everything added since `start`, so a curved
    /// surface shades as one instead of as a stack of facets.
    fn smooth(&mut self, start: usize, normal: impl Fn([f32; 3]) -> [f32; 3]) {
        for i in start..self.positions.len() {
            let n = normal(self.positions[i]);
            let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
            if len > 1e-6 {
                self.normals[i] = [n[0] / len, n[1] / len, n[2] / len];
            }
        }
    }

    /// An ellipsoid.
    pub fn ball(&mut self, c: [f32; 3], r: [f32; 3], around: usize, up: usize) {
        use std::f32::consts::{PI, TAU};
        let at = |i: usize, j: usize| {
            let a = TAU * i as f32 / around as f32;
            let b = PI * j as f32 / up as f32 - PI * 0.5;
            [
                c[0] + a.cos() * b.cos() * r[0],
                c[1] + a.sin() * b.cos() * r[1],
                // Never through the floor, whatever the radius.
                (c[2] + b.sin() * r[2]).max(0.0),
            ]
        };
        let uv = |i: usize, j: usize| [i as f32 / around as f32, 1.0 - j as f32 / up as f32];
        let start = self.positions.len();
        for j in 0..up {
            for i in 0..around {
                let (a, b, c, d) = (at(i, j), at(i + 1, j), at(i + 1, j + 1), at(i, j + 1));
                self.uv_triangle(a, b, c, uv(i, j), uv(i + 1, j), uv(i + 1, j + 1));
                self.uv_triangle(a, c, d, uv(i, j), uv(i + 1, j + 1), uv(i, j + 1));
            }
        }
        self.smooth(start, |p| {
            [
                (p[0] - c[0]) / (r[0] * r[0]),
                (p[1] - c[1]) / (r[1] * r[1]),
                (p[2] - c[2]) / (r[2] * r[2]),
            ]
        });
    }

    /// A round bar from `a` to `b`: limbs, barrels, wheels, pipes.
    pub fn limb(&mut self, a: [f32; 3], b: [f32; 3], ra: f32, rb: f32, sides: usize) {
        let start = self.positions.len();
        let walls = self.bar(a, b, ra, rb, sides);
        let axis = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
        let len2 = axis.iter().map(|v| v * v).sum::<f32>().max(1e-9);
        // A cone's wall leans toward its thin end.
        let lean = (ra - rb) / len2;
        let caps = self.normals.split_off(start + walls);
        let end = self.positions.len();
        self.normals.resize(end, [0.0, 0.0, 1.0]);
        self.smooth(start, |p| {
            let d = [p[0] - a[0], p[1] - a[1], p[2] - a[2]];
            let t = (d[0] * axis[0] + d[1] * axis[1] + d[2] * axis[2]) / len2;
            let out = [d[0] - axis[0] * t, d[1] - axis[1] * t, d[2] - axis[2] * t];
            let l = (out[0] * out[0] + out[1] * out[1] + out[2] * out[2]).sqrt();
            if l < 1e-6 {
                return axis;
            }
            [
                out[0] / l + axis[0] * lean,
                out[1] / l + axis[1] * lean,
                out[2] / l + axis[2] * lean,
            ]
        });
        self.normals.truncate(start + walls);
        self.normals.extend(caps);
    }

    /// The same bar with hard edges, for crystal and stone.
    pub fn limb_faceted(&mut self, a: [f32; 3], b: [f32; 3], ra: f32, rb: f32, sides: usize) {
        self.bar(a, b, ra, rb, sides);
    }

    /// Emits walls then caps; returns how many vertices the walls took.
    fn bar(&mut self, a: [f32; 3], b: [f32; 3], ra: f32, rb: f32, sides: usize) -> usize {
        let axis = glam::Vec3::from(b) - glam::Vec3::from(a);
        let dir = axis.normalize_or_zero();
        let side = if dir.z.abs() > 0.9 {
            glam::Vec3::X
        } else {
            glam::Vec3::Z
        };
        let u = dir.cross(side).normalize_or_zero();
        let v = dir.cross(u);
        let ring = |c: [f32; 3], r: f32, i: usize| {
            let t = std::f32::consts::TAU * (i % sides) as f32 / sides as f32;
            let p = glam::Vec3::from(c) + (u * t.cos() + v * t.sin()) * r;
            // Feet stay on the floor even when the bar meets it at an angle.
            [p.x, p.y, p.z.max(0.0)]
        };
        let start = self.positions.len();
        for i in 0..sides {
            let (u0, u1) = (i as f32 / sides as f32, (i + 1) as f32 / sides as f32);
            let (a0, a1) = (ring(a, ra, i), ring(a, ra, i + 1));
            let (b0, b1) = (ring(b, rb, i), ring(b, rb, i + 1));
            self.uv_triangle(a0, a1, b1, [u0, 1.0], [u1, 1.0], [u1, 0.0]);
            self.uv_triangle(a0, b1, b0, [u0, 1.0], [u1, 0.0], [u0, 0.0]);
        }
        let walls = self.positions.len() - start;
        for i in 1..sides - 1 {
            self.triangle(ring(b, rb, 0), ring(b, rb, i), ring(b, rb, i + 1));
            self.triangle(ring(a, ra, 0), ring(a, ra, i + 1), ring(a, ra, i));
        }
        walls
    }

    /// Extrudes a convex outline, wound anticlockwise seen from `-y`, given as `[x, z]`.
    pub fn extrude_y(&mut self, outline: &[[f32; 2]], y0: f32, y1: f32) {
        self.extrude(outline, |p, far| [p[0], if far { y1 } else { y0 }, p[1]]);
    }

    /// Extrudes a convex outline, wound anticlockwise seen from `+x`, given as `[y, z]`.
    pub fn extrude_x(&mut self, outline: &[[f32; 2]], x0: f32, x1: f32) {
        self.extrude(outline, |p, far| [if far { x0 } else { x1 }, p[0], p[1]]);
    }

    fn extrude(&mut self, outline: &[[f32; 2]], at: impl Fn([f32; 2], bool) -> [f32; 3]) {
        // Accept either winding: an inside-out part is lit from the wrong side.
        let area: f32 = (0..outline.len())
            .map(|i| {
                let (a, b) = (outline[i], outline[(i + 1) % outline.len()]);
                a[0] * b[1] - b[0] * a[1]
            })
            .sum();
        let mut points = outline.to_vec();
        if area < 0.0 {
            points.reverse();
        }
        let n = points.len();
        let lo = points
            .iter()
            .fold([f32::MAX; 2], |m, p| [m[0].min(p[0]), m[1].min(p[1])]);
        let hi = points
            .iter()
            .fold([f32::MIN; 2], |m, p| [m[0].max(p[0]), m[1].max(p[1])]);
        let uv = |p: [f32; 2]| {
            [
                (p[0] - lo[0]) / (hi[0] - lo[0]).max(1e-6),
                1.0 - (p[1] - lo[1]) / (hi[1] - lo[1]).max(1e-6),
            ]
        };
        for i in 0..n {
            let (a, b) = (points[i], points[(i + 1) % n]);
            let (a0, b0, b1, a1) = (at(a, false), at(b, false), at(b, true), at(a, true));
            self.uv_triangle(a0, a1, b1, [0.0, 1.0], [0.0, 0.0], [1.0, 0.0]);
            self.uv_triangle(a0, b1, b0, [0.0, 1.0], [1.0, 0.0], [1.0, 1.0]);
        }
        for i in 1..n - 1 {
            let (a, b, c) = (points[0], points[i], points[i + 1]);
            self.uv_triangle(
                at(a, false),
                at(b, false),
                at(c, false),
                uv(a),
                uv(b),
                uv(c),
            );
            self.uv_triangle(at(a, true), at(c, true), at(b, true), uv(a), uv(c), uv(b));
        }
    }

    pub fn is_empty(&self) -> bool {
        self.indices.is_empty()
    }

    /// Flattens into GPU-ready vertex and index buffers.
    ///
    /// The `Vertex` layout interleaves position, normal and tex coords, so the
    /// parallel `positions`/`normals` arrays have to be walked together.
    pub fn build(self) -> (Vec<Vertex>, Vec<u32>) {
        debug_assert_eq!(self.positions.len(), self.normals.len());
        // A UV for every vertex, or the skin lands on the wrong ones and the mesh
        // reads as randomly coloured triangles.
        debug_assert_eq!(self.positions.len(), self.uvs.len());
        // Unit-square UVs, clamped. The planar projection in `box_` divides by a
        // face's own extent, and a face built from a degenerate axis -- a
        // zero-thickness slab, which several shapes contain -- would otherwise
        // divide by the epsilon and run to infinity. Clamping keeps every face
        // inside the cell, which is all the projection needs to be useful.
        let uv = |v: [f32; 2]| [v[0].clamp(0.0, 1.0), v[1].clamp(0.0, 1.0)];
        let openness = openness(&self.positions, &self.normals);
        let vertices = self
            .positions
            .iter()
            .zip(&self.normals)
            .zip(&self.uvs)
            .zip(self.materials.into_iter().zip(self.joints))
            .zip(&openness)
            .map(|((((p, n), u), (material, joint)), ao)| Vertex {
                ao: *ao,
                joint,
                material: material as u8 as f32,
                position: *p,
                normal: *n,
                tex_coords: uv(*u),
            })
            .collect();
        (vertices, self.indices)
    }
}

/// How much open air each vertex sees, 0..1: baked ambient occlusion.
///
/// The gap under an eave, the inside of an elbow and the ground line of a wall
/// all go dark. Flat-coloured parts have no other way to show where one stops and
/// the next begins. Marching a coarse voxel copy of the model keeps this to a few
/// milliseconds for the whole roster.
fn openness(positions: &[[f32; 3]], normals: &[[f32; 3]]) -> Vec<f32> {
    use glam::Vec3;
    const N: usize = 48;
    let points: Vec<Vec3> = positions.iter().map(|p| Vec3::from_array(*p)).collect();
    let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
    for p in &points {
        lo = lo.min(*p);
        hi = hi.max(*p);
    }
    let size = (hi - lo).max_element();
    // Flat decals and the shared quad have nothing to occlude them.
    if points.is_empty() || hi.z - lo.z < 1e-4 {
        return vec![1.0; points.len()];
    }
    let voxel = size / (N - 2) as f32;
    let cell = |p: Vec3| {
        let c = (p - lo) / voxel + Vec3::ONE;
        (c.min_element() >= 0.0 && c.max_element() < N as f32)
            .then(|| (c.x as usize * N + c.y as usize) * N + c.z as usize)
    };
    let mut solid = vec![false; N * N * N];
    for t in points.as_chunks::<3>().0 {
        let longest = (t[1] - t[0]).length().max((t[2] - t[0]).length());
        let n = ((longest / voxel * 1.5).ceil() as usize).max(1);
        for i in 0..=n {
            for j in 0..=(n - i) {
                let (u, v) = (i as f32 / n as f32, j as f32 / n as f32);
                if let Some(c) = cell(t[0] + (t[1] - t[0]) * u + (t[2] - t[0]) * v) {
                    solid[c] = true;
                }
            }
        }
    }
    let rays: Vec<Vec3> = (0..24)
        .map(|i| {
            let z = 1.0 - (i as f32 + 0.5) / 12.0;
            let a = i as f32 * 2.399_963;
            let r = (1.0 - z * z).sqrt();
            Vec3::new(r * a.cos(), r * a.sin(), z)
        })
        .collect();
    points
        .as_chunks::<3>()
        .0
        .iter()
        .zip(normals.as_chunks::<3>().0)
        .flat_map(|(t, ns)| {
            let middle = (t[0] + t[1] + t[2]) / 3.0;
            [0, 1, 2].map(|k| {
                let n = Vec3::from_array(ns[k]);
                // Pulled in from the corner, or a wall would count the wall it joins.
                let from = t[k].lerp(middle, 0.12) + n * voxel * 1.8;
                let (mut open, mut total) = (0.0, 0.0);
                for ray in &rays {
                    let facing = ray.dot(n);
                    if facing <= 0.05 {
                        continue;
                    }
                    total += facing;
                    let mut blocked = 0.0f32;
                    for s in 0..9 {
                        let p = from + *ray * voxel * (s as f32 * 1.3);
                        if p.z < 0.0 || cell(p).is_some_and(|c| solid[c]) {
                            blocked = 1.0 - s as f32 / 10.0;
                            break;
                        }
                    }
                    open += facing * (1.0 - blocked);
                }
                if total > 0.0 { open / total } else { 1.0 }
            })
        })
        .collect()
}

/// The vertex array for a mesh kind, with UVs scaled into that kind's atlas cell.
///
/// The primitive builder works in unit square space because that is all a
/// procedural shape knows. The cell is applied here, once, so the per-face
/// projection in [MeshBuilder::box_] stays readable and no shape definition needs
/// to know the atlas grid exists.
pub fn build_at(index: usize) -> (Vec<Vertex>, Vec<u32>) {
    build_at_detail(index, false)
}

pub(crate) fn build_at_detail(index: usize, compact: bool) -> (Vec<Vertex>, Vec<u32>) {
    let kind = kind_of(index);
    let model = if compact {
        crate::models::compact_model(kind).unwrap_or_else(|| build(kind))
    } else {
        build(kind)
    };
    let (mut vertices, indices) = model.build();
    let (u0, v0, du, dv) = crate::skins::cell_uv(index);
    for v in &mut vertices {
        v.tex_coords = [u0 + v.tex_coords[0] * du, v0 + v.tex_coords[1] * dv];
    }
    (vertices, indices)
}

/// Normal of a triangle, or `None` if it has no area.
///
/// A zero-area triangle is dropped rather than given a zero normal, because a
/// zero normal normalises to NaN and NaN propagates through the lighting term and
/// paints the whole triangle black -- a visible artefact from invisible input.
fn face_normal(a: [f32; 3], b: [f32; 3], c: [f32; 3]) -> Option<[f32; 3]> {
    let u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let v = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
    let n = [
        u[1] * v[2] - u[2] * v[1],
        u[2] * v[0] - u[0] * v[2],
        u[0] * v[1] - u[1] * v[0],
    ];
    let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
    if len < 1e-8 {
        return None;
    }
    Some([n[0] / len, n[1] / len, n[2] / len])
}

/// Builds the mesh for a unit kind.
///
/// Enemy variants are the same shapes; faction is expressed by colour, which is
/// the right split. Silhouette identifies *what* something is, colour identifies
/// *whose* it is, and conflating them means recolouring the art to change
/// allegiance.
pub fn unit_mesh(kind: crate::game::UnitKind) -> MeshKind {
    use crate::game::UnitKind;
    match kind {
        UnitKind::Commander => MeshKind::Commander,
        UnitKind::Worker => MeshKind::Worker,
        // Swarm and Obsidian infantry are wider and squatter than the player's
        // line infantry: a chitinous wedge rather than a person. Sharing one mesh
        // with the player's infantry would put the two forces in the same
        // silhouette at exactly the moment a player most needs to tell them
        // apart.
        UnitKind::Infantry => MeshKind::Infantry,
        UnitKind::SwarmInfantry | UnitKind::ObsidianSentinel => MeshKind::Swarm,
        UnitKind::Mine => MeshKind::ResourceNode,
        UnitKind::AetherRift => MeshKind::AetherRift,
        // Structures are routed by id, so they never come through here.
        UnitKind::ObsidianTower
        | UnitKind::HeadQuarters
        | UnitKind::Barracks
        | UnitKind::Refinery
        | UnitKind::Tower
        | UnitKind::SupplyDepot => MeshKind::Structure,
    }
}

/// Builds the mesh for a content definition.
///
/// Data-driven on purpose: units reach the renderer with a `DefinitionRef`, and
/// resolving the mesh through the content table means adding a unit is a row of
/// JSON rather than a `match` arm here. The previous arrangement keyed off
/// `UnitKind`, which is a Rust enum duplicated from the same JSON -- two sources
/// of truth that already disagreed.
pub fn definition_mesh(def_id: &str) -> MeshKind {
    match def_id {
        "vanguard_supply_truck" => return MeshKind::Convoy,
        "terrain_forest" => return MeshKind::PineTree,
        "terrain_ruins" | "vanguard_wall" => return MeshKind::Rampart,
        "vanguard_gate" => return MeshKind::Span,
        "vanguard_foundry" => return MeshKind::Foundry,
        "vanguard_lab" => return MeshKind::Lab,
        "vanguard_howitzer" => return MeshKind::Howitzer,
        "swarm_hauler" | "obsidian_hauler" => return MeshKind::Worker,
        _ => {}
    }
    let table = crate::content::content();
    let def = match table.get(def_id) {
        Some(d) => d,
        None => return MeshKind::Structure,
    };

    if def.is_structure() {
        if def_id.contains("hive") || def_id.contains("hatchery") {
            return MeshKind::SwarmHive;
        }
        if def_id.contains("obelisk") || def_id.contains("monolith") {
            return MeshKind::ObsidianMonolith;
        }
        return match def.kind {
            crate::content::UnitKindId::HeadQuarters => MeshKind::Headquarters,
            crate::content::UnitKindId::Refinery => MeshKind::Refinery,
            crate::content::UnitKindId::Barracks => MeshKind::Barracks,
            crate::content::UnitKindId::SupplyDepot => MeshKind::SupplyDepot,
            crate::content::UnitKindId::Tower => MeshKind::Tower,
            crate::content::UnitKindId::ObsidianTower => MeshKind::ObsidianMonolith,
            crate::content::UnitKindId::Mine => MeshKind::ResourceNode,
            crate::content::UnitKindId::AetherRift => MeshKind::AetherRift,
            _ => structure_mesh(def_id),
        };
    }
    match def_id {
        "vanguard_scout" => return MeshKind::Scout,
        "vanguard_tech_weapon" => return MeshKind::TechWeapon,
        "vanguard_paladin" => return MeshKind::Paladin,
        "obsidian_warden" => return MeshKind::Warden,
        "swarm_mite" => return MeshKind::Mite,
        "swarm_broodling" => return MeshKind::Broodling,
        _ => {}
    }
    if def_id.contains("tank") || def_id.contains("ironclad") {
        return MeshKind::Tank;
    }
    if def_id.contains("ravager") || def_id.contains("broodling") {
        return MeshKind::SwarmRavager;
    }
    if def_id.contains("colossus") {
        return MeshKind::ObsidianColossus;
    }
    match def.kind {
        crate::content::UnitKindId::Commander => MeshKind::Commander,
        crate::content::UnitKindId::Worker => MeshKind::Worker,
        crate::content::UnitKindId::Infantry => MeshKind::Infantry,
        crate::content::UnitKindId::SwarmInfantry => MeshKind::Swarm,
        crate::content::UnitKindId::ObsidianSentinel => MeshKind::ObsidianConstruct,
        crate::content::UnitKindId::Mine => MeshKind::ResourceNode,
        crate::content::UnitKindId::AetherRift => MeshKind::AetherRift,
        crate::content::UnitKindId::ObsidianTower => MeshKind::ObsidianMonolith,
        crate::content::UnitKindId::HeadQuarters
        | crate::content::UnitKindId::Barracks
        | crate::content::UnitKindId::Refinery
        | crate::content::UnitKindId::SupplyDepot
        | crate::content::UnitKindId::Tower => structure_mesh(def_id),
    }
}

/// Builds the mesh for a structure from its definition id.
///
/// Matching on the id rather than on a numeric type keeps this in step with the
/// content files: adding a structure means adding a row of JSON, and until it has
/// a mesh here it draws as the generic one rather than disappearing.
pub fn structure_mesh(def_id: &str) -> MeshKind {
    if def_id.contains("headquarters") {
        MeshKind::Headquarters
    } else if def_id.contains("refinery") {
        MeshKind::Refinery
    } else if def_id.contains("barracks") {
        MeshKind::Barracks
    } else if def_id.contains("supply_depot") {
        MeshKind::SupplyDepot
    } else if def_id.contains("tower") {
        MeshKind::Tower
    } else {
        MeshKind::Structure
    }
}

/// The mesh kind whose atlas cell is `index`.
///
/// The grid is keyed on [MeshKind::all] order, and the quad holds cell 0 so the
/// skinned kinds start at 1 -- which keeps the atlas layout in step with the
/// renderer, where `all()` order is also the GPU mesh order.
pub fn kind_of(index: usize) -> MeshKind {
    MeshKind::all()
        .get(index)
        .copied()
        .unwrap_or(MeshKind::Structure)
}

/// Geometry for one mesh kind, centred on the origin and sitting on `z = 0`.
pub fn build(kind: MeshKind) -> MeshBuilder {
    let mut m = MeshBuilder::new();
    if crate::models::build(kind, &mut m) {
        return m;
    }
    match kind {
        MeshKind::Quad => {
            // Two explicit triangles, not a flattened box. A box with min.z ==
            // max.z has zero-area faces, and the builder drops those as
            // degenerate -- which is correct, and meant this produced an *empty*
            // mesh. Terrain, selection rings and waypoint dots all draw with this,
            // so the failure was total and silent.
            m.triangle([-0.5, -0.5, 0.0], [0.5, -0.5, 0.0], [0.5, 0.5, 0.0]);
            m.triangle([-0.5, -0.5, 0.0], [0.5, 0.5, 0.0], [-0.5, 0.5, 0.0]);
        }

        MeshKind::Reeds => {
            for i in 0..7 {
                let a = i as f32 * 2.4;
                let x = a.cos() * 0.16;
                let y = a.sin() * 0.16;
                let h = 0.39 + 0.15 * a.sin();
                m.frustum([x, y], 0.022, 0.012, 0., h, 5, 0.);
                m.cone_z([x, y], 0.04, h - 0.06, h + 0.10, 5);
            }
        }
        MeshKind::GateLamp => {
            m.material = Material::Rock;
            m.box_([-0.10, -0.10, 0.0], [0.10, 0.10, 0.16]);
            m.material = Material::Gunmetal;
            m.box_([-0.05, -0.05, 0.16], [0.05, 0.05, 0.50]);
            m.material = Material::Energy;
            m.frustum([0., 0.], 0.105, 0.105, 0.46, 0.62, 8, 0.);
            m.material = Material::Brass;
            m.cone_z([0., 0.], 0.13, 0.62, 0.73, 8);
        }
        MeshKind::Causeway => {
            m.material = Material::Gunmetal;
            m.box_([-0.51, -0.39, 0.], [0.51, 0.39, 0.045]);
            m.material = Material::Brass;
            for y in [-0.36, 0.33] {
                m.box_([-0.5, y, 0.045], [0.5, y + 0.03, 0.055]);
            }
            m.material = Material::Skin;
            m.box_([-0.22, -0.016, 0.045], [0.22, 0.016, 0.057]);
        }
        MeshKind::Span => {
            m.material = Material::Gunmetal;
            for side in [-0.16, 0.16] {
                m.box_([-0.5, side - 0.018, 0.], [0.5, side + 0.018, 0.05]);
                for x in [-0.46, 0., 0.46] {
                    m.box_(
                        [x - 0.022, side - 0.022, 0.],
                        [x + 0.022, side + 0.022, 0.12],
                    );
                }
            }
            m.material = Material::Brass;
            for i in 0..12 {
                let x = i as f32 * 0.082 - 0.49;
                m.box_([x, -0.15, 0.018], [x + 0.076, 0.15, 0.047]);
            }
        }
        MeshKind::Pennant => {
            m.material = Material::Gunmetal;
            m.frustum([0., 0.], 0.13, 0.08, 0., 0.08, 8, 0.);
            m.cylinder([0., 0.], 0.017, 0.79, 8);
            m.material = Material::Brass;
            m.cone_z([0., 0.], 0.045, 0.77, 0.86, 6);
            m.material = Material::Livery;
            for i in 0..6 {
                let x = i as f32 * 0.057;
                let y = (i as f32 * 1.1).sin() * 0.033;
                m.box_(
                    [x, y, 0.49 + x * 0.18],
                    [x + 0.06, y + 0.034, 0.748 - x * 0.12],
                );
            }
        }
        MeshKind::FieldTent => {
            m.tapered_box(
                [-0.44, -0.32],
                [0.44, 0.32],
                [-0.38, -0.028],
                [0.38, 0.028],
                0.,
                0.39,
            );
            m.material = Material::Gunmetal;
            m.box_([-0.12, -0.33, 0.], [0.12, -0.19, 0.19]);
            m.material = Material::Brass;
            for x in [-0.39, 0.39] {
                m.box_([x - 0.016, -0.32, 0.], [x + 0.016, -0.29, 0.32]);
            }
        }
        MeshKind::PowerCore | MeshKind::LightHouse => {
            let light = kind == MeshKind::LightHouse;
            let h = if light { 0.76 } else { 0.32 };
            m.frustum([0., 0.], 0.28, 0.15, 0., h, 10, 0.);
            m.material = Material::Gunmetal;
            m.frustum([0., 0.], 0.23, 0.23, h, h + 0.05, 10, 0.);
            m.material = Material::Energy;
            m.frustum([0., 0.], 0.15, 0.15, h + 0.05, h + 0.21, 10, 0.);
            m.material = Material::Brass;
            m.cone_z([0., 0.], 0.23, h + 0.21, h + 0.33, 10);
            if !light {
                for i in 0..6 {
                    let a = i as f32 * std::f32::consts::TAU / 6.;
                    m.frustum(
                        [0.27 * a.cos(), 0.27 * a.sin()],
                        0.055,
                        0.043,
                        0.,
                        0.43,
                        6,
                        0.,
                    );
                }
            }
        }
        MeshKind::Transmitter => {
            m.frustum([0., 0.], 0.22, 0.12, 0., 0.16, 8, 0.);
            m.material = Material::Gunmetal;
            m.cylinder([0., 0.], 0.034, 0.66, 6);
            m.material = Material::Brass;
            m.frustum([0., 0.], 0.04, 0.31, 0.36, 0.52, 12, 0.);
            m.material = Material::Energy;
            m.frustum([0., 0.], 0.056, 0.056, 0.61, 0.7, 8, 0.);
        }
        MeshKind::Rail => {
            for i in 0..12 {
                let x = i as f32 * 0.082 - 0.48;
                m.box_([x, -0.15, 0.], [x + 0.033, 0.15, 0.018]);
            }
            m.material = Material::Gunmetal;
            for y in [-0.095, 0.095] {
                m.box_([-0.5, y, 0.015], [0.5, y + 0.018, 0.035]);
            }
        }
        MeshKind::Rampart => {
            m.tapered_box(
                [-0.49, -0.12],
                [0.49, 0.12],
                [-0.43, -0.085],
                [0.43, 0.085],
                0.,
                0.22,
            );
            m.material = Material::Gunmetal;
            for x in [-0.4, -0.2, 0., 0.2, 0.4] {
                m.box_([x - 0.06, -0.085, 0.21], [x + 0.06, 0.085, 0.31]);
            }
        }
        MeshKind::Crown => {
            m.material = Material::Brass;
            m.frustum([0., 0.], 0.41, 0.34, 0., 0.12, 10, 0.);
            for i in 0..8 {
                let a = i as f32 * std::f32::consts::TAU / 8.;
                m.cone_z([0.31 * a.cos(), 0.31 * a.sin()], 0.075, 0.08, 0.49, 5);
            }
            m.material = Material::Energy;
            m.frustum([0., 0.], 0.03, 0.16, 0.15, 0.44, 6, 0.);
            m.cone_z([0., 0.], 0.16, 0.44, 0.74, 6);
        }
        // Everything else is authored in `models`, and returned above.
        _ => {}
    }
    m.joint = 0.0;
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compact_models_keep_height_and_reduce_triangles() {
        for kind in [
            MeshKind::Infantry,
            MeshKind::PineTree,
            MeshKind::LeafTree,
            MeshKind::Shrub,
        ] {
            let (full, indices) = build_at(kind as usize);
            let (small, reduced) = build_at_detail(kind as usize, true);
            let height = |v: &[Vertex]| v.iter().map(|p| p.position[2]).fold(0., f32::max);
            assert!((height(&full) - height(&small)).abs() < 0.02);
            assert!(!reduced.is_empty() && reduced.len() * 5 < indices.len() * 3);
        }
    }

    #[test]
    fn every_vertex_has_a_uv_inside_its_atlas_cell() {
        // A UV outside its cell either samples a neighbour's skin or clamps to an
        // edge texel, and both read as "the art is wrong" rather than as a bug.
        for index in 0..MeshKind::all().len() {
            let (vertices, _) = build_at(index);
            let (u0, v0, du, dv) = crate::skins::cell_uv(index);
            for v in &vertices {
                assert!(
                    v.tex_coords[0] >= u0 - 1e-6
                        && v.tex_coords[0] <= u0 + du + 1e-6
                        && v.tex_coords[1] >= v0 - 1e-6
                        && v.tex_coords[1] <= v0 + dv + 1e-6,
                    "{} vertex uv {:?} escapes cell [{u0},{v0}] + [{du},{dv}]",
                    kind_of(index).label(),
                    v.tex_coords
                );
            }
        }
    }

    #[test]
    fn different_kinds_land_in_different_cells() {
        // The whole point of a shared atlas: two kinds must not sample the same
        // texels, or a tank wears a worker's skin. Comparing the column alone is
        // not enough -- cells a row apart share a column but differ in v.
        let mut cells: Vec<(usize, [f32; 4])> = (0..MeshKind::all().len())
            .map(|i| {
                (i, {
                    let (u0, v0, du, dv) = crate::skins::cell_uv(i);
                    [u0, v0, du, dv]
                })
            })
            .collect();
        cells.sort_by(|a, b| a.1.partial_cmp(&b.1).expect("uvs are comparable"));
        for pair in cells.windows(2) {
            assert!(
                pair[0].1 != pair[1].1,
                "cells {} and {} resolve to the same rect",
                pair[0].0,
                pair[1].0
            );
        }
    }

    #[test]
    fn a_box_face_covers_its_whole_cell() {
        // A projection that only spans part of the unit square would shrink the
        // skin onto one face and leave the rest untextured.
        let mut m = MeshBuilder::new();
        m.box_([-0.2, -0.1, 0.0], [0.2, 0.1, 0.3]);
        let (vertices, _) = m.build();
        assert_eq!(vertices.len(), 36);
        for face in vertices.as_chunks::<6>().0 {
            for [v0, v1, v2] in face.as_chunks::<3>().0 {
                let [a, b, c] = [v0.tex_coords, v1.tex_coords, v2.tex_coords];
                let area = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
                assert!(
                    (area.abs() - 1.0).abs() < 1e-6,
                    "collapsed texture coordinates: {a:?} {b:?} {c:?}"
                );
            }
        }
    }

    #[test]
    fn the_quad_is_flat_and_centred() {
        // Terrain, rings and dots are positioned entirely by the instance
        // transform, so this one mesh has to be a flat unit quad at the origin.
        // It was briefly defined as a flattened box, whose zero-area faces the
        // builder discards as degenerate -- an empty mesh that drew nothing at all.
        let m = build(MeshKind::Quad);
        assert!(!m.is_empty(), "the quad mesh is empty");
        for p in &m.positions {
            assert!(p[2].abs() < 1e-6, "quad is not flat: z={}", p[2]);
            assert!(p[0].abs() <= 0.5 + 1e-6 && p[1].abs() <= 0.5 + 1e-6);
        }
        assert_eq!(m.indices.len(), 6, "a quad is two triangles");
    }

    #[test]
    fn every_mesh_has_geometry() {
        for kind in MeshKind::all() {
            let m = build(*kind);
            assert!(!m.is_empty(), "{} produced no triangles", kind.label());
        }
    }

    #[test]
    fn positions_and_normals_stay_parallel() {
        // The build step zips these two arrays; a mismatch would silently shift
        // every normal by an index and produce lighting that looks almost right.
        for kind in MeshKind::all() {
            let m = build(*kind);
            assert_eq!(
                m.positions.len(),
                m.normals.len(),
                "{} has mismatched position/normal counts",
                kind.label()
            );
            assert_eq!(m.positions.len() as u32 * 3, {
                let indices: u32 = m.indices.iter().sum();
                let _ = indices;
                m.indices.len() as u32 * 3
            });
        }
    }

    #[test]
    fn every_vertex_normal_is_unit_length() {
        for kind in MeshKind::all() {
            for n in &build(*kind).normals {
                let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
                assert!(
                    (len - 1.0).abs() < 1e-3,
                    "{} produced a normal of length {len}",
                    kind.label()
                );
                assert!(
                    n.iter().all(|v| v.is_finite()),
                    "{} produced a non-finite normal: {n:?}",
                    kind.label()
                );
            }
        }
    }

    #[test]
    fn degenerate_triangles_are_dropped_rather_than_shaded_black() {
        let mut m = MeshBuilder::new();
        m.triangle([0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [2.0, 0.0, 0.0]);
        assert!(m.is_empty(), "collinear points must not become a triangle");
        m.triangle([0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0]);
        assert!(m.is_empty(), "a repeated point must not become a triangle");
    }

    #[test]
    fn indices_address_real_vertices() {
        for kind in MeshKind::all() {
            let m = build(*kind);
            let count = m.positions.len() as u32;
            for i in &m.indices {
                assert!(
                    *i < count,
                    "{} index {i} out of range for {count} vertices",
                    kind.label()
                );
            }
        }
    }

    /// Axis-aligned extent of a mesh, which is what a silhouette actually is.
    fn extents(kind: MeshKind) -> ([f32; 3], [f32; 3]) {
        let m = build(kind);
        let mut lo = [f32::MAX; 3];
        let mut hi = [f32::MIN; 3];
        for p in &m.positions {
            for i in 0..3 {
                lo[i] = lo[i].min(p[i]);
                hi[i] = hi[i].max(p[i]);
            }
        }
        (lo, hi)
    }

    fn size(kind: MeshKind) -> [f32; 3] {
        let (lo, hi) = extents(kind);
        [hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]]
    }

    #[test]
    fn no_two_units_share_a_bounding_box() {
        // The whole point of the module, and the thing that regressed silently
        // for the entire project before it existed.
        //
        // Bounding box, not triangle count. Worker and infantry are both three
        // boxes, so a count-based check called them identical -- while they are
        // in fact clearly different shapes. Counting primitives measures the
        // implementation; the box measures the outline a player sees.
        let units = [
            MeshKind::Scout,
            MeshKind::Paladin,
            MeshKind::TechWeapon,
            MeshKind::Warden,
            MeshKind::Mite,
            MeshKind::Broodling,
            MeshKind::Worker,
            MeshKind::Infantry,
            MeshKind::Tank,
            MeshKind::Commander,
            MeshKind::Convoy,
            MeshKind::Swarm,
            MeshKind::AetherRift,
            MeshKind::ResourceNode,
        ];
        for i in 0..units.len() {
            for j in (i + 1)..units.len() {
                let a = size(units[i]);
                let b = size(units[j]);
                let differs = (0..3).any(|k| (a[k] - b[k]).abs() > 0.02);
                assert!(
                    differs,
                    "{} and {} have the same bounding box {:?}, so they share a \
                     silhouette at any zoom",
                    units[i].label(),
                    units[j].label(),
                    a
                );
            }
        }
    }

    #[test]
    fn buildings_outscale_the_units_that_walk_past_them() {
        // Scale is how a player reads importance without reading a label.
        let biggest_unit = [
            MeshKind::Tank,
            MeshKind::Commander,
            MeshKind::Convoy,
            MeshKind::Swarm,
        ]
        .iter()
        .map(|k| size(*k)[0])
        .fold(0.0f32, f32::max);

        // Footprint buildings must be wider than any unit. This caught a tank
        // with a longer gun barrel than the refinery was wide, which is not a
        // style question: a tank wider than a refinery does not read as armour.
        for building in [
            MeshKind::Headquarters,
            MeshKind::Refinery,
            MeshKind::Barracks,
        ] {
            assert!(
                size(building)[0] > biggest_unit,
                "{} is {} wide, the largest unit is {biggest_unit}",
                building.label(),
                size(building)[0]
            );
        }

        // A tower is deliberately slender, so width is the wrong measure for it.
        // Height is what makes it read as a structure.
        assert!(
            size(MeshKind::Tower)[2] > size(MeshKind::Infantry)[2] * 2.0,
            "the tower must be much taller than a unit to read as built rather \
             than as a tall person"
        );
    }

    #[test]
    fn the_commander_is_the_tallest_thing_on_the_field() {
        // A player finds their commander by looking for the tall thing, so this
        // ordering is a gameplay cue rather than an aesthetic preference. It
        // failed the first time because the tank was shorter than a worker, which
        // is both wrong-looking and wrong-reading: armour should not be
        // out-topped by the person it was built to protect.
        let height = |k: MeshKind| {
            build(k)
                .positions
                .iter()
                .map(|p| p[2])
                .fold(f32::MIN, f32::max)
        };
        for kind in [
            MeshKind::Infantry,
            MeshKind::Worker,
            MeshKind::Tank,
            MeshKind::Swarm,
            MeshKind::Convoy,
        ] {
            assert!(
                height(MeshKind::Commander) > height(kind),
                "the commander must out-top {}",
                kind.label()
            );
        }
        assert!(height(MeshKind::Tank) > height(MeshKind::Worker));
    }

    #[test]
    fn structures_sit_flat_on_the_ground() {
        // Nothing may sink below z=0: these are placed on a terrain quad at the
        // cell's elevation, so a negative vertex disappears into the ground.
        //
        // Quad is excluded because it is the one centred mesh -- terrain, rings
        // and dots are positioned by the instance transform, not by the geometry.
        for kind in MeshKind::all().iter().filter(|k| **k != MeshKind::Quad) {
            for p in &build(*kind).positions {
                assert!(
                    p[2] >= -1e-6,
                    "{} has a vertex below the ground at z={}",
                    kind.label(),
                    p[2]
                );
            }
        }
    }

    #[test]
    fn every_content_definition_resolves_to_a_mesh() {
        for def in crate::content::content().all() {
            let m = definition_mesh(&def.id);
            assert!(
                !build(m).is_empty(),
                "{} resolved to an empty mesh ({})",
                def.id,
                m.label()
            );
        }
    }

    #[test]
    fn units_do_not_draw_as_buildings() {
        // The fallback for an unknown definition is a structure, so a unit that
        // missed the content lookup would render as a house. That is exactly the
        // kind of bug a screenshot catches and a unit test does not.
        for def in crate::content::content().all() {
            if def.is_structure() {
                continue;
            }
            assert_ne!(
                definition_mesh(&def.id),
                MeshKind::Structure,
                "{} is a unit but resolved to the generic structure mesh",
                def.id
            );
        }
    }

    #[test]
    fn structure_ids_map_to_their_own_meshes() {
        assert_eq!(
            structure_mesh("vanguard_headquarters"),
            MeshKind::Headquarters
        );
        assert_eq!(structure_mesh("vanguard_refinery"), MeshKind::Refinery);
        assert_eq!(structure_mesh("vanguard_barracks"), MeshKind::Barracks);
        assert_eq!(structure_mesh("obsidian_tower"), MeshKind::Tower);
        assert_eq!(
            structure_mesh("something_new"),
            MeshKind::Structure,
            "an unmapped structure must fall back, not vanish"
        );
    }
}

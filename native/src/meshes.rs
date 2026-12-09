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
            Boulder => "boulder",
        }
    }
}

/// Accumulates triangles and derives flat normals as it goes.
#[derive(Default)]
pub struct MeshBuilder {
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
            // The face normal is identical for all three vertices, which is what
            // makes the shading faceted.
            self.normals.push(normal);
            self.uvs.push(uv);
        }
        self.indices.extend([base, base + 1, base + 2]);
    }

    /// An axis-aligned box. The workhorse: most shapes are boxes plus a roof.
    ///
    /// Each face is planar-projected onto its own pair of axes and scaled to the
    /// box's footprint, so a skin covers every face at a consistent texel density
    /// instead of stretching on one axis and pinching on another. The box's own
    /// proportions are used as the aspect ratio, which keeps a wide hull from
    /// sampling a square patch of skin.
    pub fn box_(&mut self, min: [f32; 3], max: [f32; 3]) {
        let [x0, y0, z0] = min;
        let [x1, y1, z1] = max;
        let sx = (x1 - x0).abs().max(1e-6);
        let sy = (y1 - y0).abs().max(1e-6);

        // Top, then the four sides, then the bottom. Winding is counter-clockwise
        // when viewed from outside, so the face normal points away from the box.
        // `uv_rect` is in unit space; the axes chosen per face name which two
        // world axes the projection uses.
        self.face(
            [x0, y0, z1],
            [x1, y0, z1],
            [x1, y1, z1],
            [x0, y1, z1],
            |p| [(p[0] - x0) / sx, (p[1] - y0) / sy],
        );
        self.face(
            [x0, y1, z0],
            [x1, y1, z0],
            [x1, y1, z1],
            [x0, y1, z1],
            |p| [(p[0] - x0) / sx, (p[1] - y0) / sy],
        );
        self.face(
            [x0, y0, z0],
            [x1, y0, z0],
            [x1, y0, z1],
            [x0, y0, z1],
            |p| [(p[0] - x0) / sx, (p[1] - y0) / sy],
        );
        self.face(
            [x1, y0, z0],
            [x1, y1, z0],
            [x1, y1, z1],
            [x1, y0, z1],
            |p| [(p[1] - y0) / sy, (p[2] - z0) / sy],
        );
        self.face(
            [x0, y0, z0],
            [x0, y1, z0],
            [x0, y1, z1],
            [x0, y0, z1],
            |p| [(p[1] - y0) / sy, (p[2] - z0) / sy],
        );
        self.face(
            [x0, y0, z0],
            [x1, y0, z0],
            [x1, y1, z0],
            [x0, y1, z0],
            |p| [(p[0] - x0) / sx, (p[1] - y0) / sy],
        );
    }

    /// One quad as two triangles, with UVs projected by `uv_of`.
    ///
    /// A quad rather than two independent triangles so the diagonal is shared:
    /// the skin runs continuously across it instead of showing a seam where two
    /// separately-projected halves meet.
    fn face<F>(&mut self, a: [f32; 3], b: [f32; 3], c: [f32; 3], d: [f32; 3], uv_of: F)
    where
        F: Fn([f32; 3]) -> [f32; 2],
    {
        self.uv_triangle(a, b, c, uv_of(a), uv_of(b), uv_of(c));
        self.uv_triangle(a, c, d, uv_of(a), uv_of(c), uv_of(d));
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
        let bottom: Vec<[f32; 3]> = (0..sides)
            .map(|i| {
                let a = std::f32::consts::TAU * i as f32 / sides as f32;
                [
                    centre[0] + a.cos() * radius,
                    centre[1] + a.sin() * radius,
                    0.0,
                ]
            })
            .collect();
        let top: Vec<[f32; 3]> = bottom.iter().map(|p| [p[0], p[1], height]).collect();

        for i in 0..sides {
            let j = (i + 1) % sides;
            self.triangle(bottom[i], bottom[j], top[j]);
            self.triangle(bottom[i], top[j], top[i]);
            // Fan the cap; a fan is fine for the small side counts used here.
            self.triangle(top[0], top[j], top[i]);
        }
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
                self.uv_triangle(top[0], top[i], top[i + 1], [0.5, 0.0], [u0, 0.5], [u1, 0.5]);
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
        let vertices = self
            .positions
            .iter()
            .zip(&self.normals)
            .zip(&self.uvs)
            .map(|((p, n), u)| Vertex {
                position: *p,
                normal: *n,
                tex_coords: uv(*u),
            })
            .collect();
        (vertices, self.indices)
    }
}

/// The vertex array for a mesh kind, with UVs scaled into that kind's atlas cell.
///
/// The primitive builder works in unit square space because that is all a
/// procedural shape knows. The cell is applied here, once, so the per-face
/// projection in [MeshBuilder::box_] stays readable and no shape definition needs
/// to know the atlas grid exists.
pub fn build_at(index: usize) -> (Vec<Vertex>, Vec<u32>) {
    let (mut vertices, indices) = build(kind_of(index)).build();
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

        // Armored Vanguard Marine: legs, beveled chest cuirass, shoulder pauldrons,
        // visor helmet, power backpack, and forward-held plasma rifle (+X).
        MeshKind::Infantry => {
            // Boots & legs
            m.box_([-0.08, -0.10, 0.0], [0.06, -0.02, 0.13]);
            m.box_([-0.08, 0.02, 0.0], [0.06, 0.10, 0.13]);
            // Tapered armored torso cuirass
            m.tapered_box(
                [-0.09, -0.11],
                [0.09, 0.11],
                [-0.11, -0.13],
                [0.11, 0.13],
                0.12,
                0.30,
            );
            // Shoulder pauldrons
            m.tapered_box(
                [-0.08, -0.17],
                [0.08, -0.11],
                [-0.06, -0.15],
                [0.06, -0.10],
                0.22,
                0.32,
            );
            m.tapered_box(
                [-0.08, 0.11],
                [0.08, 0.17],
                [-0.06, 0.10],
                [0.06, 0.15],
                0.22,
                0.32,
            );
            // Power backpack
            m.box_([-0.15, -0.08, 0.14], [-0.09, 0.08, 0.29]);
            // Visor helmet
            m.frustum([0.0, 0.0], 0.08, 0.06, 0.30, 0.40, 6, 0.0);
            // Forward-pointing plasma rifle (+X)
            m.box_([0.06, -0.12, 0.18], [0.24, -0.06, 0.24]);
            m.box_([0.22, -0.10, 0.19], [0.28, -0.07, 0.23]);
        }

        // Ironclad Siege Tank: dual armored treads, sloped glacis hull, engine deck,
        // chamfered turret, cupola, and heavy long-barrel cannon with muzzle brake (+X).
        MeshKind::Tank => {
            // Left and right armored caterpillar tread pods
            m.tapered_box(
                [-0.34, -0.25],
                [0.32, -0.13],
                [-0.30, -0.23],
                [0.28, -0.13],
                0.0,
                0.13,
            );
            m.tapered_box(
                [-0.34, 0.13],
                [0.32, 0.25],
                [-0.30, 0.13],
                [0.28, 0.23],
                0.0,
                0.13,
            );
            // Sloped central armored hull
            m.tapered_box(
                [-0.30, -0.15],
                [0.30, 0.15],
                [-0.26, -0.14],
                [0.22, 0.14],
                0.05,
                0.17,
            );
            // Rear twin exhaust vents
            m.box_([-0.33, -0.11, 0.08], [-0.26, -0.03, 0.16]);
            m.box_([-0.33, 0.03, 0.08], [-0.26, 0.11, 0.16]);
            // Beveled heavy turret + commander cupola
            m.tapered_box(
                [-0.16, -0.14],
                [0.16, 0.14],
                [-0.12, -0.11],
                [0.12, 0.11],
                0.17,
                0.30,
            );
            m.frustum([-0.04, 0.0], 0.065, 0.05, 0.30, 0.35, 6, 0.0);
            // Main cannon barrel + heavy muzzle brake (+X)
            m.box_([0.12, -0.038, 0.21], [0.38, 0.038, 0.27]);
            m.box_([0.36, -0.055, 0.195], [0.42, 0.055, 0.285]);
        }

        // Vanguard Commander / Solar Paladin: heroic broad-shouldered dreadnought,
        // twin forearm cannons, crested mantle, and soaring command banner mast.
        MeshKind::Commander => {
            // Heavy armored legs & greaves
            m.tapered_box(
                [-0.13, -0.18],
                [0.13, -0.04],
                [-0.11, -0.15],
                [0.11, -0.04],
                0.0,
                0.16,
            );
            m.tapered_box(
                [-0.13, 0.04],
                [0.13, 0.18],
                [-0.11, 0.04],
                [0.11, 0.15],
                0.0,
                0.16,
            );
            // Broad hero chestplate & reactor core
            m.tapered_box(
                [-0.15, -0.18],
                [0.16, 0.18],
                [-0.18, -0.22],
                [0.18, 0.22],
                0.15,
                0.38,
            );
            // Winged pauldrons
            m.tapered_box(
                [-0.14, -0.27],
                [0.14, -0.18],
                [-0.10, -0.24],
                [0.10, -0.16],
                0.28,
                0.44,
            );
            m.tapered_box(
                [-0.14, 0.18],
                [0.14, 0.27],
                [-0.10, 0.16],
                [0.10, 0.24],
                0.28,
                0.44,
            );
            // Twin forearm cannons (+X)
            m.box_([0.12, -0.24, 0.20], [0.30, -0.16, 0.28]);
            m.box_([0.12, 0.16, 0.20], [0.30, 0.24, 0.28]);
            // Crested helm
            m.frustum([0.0, 0.0], 0.11, 0.08, 0.38, 0.49, 6, 0.0);
            // Towering command banner mast & halo crossbar (tallest unit on the field)
            m.box_([-0.12, -0.025, 0.38], [-0.06, 0.025, 0.68]);
            m.box_([-0.12, -0.11, 0.56], [-0.06, 0.11, 0.61]);
            m.cone_z([-0.09, 0.0], 0.055, 0.61, 0.72, 4);
        }

        // Industrial Harvester: tracked utility chassis, roll-cage cab, rear ore hopper,
        // and front articulated mining scoop (+X).
        MeshKind::Worker => {
            // Track pods
            m.box_([-0.16, -0.15, 0.0], [0.14, -0.09, 0.09]);
            m.box_([-0.16, 0.09, 0.0], [0.14, 0.15, 0.09]);
            // Utility body & armored cab
            m.tapered_box(
                [-0.16, -0.11],
                [0.12, 0.11],
                [-0.14, -0.09],
                [0.10, 0.09],
                0.06,
                0.19,
            );
            m.tapered_box(
                [-0.08, -0.08],
                [0.08, 0.08],
                [-0.06, -0.07],
                [0.06, 0.07],
                0.19,
                0.29,
            );
            // Rear mineral canister
            m.frustum([-0.14, 0.0], 0.07, 0.065, 0.14, 0.26, 6, 0.0);
            // Forward mining arms & mineral scoop (+X)
            m.box_([0.10, -0.12, 0.08], [0.22, -0.08, 0.14]);
            m.box_([0.10, 0.08, 0.08], [0.22, 0.12, 0.14]);
            m.tapered_box(
                [0.18, -0.12],
                [0.26, 0.12],
                [0.20, -0.10],
                [0.28, 0.10],
                0.05,
                0.16,
            );
        }

        // Armored Supply Convoy: 6-wheel logistics hauler with twin pressurized tanks.
        MeshKind::Convoy => {
            m.tapered_box(
                [-0.28, -0.18],
                [0.26, 0.18],
                [-0.26, -0.16],
                [0.24, 0.16],
                0.0,
                0.10,
            );
            // Forward armored cab
            m.tapered_box(
                [0.08, -0.14],
                [0.24, 0.14],
                [0.06, -0.12],
                [0.20, 0.12],
                0.10,
                0.24,
            );
            // Twin pressurized cargo cylinders
            m.frustum([-0.10, -0.08], 0.095, 0.085, 0.10, 0.29, 8, 0.0);
            m.frustum([-0.10, 0.08], 0.095, 0.085, 0.10, 0.29, 8, 0.0);
            m.box_([-0.18, -0.12, 0.29], [-0.02, 0.12, 0.32]);
        }

        // Rich faceted mineral vein jutting out of a rugged rock base.
        MeshKind::ResourceNode => {
            m.frustum([0.0, 0.0], 0.29, 0.22, 0.0, 0.09, 7, 0.2);
            m.cone_z([0.0, 0.0], 0.18, 0.05, 0.36, 5);
            m.cone_z([0.15, 0.08], 0.13, 0.03, 0.25, 5);
            m.cone_z([-0.13, -0.09], 0.14, 0.03, 0.23, 5);
            m.cone_z([0.04, -0.16], 0.11, 0.02, 0.19, 4);
            m.cone_z([-0.11, 0.13], 0.10, 0.02, 0.20, 4);
        }

        // Fortified Vanguard Command Bastion: sloped armored deck, elevated command
        // tower, 4 reinforced corner bunkers, and twin comms arrays.
        MeshKind::Headquarters => {
            m.tapered_box(
                [-0.47, -0.38],
                [0.47, 0.38],
                [-0.42, -0.33],
                [0.42, 0.33],
                0.0,
                0.16,
            );
            m.tapered_box(
                [-0.26, -0.22],
                [0.26, 0.22],
                [-0.20, -0.17],
                [0.20, 0.17],
                0.16,
                0.39,
            );
            m.tapered_box(
                [-0.23, -0.19],
                [0.23, 0.19],
                [-0.18, -0.15],
                [0.18, 0.15],
                0.39,
                0.46,
            );
            // Comms tower & radar dish
            m.box_([-0.04, -0.04, 0.46], [0.04, 0.04, 0.56]);
            m.frustum([0.0, 0.0], 0.10, 0.04, 0.52, 0.58, 6, 0.0);
            // Four corner bastion bunkers
            for (sx, sy) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                m.tapered_box(
                    [sx * 0.39 - 0.08, sy * 0.31 - 0.08],
                    [sx * 0.39 + 0.08, sy * 0.31 + 0.08],
                    [sx * 0.39 - 0.06, sy * 0.31 - 0.06],
                    [sx * 0.39 + 0.06, sy * 0.31 + 0.06],
                    0.14,
                    0.30,
                );
            }
        }

        // Industrial Ore Refinery: armored pad, twin domed silos, overhead pipe gantry,
        // smelting smokestack, and ore intake bay.
        MeshKind::Refinery => {
            m.tapered_box(
                [-0.46, -0.35],
                [0.46, 0.35],
                [-0.43, -0.32],
                [0.43, 0.32],
                0.0,
                0.11,
            );
            // Primary & secondary smelting silos with domed caps
            m.frustum([-0.20, 0.03], 0.17, 0.16, 0.11, 0.34, 8, 0.0);
            m.frustum([-0.20, 0.03], 0.16, 0.08, 0.34, 0.40, 8, 0.0);
            m.frustum([0.14, -0.10], 0.13, 0.12, 0.11, 0.26, 8, 0.0);
            m.frustum([0.14, -0.10], 0.12, 0.06, 0.26, 0.31, 8, 0.0);
            // Ore hopper & overhead pipe gantry
            m.tapered_box(
                [-0.40, 0.13],
                [-0.08, 0.30],
                [-0.36, 0.15],
                [-0.10, 0.28],
                0.11,
                0.22,
            );
            m.box_([-0.05, -0.05, 0.33], [0.28, 0.05, 0.40]);
            m.box_([0.22, -0.05, 0.24], [0.29, 0.05, 0.35]);
            // Exhaust stack
            m.frustum([0.32, 0.16], 0.055, 0.04, 0.11, 0.48, 6, 0.0);
        }

        // Supply Depot: armored pad with twin beveled cargo pods, tie-down straps, and beacon.
        MeshKind::SupplyDepot => {
            m.tapered_box(
                [-0.38, -0.30],
                [0.38, 0.30],
                [-0.35, -0.27],
                [0.35, 0.27],
                0.0,
                0.08,
            );
            m.tapered_box(
                [-0.30, -0.22],
                [-0.03, 0.22],
                [-0.27, -0.19],
                [-0.05, 0.19],
                0.08,
                0.24,
            );
            m.tapered_box(
                [0.03, -0.22],
                [0.30, 0.22],
                [0.05, -0.19],
                [0.27, 0.19],
                0.08,
                0.24,
            );
            // Heavy cross-straps & beacon post
            m.box_([-0.34, -0.05, 0.08], [0.34, 0.05, 0.26]);
            m.box_([0.28, 0.20, 0.08], [0.33, 0.25, 0.31]);
        }

        // Military Garrison Barracks: wide armored hangar with sloped roof ribs,
        // central bay doors, and flank floodlight towers.
        MeshKind::Barracks => {
            m.tapered_box(
                [-0.46, -0.24],
                [0.46, 0.24],
                [-0.42, -0.20],
                [0.42, 0.20],
                0.0,
                0.22,
            );
            m.tapered_box(
                [-0.40, -0.18],
                [0.40, 0.18],
                [-0.34, -0.08],
                [0.34, 0.08],
                0.22,
                0.33,
            );
            // Central armored deploy bay
            m.tapered_box(
                [-0.14, -0.27],
                [0.14, 0.27],
                [-0.11, -0.23],
                [0.11, 0.23],
                0.0,
                0.28,
            );
            // Roof radar mast & flank pylons
            m.box_([0.24, -0.03, 0.30], [0.29, 0.03, 0.42]);
            m.box_([-0.44, -0.24, 0.0], [-0.38, -0.18, 0.31]);
            m.box_([0.38, -0.24, 0.0], [0.44, -0.18, 0.31]);
        }

        // Vanguard Defense Turret Tower: reinforced octagonal pedestal, armored gun
        // deck, twin autocannon barrels, and sensor spire.
        MeshKind::Tower => {
            m.frustum([0.0, 0.0], 0.24, 0.17, 0.0, 0.18, 8, 0.0);
            m.frustum([0.0, 0.0], 0.14, 0.11, 0.18, 0.68, 8, 0.0);
            m.frustum([0.0, 0.0], 0.24, 0.21, 0.68, 0.80, 8, 0.0);
            m.tapered_box(
                [-0.14, -0.14],
                [0.14, 0.14],
                [-0.11, -0.11],
                [0.11, 0.11],
                0.80,
                0.90,
            );
            // Twin autocannon barrels (+X)
            m.box_([0.12, -0.08, 0.81], [0.30, -0.03, 0.86]);
            m.box_([0.12, 0.03, 0.81], [0.30, 0.08, 0.86]);
            m.cone_z([0.0, 0.0], 0.06, 0.90, 1.00, 6);
        }

        // Crimson Swarm Spawnling / Mite: predatory insectoid carapace, curved
        // dorsal spine ridge, 4 angled scythe legs, and forward pincer mandibles (+X).
        MeshKind::Swarm => {
            // Segmented low carapace thorax & abdomen
            m.tapered_box(
                [-0.22, -0.14],
                [0.16, 0.14],
                [-0.16, -0.10],
                [0.14, 0.10],
                0.05,
                0.18,
            );
            m.tapered_box(
                [-0.26, -0.10],
                [-0.12, 0.10],
                [-0.22, -0.06],
                [-0.10, 0.06],
                0.07,
                0.22,
            );
            // Dorsal bio-crest spines
            m.cone_z([-0.06, 0.0], 0.07, 0.16, 0.30, 4);
            m.cone_z([0.08, 0.0], 0.06, 0.15, 0.27, 4);
            // Forward pincer mandibles (+X)
            m.tapered_box(
                [0.14, -0.13],
                [0.30, -0.05],
                [0.16, -0.10],
                [0.32, -0.04],
                0.04,
                0.14,
            );
            m.tapered_box(
                [0.14, 0.05],
                [0.30, 0.13],
                [0.16, 0.04],
                [0.32, 0.10],
                0.04,
                0.14,
            );
            // Four splayed insectoid legs grounded at z = 0
            for (lx, ly) in [(-0.14, -0.22), (0.06, -0.22), (-0.14, 0.22), (0.06, 0.22)] {
                m.tapered_box(
                    [lx - 0.04, ly - 0.04],
                    [lx + 0.04, ly + 0.04],
                    [lx - 0.03, ly * 0.55 - 0.03],
                    [lx + 0.03, ly * 0.55 + 0.03],
                    0.0,
                    0.12,
                );
            }
        }

        // Aether Rift: hexagonal containment plinth with twin jagged crystalline spires
        // and levitating diamond shard apex.
        MeshKind::AetherRift => {
            m.frustum([0.0, 0.0], 0.30, 0.24, 0.0, 0.08, 6, 0.0);
            m.cone_z([0.0, 0.0], 0.18, 0.06, 0.62, 6);
            m.cone_z([0.14, 0.10], 0.09, 0.06, 0.38, 4);
            m.cone_z([-0.14, -0.08], 0.10, 0.06, 0.42, 4);
            // Levitating crystal crown
            m.frustum([0.0, 0.0], 0.02, 0.08, 0.56, 0.67, 4, 0.785);
            m.cone_z([0.0, 0.0], 0.08, 0.67, 0.78, 4);
        }

        MeshKind::Structure => {
            m.tapered_box(
                [-0.26, -0.26],
                [0.26, 0.26],
                [-0.22, -0.22],
                [0.22, 0.22],
                0.0,
                0.20,
            );
            m.tapered_box(
                [-0.22, -0.22],
                [0.22, 0.22],
                [-0.12, -0.12],
                [0.12, 0.12],
                0.20,
                0.30,
            );
        }

        // Crimson Swarm Ravager / Broodling: hulking heavy bio-charger with horned
        // armored carapace plates and twin slashing fore-scythes (+X).
        MeshKind::SwarmRavager => {
            // Massive armored carapace shell
            m.tapered_box(
                [-0.26, -0.20],
                [0.20, 0.20],
                [-0.20, -0.16],
                [0.18, 0.16],
                0.06,
                0.26,
            );
            // Armored ribbed spine plates
            m.tapered_box(
                [-0.22, -0.13],
                [0.14, 0.13],
                [-0.14, -0.08],
                [0.10, 0.08],
                0.24,
                0.34,
            );
            m.cone_z([-0.12, 0.0], 0.09, 0.26, 0.42, 4);
            // Horned battering crest (+X)
            m.cone_z([0.24, 0.0], 0.11, 0.14, 0.38, 4);
            // Twin heavy slashing fore-scythes (+X)
            m.tapered_box(
                [0.16, -0.22],
                [0.36, -0.10],
                [0.18, -0.18],
                [0.38, -0.12],
                0.02,
                0.18,
            );
            m.tapered_box(
                [0.16, 0.10],
                [0.36, 0.22],
                [0.18, 0.12],
                [0.38, 0.18],
                0.02,
                0.18,
            );
            // Four thick bio-legs grounded at z = 0
            for (lx, ly) in [(-0.18, -0.26), (0.08, -0.26), (-0.18, 0.26), (0.08, 0.26)] {
                m.tapered_box(
                    [lx - 0.06, ly - 0.05],
                    [lx + 0.06, ly + 0.05],
                    [lx - 0.04, ly * 0.65 - 0.04],
                    [lx + 0.04, ly * 0.65 + 0.04],
                    0.0,
                    0.16,
                );
            }
        }

        // Crimson Swarm Brood Hatchery / Hive: organic volcanic bio-mound with ribbed
        // carapace buttresses and jutting hive spires.
        MeshKind::SwarmHive => {
            m.frustum([0.0, 0.0], 0.44, 0.34, 0.0, 0.18, 7, 0.0);
            m.frustum([0.0, 0.0], 0.34, 0.22, 0.18, 0.34, 7, 0.22);
            // Six organic brood spires ringing the caldera
            for i in 0..6 {
                let a = std::f32::consts::TAU * i as f32 / 6.0;
                let cx = a.cos() * 0.26;
                let cy = a.sin() * 0.26;
                m.cone_z([cx, cy], 0.10, 0.12, 0.44 + (i % 2) as f32 * 0.08, 4);
            }
            // Central hatchery crown
            m.cone_z([0.0, 0.0], 0.15, 0.24, 0.56, 5);
        }

        // Obsidian Order Crystalline Warrior (Sentinel / Warden): sleek faceted diamond
        // monolith torso, floating chevron shoulder pylons, and forward energy lance (+X).
        MeshKind::ObsidianConstruct => {
            // Grounded hover-plinth shadow pedestal (minimal footprint)
            m.frustum([0.0, 0.0], 0.12, 0.04, 0.0, 0.08, 4, 0.785);
            // Inverted diamond lower chassis -> tall faceted upper torso
            m.frustum([0.0, 0.0], 0.06, 0.16, 0.08, 0.28, 4, 0.785);
            m.frustum([0.0, 0.0], 0.16, 0.11, 0.28, 0.44, 4, 0.785);
            m.cone_z([0.0, 0.0], 0.11, 0.44, 0.54, 4);
            // Twin floating chevron shoulder pylons
            m.frustum([0.0, -0.21], 0.04, 0.07, 0.20, 0.36, 4, 0.785);
            m.cone_z([0.0, -0.21], 0.07, 0.36, 0.45, 4);
            m.frustum([0.0, 0.21], 0.04, 0.07, 0.20, 0.36, 4, 0.785);
            m.cone_z([0.0, 0.21], 0.07, 0.36, 0.45, 4);
            // Forward crystalline prism lance (+X)
            m.tapered_box(
                [0.12, -0.045],
                [0.30, 0.045],
                [0.14, -0.02],
                [0.34, 0.02],
                0.24,
                0.30,
            );
        }

        // Obsidian Order Monolith / Guardian / Obelisk: stepped crystalline ziggurat
        // crowned with a soaring beveled obelisk and 4 orbiting corner shards.
        MeshKind::ObsidianMonolith => {
            m.frustum([0.0, 0.0], 0.36, 0.28, 0.0, 0.14, 4, 0.785);
            m.frustum([0.0, 0.0], 0.26, 0.18, 0.14, 0.26, 4, 0.785);
            // Floating beveled central obelisk spire
            m.frustum([0.0, 0.0], 0.09, 0.17, 0.28, 0.54, 4, 0.785);
            m.frustum([0.0, 0.0], 0.17, 0.11, 0.54, 0.80, 4, 0.785);
            m.cone_z([0.0, 0.0], 0.11, 0.80, 0.98, 4);
            // Four orbiting corner prism shards
            for (sx, sy) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                let cx = sx * 0.24;
                let cy = sy * 0.24;
                m.frustum([cx, cy], 0.03, 0.06, 0.22, 0.44, 4, 0.785);
                m.cone_z([cx, cy], 0.06, 0.44, 0.56, 4);
            }
        }

        // Obsidian Order Colossus: broad tripod crystalline siege walker with elevated
        // sanctum prism core and twin forward beam lances (+X).
        MeshKind::ObsidianColossus => {
            // Three splayed crystalline strider legs grounded at z = 0
            for i in 0..3 {
                let a = std::f32::consts::TAU * i as f32 / 3.0 + 0.52;
                let fx = a.cos() * 0.30;
                let fy = a.sin() * 0.30;
                m.tapered_box(
                    [fx - 0.06, fy - 0.06],
                    [fx + 0.06, fy + 0.06],
                    [fx * 0.45 - 0.05, fy * 0.45 - 0.05],
                    [fx * 0.45 + 0.05, fy * 0.45 + 0.05],
                    0.0,
                    0.24,
                );
            }
            // Elevated hexagonal sanctum chassis & floating crystal core
            m.frustum([0.0, 0.0], 0.24, 0.20, 0.20, 0.36, 6, 0.0);
            m.frustum([0.0, 0.0], 0.14, 0.18, 0.36, 0.48, 6, 0.0);
            m.cone_z([0.0, 0.0], 0.18, 0.48, 0.60, 6);
            // Twin forward siege prism beams (+X)
            m.box_([0.14, -0.18, 0.26], [0.36, -0.11, 0.33]);
            m.box_([0.14, 0.11, 0.26], [0.36, 0.18, 0.33]);
        }

        // Layered evergreen pine tree: grounded trunk + 3 offset hexagonal bough tiers.
        MeshKind::PineTree => {
            m.frustum([0.0, 0.0], 0.065, 0.045, 0.0, 0.24, 6, 0.0);
            m.frustum([0.0, 0.0], 0.25, 0.08, 0.16, 0.42, 6, 0.0);
            m.frustum([0.0, 0.0], 0.20, 0.06, 0.34, 0.60, 6, 0.52);
            m.cone_z([0.0, 0.0], 0.14, 0.50, 0.80, 6);
        }

        // Jagged rocky outcrop / boulder cluster: interlocking faceted crags.
        MeshKind::Boulder => {
            m.frustum([0.0, 0.0], 0.26, 0.17, 0.0, 0.18, 6, 0.15);
            m.frustum([0.02, -0.02], 0.17, 0.06, 0.18, 0.29, 5, 0.4);
            m.frustum([0.15, 0.09], 0.15, 0.07, 0.0, 0.16, 5, 0.8);
            m.frustum([-0.14, -0.08], 0.13, 0.05, 0.0, 0.13, 5, 1.3);
        }
    }
    m
}

#[cfg(test)]
mod tests {
    use super::*;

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
        let us: Vec<f32> = vertices.iter().map(|v| v.tex_coords[0]).collect();
        let vs: Vec<f32> = vertices.iter().map(|v| v.tex_coords[1]).collect();
        let u_lo = us.iter().cloned().fold(f32::INFINITY, f32::min);
        let u_hi = us.iter().cloned().fold(f32::NEG_INFINITY, f32::max);
        let v_lo = vs.iter().cloned().fold(f32::INFINITY, f32::min);
        let v_hi = vs.iter().cloned().fold(f32::NEG_INFINITY, f32::max);
        assert!((u_lo - 0.0).abs() < 1e-6, "box u does not reach 0: {u_lo}");
        assert!((u_hi - 1.0).abs() < 1e-6, "box u does not reach 1: {u_hi}");
        assert!((v_lo - 0.0).abs() < 1e-6, "box v does not reach 0: {v_lo}");
        assert!(v_hi > 0.4, "box v barely spans the cell: {v_hi}");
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

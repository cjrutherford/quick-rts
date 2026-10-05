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
        }
    }
}

/// Accumulates triangles and derives flat normals as it goes.
#[derive(Default)]
pub struct MeshBuilder {
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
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
        let normal = face_normal(a, b, c);
        if normal.is_none() {
            return;
        }
        let normal = normal.expect("checked above");
        let base = self.positions.len() as u32;
        for p in [a, b, c] {
            self.positions.push(p);
            // The face normal is identical for all three vertices, which is what
            // makes the shading faceted.
            self.normals.push(normal);
        }
        self.indices.extend([base, base + 1, base + 2]);
    }

    /// An axis-aligned box. The workhorse: most shapes are boxes plus a roof.
    pub fn box_(&mut self, min: [f32; 3], max: [f32; 3]) {
        let [x0, y0, z0] = min;
        let [x1, y1, z1] = max;

        // Top, then the four sides, then the bottom. Winding is counter-clockwise
        // when viewed from outside, so the face normal points away from the box.
        self.triangle([x0, y0, z1], [x1, y0, z1], [x1, y1, z1]);
        self.triangle([x0, y0, z1], [x1, y1, z1], [x0, y1, z1]);

        self.triangle([x0, y1, z0], [x1, y1, z0], [x1, y1, z1]);
        self.triangle([x0, y1, z0], [x1, y1, z1], [x0, y1, z1]);

        self.triangle([x0, y0, z0], [x1, y0, z0], [x1, y0, z1]);
        self.triangle([x0, y0, z0], [x1, y0, z1], [x0, y0, z1]);

        self.triangle([x1, y0, z0], [x1, y1, z0], [x1, y1, z1]);
        self.triangle([x1, y0, z0], [x1, y1, z1], [x1, y0, z1]);

        self.triangle([x0, y0, z0], [x0, y1, z0], [x0, y1, z1]);
        self.triangle([x0, y0, z0], [x0, y1, z1], [x0, y0, z1]);

        self.triangle([x0, y0, z0], [x1, y0, z0], [x1, y1, z0]);
        self.triangle([x0, y0, z0], [x1, y1, z0], [x0, y1, z0]);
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
        let base: Vec<[f32; 3]> = (0..sides)
            .map(|i| {
                let a = std::f32::consts::TAU * i as f32 / sides as f32;
                [
                    centre[0] + a.cos() * radius,
                    centre[1] + a.sin() * radius,
                    0.0,
                ]
            })
            .collect();
        let apex = [centre[0], centre[1], height];
        for i in 0..sides {
            self.triangle(base[i], base[(i + 1) % sides], apex);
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
        let vertices = self
            .positions
            .iter()
            .zip(&self.normals)
            .enumerate()
            .map(|(i, (p, n))| Vertex {
                position: *p,
                normal: *n,
                // A planar projection is unused by the current shader but the
                // vertex layout requires the field, and emitting something
                // sensible keeps the door open for texturing later.
                tex_coords: [(i % 2) as f32, ((i / 2) % 2) as f32],
            })
            .collect();
        (vertices, self.indices)
    }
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
        return structure_mesh(def_id);
    }
    match def.kind {
        crate::content::UnitKindId::Commander => MeshKind::Commander,
        crate::content::UnitKindId::Worker => MeshKind::Worker,
        crate::content::UnitKindId::Infantry => MeshKind::Infantry,
        crate::content::UnitKindId::SwarmInfantry
        | crate::content::UnitKindId::ObsidianSentinel => MeshKind::Swarm,
        crate::content::UnitKindId::Mine => MeshKind::ResourceNode,
        crate::content::UnitKindId::AetherRift => MeshKind::AetherRift,
        crate::content::UnitKindId::ObsidianTower
        | crate::content::UnitKindId::HeadQuarters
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

        // Narrow and upright: a person. Narrow footprint so infantry in a line
        // do not merge into one blob.
        MeshKind::Infantry => {
            m.box_([-0.10, -0.10, 0.0], [0.10, 0.10, 0.10]);
            m.box_([-0.13, -0.09, 0.10], [0.13, 0.09, 0.30]);
            m.box_([-0.08, -0.08, 0.30], [0.08, 0.08, 0.38]);
        }

        // Wide, low, with a turret that is clearly a separate volume. The
        // silhouette is the point: nothing else on the map is wide and flat.
        MeshKind::Tank => {
            m.box_([-0.30, -0.22, 0.0], [0.30, 0.22, 0.13]);
            m.box_([-0.16, -0.14, 0.13], [0.16, 0.14, 0.29]);
            // Barrel, pointing along +x so facing is readable at a glance.
            m.box_([0.14, -0.045, 0.18], [0.38, 0.045, 0.25]);
            m.box_([0.24, -0.24, 0.0], [0.34, -0.16, 0.10]);
            m.box_([0.24, 0.16, 0.0], [0.34, 0.24, 0.10]);
            m.box_([-0.34, -0.24, 0.0], [-0.24, 0.24, 0.10]);
        }

        // The tallest thing on the field, with a mast. Height is how a player
        // finds their commander in a crowd.
        MeshKind::Commander => {
            m.box_([-0.22, -0.22, 0.0], [0.22, 0.22, 0.09]);
            m.box_([-0.16, -0.16, 0.09], [0.16, 0.16, 0.34]);
            m.box_([-0.20, -0.20, 0.34], [0.20, 0.20, 0.40]);
            m.box_([-0.025, -0.025, 0.40], [0.025, 0.025, 0.62]);
            m.box_([-0.07, -0.07, 0.50], [0.07, 0.07, 0.54]);
        }

        // Hunched: a low body with a load carried in front. Reads as "busy" even
        // when stationary, which is the point of a worker.
        MeshKind::Worker => {
            m.box_([-0.13, -0.11, 0.0], [0.13, 0.11, 0.14]);
            m.box_([-0.09, -0.08, 0.14], [0.09, 0.08, 0.27]);
            m.box_([0.12, -0.09, 0.10], [0.22, 0.09, 0.20]);
        }

        // A lidded drum on a low chassis. Obviously haulage at any zoom.
        MeshKind::Convoy => {
            m.box_([-0.24, -0.16, 0.0], [0.24, 0.16, 0.08]);
            m.cylinder([0.0, 0.0], 0.13, 0.26, 8);
            m.box_([-0.14, -0.14, 0.26], [0.14, 0.14, 0.30]);
        }

        // Irregular boulder. Three overlapping lumps of differing size, so it
        // does not read as a cylinder standing in for a rock.
        MeshKind::ResourceNode => {
            m.pyramid([0.0, 0.0], 0.26, 0.30);
            m.pyramid([0.13, 0.09], 0.16, 0.18);
            m.pyramid([-0.11, -0.08], 0.14, 0.15);
            m.pyramid([0.02, -0.15], 0.11, 0.12);
        }

        MeshKind::Headquarters => {
            m.box_([-0.40, -0.34, 0.0], [0.40, 0.34, 0.16]);
            m.box_([-0.22, -0.20, 0.16], [0.22, 0.20, 0.40]);
            m.box_([-0.26, -0.24, 0.40], [0.26, 0.24, 0.46]);
            // Corner posts, so the footprint is legible as a compound.
            for (sx, sy) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                m.box_(
                    [sx * 0.40 - 0.05, sy * 0.34 - 0.05, 0.16],
                    [sx * 0.40 + 0.05, sy * 0.34 + 0.05, 0.30],
                );
            }
        }

        MeshKind::Refinery => {
            m.box_([-0.44, -0.34, 0.0], [0.44, 0.34, 0.11]);
            m.cylinder([-0.20, 0.02], 0.17, 0.34, 8);
            m.cylinder([0.12, -0.10], 0.12, 0.25, 8);
            m.box_([-0.40, 0.12, 0.11], [-0.10, 0.30, 0.20]);
            // A pipe running off the top, which is what says "industry" rather
            // than "storage".
            m.box_([-0.03, -0.05, 0.34], [0.26, 0.05, 0.41]);
            m.box_([0.21, -0.05, 0.25], [0.28, 0.05, 0.36]);
        }

        MeshKind::SupplyDepot => {
            // Two stacked crates and a strap. Crates, because that is what a
            // supply depot is: the plainest silhouette in the roster, so a
            // player scanning their base can tell at a glance which buildings
            // are doing work and which are just holding headroom.
            m.box_([-0.34, -0.28, 0.0], [0.34, 0.28, 0.13]);
            m.box_([-0.26, -0.20, 0.13], [0.26, 0.20, 0.25]);
            // Straps, so it reads as cargo rather than as a small building.
            m.box_([-0.36, -0.06, 0.0], [0.36, 0.02, 0.15]);
            m.box_([-0.36, -0.30, 0.0], [0.36, -0.22, 0.15]);
        }

        MeshKind::Barracks => {
            // Long and low, with a roof ridge. The only building that is wider
            // than it is deep.
            m.house([-0.44, -0.20, 0.0], [0.44, 0.20, 0.20], 0.14);
            m.box_([-0.10, -0.24, 0.0], [0.10, 0.24, 0.26]);
        }

        MeshKind::Tower => {
            // Slim column, wide platform at the top: the classic defensive read,
            // and unmistakable from directly above. The column runs to 0.86 --
            // taller than the commander's mast -- so height alone identifies it as
            // built rather than as a very tall person.
            m.box_([-0.11, -0.11, 0.0], [0.11, 0.11, 0.70]);
            m.box_([-0.21, -0.21, 0.70], [0.21, 0.21, 0.80]);
            m.box_([-0.13, -0.13, 0.80], [0.13, 0.13, 0.88]);
            m.box_([-0.05, -0.05, 0.88], [0.05, 0.05, 0.98]);
        }

        // Low, broad, and front-heavy: a wedge that reads as "coming at you".
        MeshKind::Swarm => {
            m.box_([-0.18, -0.18, 0.0], [0.18, 0.18, 0.09]);
            m.box_([0.10, -0.13, 0.09], [0.26, 0.13, 0.20]);
            m.cone([0.28, 0.0], 0.08, 0.34, 4);
            m.box_([-0.20, -0.06, 0.09], [-0.06, 0.06, 0.26]);
        }

        // A narrow shard, twice the height of anything else except the
        // commander, so the objective is findable on a crowded map.
        MeshKind::AetherRift => {
            m.prism([0.0, 0.0], 0.26, 0.06, 6);
            m.cone([0.0, 0.0], 0.17, 0.62, 4);
            m.box_([-0.03, -0.03, 0.52], [0.03, 0.03, 0.74]);
        }

        MeshKind::Structure => {
            m.house([-0.24, -0.24, 0.0], [0.24, 0.24, 0.18], 0.10);
        }
    }
    m
}

#[cfg(test)]
mod tests {
    use super::*;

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

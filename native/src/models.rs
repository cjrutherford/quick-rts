//! The authored models: every unit, building and tree on the battlefield.
//!
//! A unit is a few dozen pixels tall in play, so each of these is built around
//! one feature that survives at that size -- a rifleman's shoulders, a tank's
//! gun, a harvester's hopper -- and everything else stays quiet around it.
//!
//! Three rules keep an army readable:
//!
//! * **One loud colour.** `Livery` is the team colour and goes on the largest
//!   upward-facing part. `Brass` is for a few small fittings, because it is close
//!   to a rival's amber.
//! * **Dark feet.** Tracks, boots and foundations are `Gunmetal`, so a model is
//!   lighter toward the top and sits on the ground instead of hovering over it.
//! * **Detail faces south.** The camera looks north, so a building's door,
//!   windows and signage belong on its `-y` side.
//!
//! `+x` is forward. Everything rests on `z = 0`.

use crate::meshes::{Material::*, MeshBuilder, MeshKind};

type P = [f32; 3];

/// Builds the authored model for `kind`, or returns false if it has none here.
pub(crate) fn build(kind: MeshKind, m: &mut MeshBuilder) -> bool {
    match kind {
        MeshKind::Infantry => infantry(m, false),
        MeshKind::Commander => commander(m),
        MeshKind::TechWeapon => tech_weapon(m),
        MeshKind::Paladin => paladin(m),
        MeshKind::Scout => scout(m),
        MeshKind::Worker => harvester(m),
        MeshKind::Tank => tank(m),
        MeshKind::Howitzer => howitzer(m),
        MeshKind::Convoy => truck(m),
        MeshKind::RescueTruck => rescue_truck(m),
        MeshKind::AlarmBell => alarm_bell(m),
        MeshKind::AidStation => aid_station(m),
        MeshKind::SnowStake => {
            m.material = Gunmetal;
            m.box_([-0.065, -0.065, 0.], [0.065, 0.065, 0.54]);
            m.material = Bone;
            m.box_([-0.07, -0.07, 0.25], [0.07, 0.07, 0.35]);
            m.material = Ember;
            m.box_([-0.085, -0.085, 0.52], [0.085, 0.085, 0.7]);
        }
        MeshKind::Swarm => spawnling(m),
        MeshKind::Mite => mite(m),
        MeshKind::Broodling => broodling(m),
        MeshKind::SwarmRavager => ravager(m),
        MeshKind::ObsidianConstruct => sentinel(m),
        MeshKind::Warden => warden(m),
        MeshKind::ObsidianColossus => colossus(m),
        MeshKind::Headquarters => headquarters(m),
        MeshKind::Barracks => barracks(m),
        MeshKind::Refinery => refinery(m),
        MeshKind::SupplyDepot => depot(m),
        MeshKind::Tower => tower(m),
        MeshKind::Structure => workshop(m),
        MeshKind::Foundry => foundry(m),
        MeshKind::Lab => lab(m),
        MeshKind::SwarmHive => hive(m),
        MeshKind::ObsidianMonolith => monolith(m),
        MeshKind::ResourceNode => gold_mine(m),
        MeshKind::AetherRift => aether_rift(m),
        MeshKind::PineTree => pine(m, 10),
        MeshKind::LeafTree => leaf_tree(m),
        MeshKind::Shrub => shrub(m),
        MeshKind::Boulder => boulder(m),
        _ => return false,
    }
    m.joint = 0.0;
    true
}

// ---------------------------------------------------------------------------
// Vanguard: people
// ---------------------------------------------------------------------------

/// Legs, torso, shoulders and helmet, `s` times a rifleman's size.
fn trooper(m: &mut MeshBuilder, s: f32, compact: bool) {
    let sides = if compact { 4 } else { 8 };
    let p = |x: f32, y: f32, z: f32| [x * s, y * s, z * s];
    for side in [-1.0f32, 1.0] {
        m.joint = side;
        m.material = Gunmetal;
        m.box_(
            p(-0.05, side * 0.066 - 0.036, 0.0),
            p(0.082, side * 0.066 + 0.036, 0.055),
        );
        m.material = Plain;
        m.limb(
            p(0.0, side * 0.066, 0.05),
            p(0.0, side * 0.054, 0.20),
            0.037 * s,
            0.046 * s,
            sides,
        );
        m.joint = 0.0;
        // Arms reach forward to whatever is being carried.
        m.limb(
            p(0.0, side * 0.142, 0.30),
            p(0.125, side * 0.088, 0.235),
            0.036 * s,
            0.028 * s,
            sides,
        );
        m.material = Livery;
        m.ball(
            p(0.0, side * 0.145, 0.335),
            p(0.076, 0.062, 0.062),
            if compact { 4 } else { 10 },
            if compact { 2 } else { 6 },
        );
    }
    m.material = Gunmetal;
    m.box_(p(-0.065, -0.085, 0.185), p(0.065, 0.085, 0.215));
    m.box_(p(-0.155, -0.075, 0.215), p(-0.07, 0.075, 0.355));
    m.material = Skin;
    m.tapered_box(
        [-0.066 * s, -0.080 * s],
        [0.074 * s, 0.080 * s],
        [-0.082 * s, -0.112 * s],
        [0.086 * s, 0.112 * s],
        0.21 * s,
        0.355 * s,
    );
    m.material = Livery;
    m.ball(
        p(0.0, 0.0, 0.408),
        p(0.074, 0.066, 0.066),
        if compact { 6 } else { 12 },
        if compact { 4 } else { 7 },
    );
    m.material = Energy;
    m.box_(p(0.045, -0.044, 0.392), p(0.079, 0.044, 0.420));
}

fn infantry(m: &mut MeshBuilder, compact: bool) {
    trooper(m, 1.0, compact);
    m.joint = 2.0;
    m.material = Gunmetal;
    m.box_([-0.03, -0.098, 0.215], [0.20, -0.056, 0.262]);
    m.box_([0.07, -0.090, 0.165], [0.105, -0.064, 0.22]);
    m.limb(
        [0.19, -0.077, 0.242],
        [0.335, -0.077, 0.242],
        0.015,
        0.015,
        if compact { 4 } else { 8 },
    );
}

fn commander(m: &mut MeshBuilder) {
    trooper(m, 1.36, false);
    // Full-length cape: the widest patch of team colour any soldier wears.
    m.material = Livery;
    m.tapered_box(
        [-0.34, -0.20],
        [-0.27, 0.20],
        [-0.225, -0.135],
        [-0.185, 0.135],
        0.035,
        0.485,
    );
    m.material = Brass;
    for side in [-1.0, 1.0] {
        m.limb(
            [0.0, side * 0.24, 0.50],
            [-0.02, side * 0.33, 0.60],
            0.045,
            0.004,
            6,
        );
    }
    // Crest fore and aft along the helmet.
    m.extrude_y(
        &[
            [-0.13, 0.57],
            [0.05, 0.60],
            [0.09, 0.66],
            [-0.02, 0.71],
            [-0.16, 0.70],
        ],
        -0.017,
        0.017,
    );
    // The standard, carried high behind the shoulder.
    m.material = Gunmetal;
    m.limb([-0.17, 0.12, 0.30], [-0.17, 0.12, 1.02], 0.014, 0.012, 6);
    m.material = Brass;
    m.ball([-0.17, 0.12, 1.035], [0.026, 0.026, 0.032], 8, 5);
    m.material = Livery;
    m.extrude_y(
        &[
            [-0.18, 0.76],
            [-0.18, 1.0],
            [-0.50, 0.97],
            [-0.42, 0.88],
            [-0.50, 0.79],
        ],
        0.112,
        0.128,
    );
    // Drawn blade, held clear of the body so it reads against the ground.
    m.joint = 2.0;
    m.material = Brass;
    m.box_([0.15, -0.165, 0.30], [0.19, -0.075, 0.33]);
    m.material = Energy;
    m.limb([0.17, -0.12, 0.32], [0.40, -0.13, 0.68], 0.022, 0.008, 6);
}

fn tech_weapon(m: &mut MeshBuilder) {
    trooper(m, 1.06, false);
    m.material = Gunmetal;
    m.box_([-0.19, -0.10, 0.22], [-0.09, 0.10, 0.44]);
    m.joint = 2.0;
    // Two rails with the coils glowing between them, over the near shoulder.
    for y in [-0.205, -0.115] {
        m.box_([-0.20, y - 0.016, 0.405], [0.44, y + 0.016, 0.465]);
    }
    m.box_([-0.24, -0.23, 0.385], [-0.07, -0.09, 0.485]);
    m.material = Energy;
    for x in [0.02, 0.14, 0.26, 0.38] {
        m.limb(
            [x - 0.018, -0.16, 0.435],
            [x + 0.018, -0.16, 0.435],
            0.056,
            0.056,
            10,
        );
    }
    m.ball([-0.15, 0.03, 0.47], [0.05, 0.05, 0.05], 8, 5);
}

fn paladin(m: &mut MeshBuilder) {
    trooper(m, 1.2, false);
    // Tower shield, angled so its face shows to a camera south of it.
    m.material = Brass;
    m.tapered_box(
        [0.10, -0.31],
        [0.25, -0.265],
        [0.02, -0.30],
        [0.33, -0.255],
        0.10,
        0.46,
    );
    m.tapered_box(
        [0.165, -0.31],
        [0.185, -0.265],
        [0.10, -0.31],
        [0.25, -0.265],
        0.03,
        0.10,
    );
    m.material = Livery;
    m.tapered_box(
        [0.12, -0.325],
        [0.23, -0.30],
        [0.045, -0.32],
        [0.305, -0.29],
        0.12,
        0.44,
    );
    m.material = Energy;
    m.box_([0.158, -0.338, 0.16], [0.192, -0.315, 0.40]);
    m.box_([0.10, -0.338, 0.29], [0.25, -0.315, 0.325]);
    // Swept wings and a halo: nobody else has either.
    m.material = Brass;
    for side in [-1.0, 1.0] {
        m.limb(
            [-0.12, side * 0.08, 0.36],
            [-0.30, side * 0.27, 0.66],
            0.040,
            0.008,
            6,
        );
        m.limb(
            [-0.12, side * 0.08, 0.32],
            [-0.36, side * 0.24, 0.50],
            0.032,
            0.006,
            6,
        );
    }
    // War hammer on the far shoulder.
    m.joint = 2.0;
    m.material = Gunmetal;
    m.limb([0.15, 0.13, 0.20], [0.20, 0.13, 0.62], 0.016, 0.016, 6);
    m.material = Energy;
    m.box_([0.11, 0.07, 0.60], [0.30, 0.19, 0.71]);
}

// ---------------------------------------------------------------------------
// Vanguard: vehicles
// ---------------------------------------------------------------------------

/// One caterpillar track with road wheels on the outer face.
fn track(m: &mut MeshBuilder, half: f32, y0: f32, y1: f32, h: f32) {
    m.material = Gunmetal;
    m.extrude_y(
        &[
            [-half + h * 0.55, 0.0],
            [half - h * 0.75, 0.0],
            [half, h * 0.52],
            [half - h * 0.12, h * 0.88],
            [half - h * 0.45, h],
            [-half + h * 0.35, h],
            [-half, h * 0.72],
            [-half + h * 0.06, h * 0.30],
        ],
        y0,
        y1,
    );
    m.material = Plain;
    let outer = if y0.abs() > y1.abs() { y0 } else { y1 };
    let out = outer.signum() * 0.010;
    let n = 4;
    for i in 0..n {
        let t = i as f32 / (n - 1) as f32 * 2.0 - 1.0;
        let x = t * (half - h * 0.72);
        m.limb(
            [x, outer, h * 0.43],
            [x, outer + out, h * 0.43],
            h * 0.27,
            h * 0.22,
            8,
        );
    }
}

fn tank(m: &mut MeshBuilder) {
    for (a, b) in [(-0.265, -0.155), (0.155, 0.265)] {
        track(m, 0.37, a, b, 0.155);
        m.material = Plain;
        m.box_([-0.34, a - 0.008, 0.155], [0.31, b + 0.008, 0.180]);
    }
    m.material = Skin;
    m.extrude_y(
        &[
            [-0.31, 0.07],
            [0.27, 0.07],
            [0.36, 0.13],
            [0.21, 0.235],
            [-0.29, 0.235],
            [-0.335, 0.17],
        ],
        -0.156,
        0.156,
    );
    m.material = Gunmetal;
    for y in [-0.10, 0.02] {
        m.box_([-0.29, y, 0.235], [-0.17, y + 0.08, 0.258]);
    }
    // Turret: the slab of team colour a player aims by.
    m.material = Livery;
    m.tapered_box(
        [-0.19, -0.165],
        [0.15, 0.165],
        [-0.15, -0.115],
        [0.07, 0.115],
        0.235,
        0.385,
    );
    m.material = Plain;
    m.box_([-0.265, -0.115, 0.255], [-0.17, 0.115, 0.350]);
    m.limb(
        [-0.07, 0.045, 0.38],
        [-0.07, 0.045, 0.415],
        0.055,
        0.050,
        10,
    );
    m.joint = 2.0;
    m.material = Plain;
    m.box_([0.08, -0.068, 0.255], [0.175, 0.068, 0.365]);
    m.material = Gunmetal;
    m.limb([0.16, 0.0, 0.312], [0.56, 0.0, 0.3175], 0.036, 0.030, 10);
    m.limb([0.50, 0.0, 0.317], [0.60, 0.0, 0.319], 0.052, 0.052, 10);
    m.joint = 0.0;
    m.material = Energy;
    m.box_([0.30, -0.13, 0.125], [0.352, -0.08, 0.155]);
    m.box_([0.30, 0.08, 0.125], [0.352, 0.13, 0.155]);
}

fn howitzer(m: &mut MeshBuilder) {
    for (a, b) in [(-0.235, -0.135), (0.135, 0.235)] {
        track(m, 0.31, a, b, 0.14);
    }
    m.material = Skin;
    m.box_([-0.29, -0.14, 0.07], [0.27, 0.14, 0.19]);
    // Recoil spades dug in behind.
    m.material = Gunmetal;
    for y in [-0.10, 0.10] {
        m.limb([-0.26, y, 0.13], [-0.47, y * 1.5, 0.02], 0.026, 0.024, 6);
        m.box_([-0.51, y * 1.5 - 0.05, 0.0], [-0.45, y * 1.5 + 0.05, 0.07]);
    }
    // Splinter shield, split around the gun.
    m.material = Livery;
    for (a, b) in [(-0.215, -0.065), (0.065, 0.215)] {
        m.tapered_box([-0.01, a], [0.05, b], [-0.09, a], [-0.04, b], 0.19, 0.44);
    }
    m.box_([-0.24, -0.13, 0.19], [-0.09, 0.13, 0.27]);
    // The gun: far longer and steeper than any other barrel on the field.
    m.joint = 2.0;
    m.material = Gunmetal;
    m.limb([-0.20, 0.0, 0.235], [0.07, 0.0, 0.425], 0.078, 0.066, 12);
    m.limb([0.05, 0.0, 0.410], [0.47, 0.0, 0.705], 0.046, 0.038, 12);
    m.material = Plain;
    m.limb([0.03, 0.0, 0.396], [0.10, 0.0, 0.445], 0.072, 0.072, 12);
    m.limb([0.42, 0.0, 0.670], [0.52, 0.0, 0.740], 0.064, 0.064, 12);
}

fn harvester(m: &mut MeshBuilder) {
    for (a, b) in [(-0.195, -0.105), (0.105, 0.195)] {
        track(m, 0.235, a, b, 0.12);
    }
    m.material = Plain;
    m.box_([-0.21, -0.11, 0.055], [0.19, 0.11, 0.155]);
    // Open hopper heaped with ore: this is the thing that carries gold.
    m.material = Livery;
    m.tapered_box(
        [-0.20, -0.125],
        [0.005, 0.125],
        [-0.265, -0.175],
        [0.025, 0.175],
        0.150,
        0.290,
    );
    m.material = Brass;
    m.ball([-0.12, 0.0, 0.285], [0.115, 0.130, 0.055], 9, 5);
    m.ball([-0.155, -0.05, 0.315], [0.055, 0.055, 0.045], 6, 4);
    // Glazed cab up front.
    m.material = Skin;
    m.box_([0.035, -0.115, 0.150], [0.180, 0.115, 0.235]);
    m.material = Glass;
    m.tapered_box(
        [0.045, -0.108],
        [0.172, 0.108],
        [0.050, -0.092],
        [0.140, 0.092],
        0.235,
        0.325,
    );
    m.material = Livery;
    m.box_([0.035, -0.108, 0.325], [0.155, 0.108, 0.348]);
    m.material = Energy;
    m.box_([0.128, -0.088, 0.330], [0.160, -0.045, 0.362]);
    m.box_([0.128, 0.045, 0.330], [0.160, 0.088, 0.362]);
    // Dozer bucket on two arms.
    m.joint = 4.0;
    m.material = Plain;
    for y in [-0.105, 0.105] {
        m.limb([0.12, y, 0.125], [0.29, y, 0.085], 0.022, 0.020, 6);
    }
    m.material = Gunmetal;
    m.extrude_y(
        &[
            [0.27, 0.035],
            [0.41, 0.0],
            [0.42, 0.018],
            [0.315, 0.055],
            [0.30, 0.15],
            [0.265, 0.155],
        ],
        -0.185,
        0.185,
    );
    m.material = Brass;
    for i in 0..5 {
        let y = i as f32 * 0.082 - 0.164;
        m.box_([0.40, y - 0.018, 0.0], [0.455, y + 0.018, 0.022]);
    }
}

fn scout(m: &mut MeshBuilder) {
    // Two fat wheels and a rider: a bike from any distance.
    for x in [-0.225, 0.235] {
        m.material = Gunmetal;
        m.limb([x, -0.046, 0.098], [x, 0.046, 0.098], 0.098, 0.098, 14);
        m.material = Brass;
        m.limb([x, -0.056, 0.098], [x, 0.056, 0.098], 0.042, 0.042, 8);
    }
    m.material = Plain;
    m.extrude_y(
        &[
            [-0.21, 0.13],
            [0.10, 0.09],
            [0.20, 0.17],
            [0.05, 0.215],
            [-0.15, 0.200],
        ],
        -0.042,
        0.042,
    );
    m.material = Livery;
    m.tapered_box(
        [0.05, -0.075],
        [0.31, 0.075],
        [0.09, -0.050],
        [0.20, 0.050],
        0.175,
        0.300,
    );
    m.tapered_box(
        [-0.31, -0.060],
        [-0.13, 0.060],
        [-0.37, -0.035],
        [-0.22, 0.035],
        0.190,
        0.270,
    );
    m.material = Energy;
    m.box_([0.275, -0.045, 0.175], [0.325, 0.045, 0.215]);
    // Rider crouched over the bars.
    m.material = Skin;
    m.limb([-0.09, 0.0, 0.215], [0.03, 0.0, 0.360], 0.066, 0.076, 8);
    for y in [-0.075, 0.075] {
        m.limb([0.03, y, 0.345], [0.15, y * 1.1, 0.285], 0.028, 0.022, 6);
        m.limb(
            [-0.08, y * 0.9, 0.225],
            [0.03, y * 1.2, 0.130],
            0.036,
            0.028,
            6,
        );
    }
    m.material = Livery;
    m.ball([0.075, 0.0, 0.425], [0.066, 0.058, 0.058], 10, 6);
    m.material = Glass;
    m.box_([0.110, -0.040, 0.410], [0.146, 0.040, 0.440]);
    // Whip aerial with a pennant.
    m.material = Gunmetal;
    m.limb([-0.27, 0.0, 0.25], [-0.30, 0.0, 0.62], 0.009, 0.007, 5);
    m.material = Livery;
    m.extrude_y(
        &[[-0.30, 0.52], [-0.30, 0.62], [-0.46, 0.57]],
        -0.006,
        0.006,
    );
}

// A roof marking survives the tilted camera. The side markings face both
// banks of the pass. Only the field hospital carries a rotating-beacon housing.
/// A heated triage hut. The roof cross and the truck share a livery so the
/// destination can be recognised even from above.
fn aid_station(m: &mut MeshBuilder) {
    m.material = Rock;
    m.box_([-0.52, -0.36, 0.], [0.52, 0.35, 0.07]);
    m.material = Gunmetal;
    m.box_([-0.46, -0.28, 0.07], [0.46, 0.28, 0.32]);
    m.material = Livery;
    m.tapered_box(
        [-0.51, -0.34],
        [0.51, 0.34],
        [-0.38, -0.20],
        [0.38, 0.20],
        0.32,
        0.45,
    );
    m.material = Bone;
    m.box_([-0.19, -0.055, 0.45], [0.19, 0.055, 0.47]);
    m.box_([-0.055, -0.17, 0.45], [0.055, 0.17, 0.47]);
    m.box_([-0.51, -0.35, 0.31], [0.51, -0.31, 0.35]);
    m.material = Glow;
    for x in [-0.32, -0.19, 0.19, 0.32] {
        m.box_([x - 0.044, -0.29, 0.16], [x + 0.044, -0.28, 0.26]);
    }
    m.material = Glass;
    m.box_([-0.105, -0.30, 0.07], [0.105, -0.28, 0.31]);
    m.material = Brass;
    m.box_([-0.15, -0.42, 0.28], [0.15, -0.28, 0.31]);
    m.material = Gunmetal;
    m.frustum([0.33, 0.125], 0.043, 0.043, 0.39, 0.61, 6, 0.);
    m.material = Brass;
    m.frustum([0.33, 0.125], 0.062, 0.062, 0.6, 0.64, 6, 0.);
}

fn rescue_truck(m: &mut MeshBuilder) {
    truck(m);
    m.material = Livery;
    m.box_([-0.31, -0.14, 0.36], [0.03, 0.14, 0.415]);
    m.material = Bone;
    m.box_([-0.26, -0.032, 0.415], [-0.02, 0.032, 0.423]);
    m.box_([-0.172, -0.111, 0.415], [-0.108, 0.111, 0.425]);
    for y in [-0.167, 0.167] {
        m.material = Livery;
        m.box_([-0.29, y - 0.006, 0.164], [0.01, y + 0.006, 0.36]);
        m.material = Bone;
        m.box_([-0.238, y - 0.01, 0.236], [-0.042, y + 0.01, 0.289]);
        m.box_([-0.167, y - 0.011, 0.18], [-0.113, y + 0.011, 0.345]);
    }
    m.material = Gunmetal;
    m.frustum([0.20, 0.], 0.054, 0.047, 0.36, 0.382, 8, 0.);
    m.material = Ember;
    m.frustum([0.20, 0.], 0.043, 0.032, 0.382, 0.437, 8, 0.);
}

fn alarm_bell(m: &mut MeshBuilder) {
    m.material = Rock;
    m.box_([-0.39, -0.2, 0.], [0.39, 0.2, 0.075]);
    for side in [-1., 1.] {
        m.material = Wood;
        let x = side * 0.32;
        m.box_([x - 0.04, -0.045, 0.075], [x + 0.04, 0.045, 0.78]);
        m.material = Gunmetal;
        m.box_([x - 0.05, -0.054, 0.07], [x + 0.05, 0.054, 0.18]);
    }
    m.box_([-0.425, -0.07, 0.72], [0.425, 0.07, 0.81]);
    m.frustum([0., 0.], 0.045, 0.045, 0.20, 0.73, 8, 0.);
    m.material = Brass;
    for (bottom, top, z0, z1) in [
        (0.27, 0.27, 0.265, 0.305),
        (0.27, 0.18, 0.305, 0.39),
        (0.18, 0.145, 0.39, 0.58),
        (0.145, 0.065, 0.58, 0.65),
    ] {
        m.frustum([0., 0.], bottom, top, z0, z1, 12, 0.);
    }
    m.material = Glow;
    m.frustum([0., 0.], 0.06, 0.065, 0.145, 0.225, 8, 0.);
    m.frustum([0., 0.], 0.255, 0.25, 0.31, 0.33, 12, 0.);
}

fn truck(m: &mut MeshBuilder) {
    m.material = Gunmetal;
    for x in [-0.30, -0.13, 0.25] {
        for side in [-1.0f32, 1.0] {
            m.material = Gunmetal;
            m.limb(
                [x, side * 0.105, 0.072],
                [x, side * 0.180, 0.072],
                0.072,
                0.072,
                12,
            );
            m.material = Plain;
            m.limb(
                [x, side * 0.180, 0.072],
                [x, side * 0.188, 0.072],
                0.034,
                0.030,
                8,
            );
        }
    }
    m.material = Gunmetal;
    m.box_([-0.39, -0.115, 0.075], [0.37, 0.115, 0.125]);
    m.material = Livery;
    m.box_([0.165, -0.150, 0.115], [0.375, 0.150, 0.225]);
    m.tapered_box(
        [0.135, -0.150],
        [0.300, 0.150],
        [0.135, -0.130],
        [0.255, 0.130],
        0.225,
        0.360,
    );
    m.material = Glass;
    m.tapered_box(
        [0.262, -0.120],
        [0.303, 0.120],
        [0.240, -0.105],
        [0.262, 0.105],
        0.235,
        0.340,
    );
    m.box_([0.165, -0.156, 0.240], [0.240, 0.156, 0.325]);
    m.material = Energy;
    for y in [-0.115, 0.070] {
        m.box_([0.365, y, 0.145], [0.385, y + 0.045, 0.180]);
    }
    // Pale canvas tilt: no other vehicle carries anything soft or this bright.
    m.material = Plain;
    m.box_([-0.40, -0.165, 0.120], [0.115, 0.165, 0.175]);
    let arch = |y: f32, h: f32| {
        [
            [-y, 0.175],
            [y, 0.175],
            [y, 0.175 + h * 0.60],
            [y * 0.72, 0.175 + h * 0.90],
            [0.0, 0.175 + h],
            [-y * 0.72, 0.175 + h * 0.90],
            [-y, 0.175 + h * 0.60],
        ]
    };
    m.material = Bone;
    m.extrude_x(&arch(0.155, 0.225), -0.39, 0.105);
    m.material = Livery;
    m.extrude_x(&arch(0.161, 0.233), -0.205, -0.075);
}

// ---------------------------------------------------------------------------
// Crimson Swarm: low, many-legged, and asymmetric front to back
// ---------------------------------------------------------------------------

/// A bent insect leg. The knee rides above the body, which is what says "bug".
fn insect_leg(m: &mut MeshBuilder, hip: P, reach: [f32; 2], knee_z: f32, r: f32, gait: f32) {
    m.material = Gunmetal;
    m.joint = gait;
    let knee = [hip[0] + reach[0] * 0.55, hip[1] + reach[1] * 0.60, knee_z];
    let foot = [hip[0] + reach[0], hip[1] + reach[1], 0.0];
    m.limb(hip, knee, r, r * 0.85, 6);
    m.limb([foot[0], foot[1], r * 0.4], knee, r * 0.35, r * 0.85, 6);
    m.joint = 0.0;
}

fn spawnling(m: &mut MeshBuilder) {
    for side in [-1.0, 1.0] {
        for (i, x) in [-0.09, 0.0, 0.09].into_iter().enumerate() {
            let gait = if i % 2 == 0 { side } else { -side };
            insect_leg(
                m,
                [x, side * 0.06, 0.13],
                [x * 1.3, side * 0.22],
                0.245,
                0.021,
                gait,
            );
        }
    }
    m.material = Plain;
    m.ball([-0.17, 0.0, 0.165], [0.150, 0.105, 0.100], 10, 7);
    m.material = Skin;
    m.ball([0.02, 0.0, 0.165], [0.110, 0.095, 0.080], 10, 7);
    m.material = Plain;
    m.ball([0.165, 0.0, 0.150], [0.085, 0.080, 0.062], 10, 6);
    // Glossy team-coloured back plates.
    m.material = Livery;
    m.ball([-0.175, 0.0, 0.200], [0.118, 0.074, 0.085], 10, 6);
    m.ball([0.005, 0.0, 0.195], [0.078, 0.066, 0.068], 9, 6);
    // Scythes, curving forward and in.
    m.material = Bone;
    for side in [-1.0, 1.0] {
        m.limb(
            [0.12, side * 0.075, 0.170],
            [0.235, side * 0.175, 0.255],
            0.024,
            0.026,
            6,
        );
        m.limb(
            [0.235, side * 0.175, 0.255],
            [0.385, side * 0.095, 0.105],
            0.026,
            0.003,
            6,
        );
        m.limb(
            [-0.20, side * 0.03, 0.25],
            [-0.27, side * 0.05, 0.345],
            0.022,
            0.002,
            5,
        );
    }
    m.material = Energy;
    for side in [-1.0, 1.0] {
        m.ball([0.215, side * 0.040, 0.182], [0.024, 0.020, 0.020], 6, 4);
    }
}

fn mite(m: &mut MeshBuilder) {
    for side in [-1.0, 1.0] {
        for x in [-0.07, 0.05] {
            insect_leg(
                m,
                [x, side * 0.05, 0.07],
                [x * 0.8, side * 0.125],
                0.125,
                0.018,
                side,
            );
        }
    }
    m.material = Livery;
    m.ball([-0.015, 0.0, 0.115], [0.125, 0.115, 0.095], 10, 7);
    // A burr of spines in every direction.
    m.material = Bone;
    for (x, y, z) in [
        (-0.16, 0.0, 0.10),
        (-0.10, -0.10, 0.12),
        (-0.10, 0.10, 0.12),
        (0.05, -0.12, 0.10),
        (0.05, 0.12, 0.10),
        (-0.02, 0.0, 0.17),
    ] {
        let c = [-0.015 + x * 0.5, y * 0.5, 0.115 + z * 0.35];
        m.limb(
            c,
            [-0.015 + x * 1.35, y * 1.55, 0.115 + z * 1.0],
            0.026,
            0.002,
            5,
        );
    }
    m.material = Energy;
    m.ball([0.095, 0.0, 0.125], [0.036, 0.046, 0.040], 8, 5);
}

fn broodling(m: &mut MeshBuilder) {
    for side in [-1.0, 1.0] {
        for (i, x) in [-0.02, 0.12].into_iter().enumerate() {
            let gait = if i % 2 == 0 { side } else { -side };
            insect_leg(
                m,
                [x, side * 0.05, 0.12],
                [x * 0.9, side * 0.19],
                0.215,
                0.022,
                gait,
            );
        }
    }
    m.material = Skin;
    m.ball([0.08, 0.0, 0.145], [0.115, 0.090, 0.080], 10, 7);
    m.material = Plain;
    m.ball([0.215, 0.0, 0.130], [0.070, 0.066, 0.055], 9, 6);
    // A swollen brood sac, lit from inside, carried high over the back.
    m.material = Livery;
    m.ball([-0.13, 0.0, 0.275], [0.195, 0.170, 0.170], 12, 8);
    m.material = Energy;
    for (x, y, z, r) in [
        (-0.10, -0.135, 0.330, 0.052),
        (-0.22, -0.105, 0.285, 0.044),
        (-0.02, -0.110, 0.260, 0.036),
        (-0.15, 0.02, 0.425, 0.050),
        (-0.12, 0.130, 0.330, 0.048),
        (-0.27, 0.03, 0.340, 0.040),
    ] {
        m.ball([x, y, z], [r, r, r], 7, 5);
    }
    m.material = Bone;
    for side in [-1.0, 1.0] {
        m.limb(
            [0.24, side * 0.045, 0.125],
            [0.335, side * 0.020, 0.070],
            0.020,
            0.003,
            5,
        );
    }
}

fn ravager(m: &mut MeshBuilder) {
    // Four pillar legs under a mountain of shoulder.
    for side in [-1.0f32, 1.0] {
        for (x, r) in [(-0.21, 0.052), (0.13, 0.066)] {
            m.joint = side * if x > 0.0 { 1.0 } else { -1.0 };
            m.material = Gunmetal;
            m.limb(
                [x + 0.02, side * 0.185, 0.0],
                [x, side * 0.155, 0.23],
                r * 0.85,
                r * 1.15,
                8,
            );
            m.material = Bone;
            m.box_(
                [x + 0.04, side * 0.185 - 0.045, 0.0],
                [x + 0.105, side * 0.185 + 0.045, 0.034],
            );
        }
    }
    m.joint = 0.0;
    m.material = Plain;
    m.ball([-0.17, 0.0, 0.255], [0.215, 0.170, 0.140], 12, 8);
    m.material = Skin;
    m.ball([0.10, 0.0, 0.285], [0.205, 0.205, 0.165], 12, 8);
    m.material = Livery;
    m.ball([0.075, 0.0, 0.345], [0.165, 0.170, 0.150], 12, 7);
    m.ball([-0.185, 0.0, 0.310], [0.140, 0.120, 0.120], 10, 6);
    m.material = Plain;
    m.ball([0.315, 0.0, 0.215], [0.115, 0.110, 0.095], 10, 7);
    // Great tusks sweeping out and forward.
    m.material = Bone;
    for side in [-1.0, 1.0] {
        m.limb(
            [0.33, side * 0.090, 0.225],
            [0.440, side * 0.215, 0.235],
            0.044,
            0.038,
            8,
        );
        m.limb(
            [0.440, side * 0.215, 0.235],
            [0.600, side * 0.130, 0.390],
            0.038,
            0.004,
            8,
        );
    }
    for (x, z, h) in [
        (0.12, 0.48, 0.15),
        (0.0, 0.47, 0.16),
        (-0.13, 0.41, 0.14),
        (-0.25, 0.36, 0.11),
    ] {
        m.limb([x, 0.0, z - 0.03], [x - 0.08, 0.0, z + h], 0.042, 0.003, 6);
    }
    m.material = Energy;
    for side in [-1.0, 1.0] {
        m.ball([0.390, side * 0.056, 0.255], [0.026, 0.022, 0.022], 6, 4);
    }
}

// ---------------------------------------------------------------------------
// Obsidian Order: upright, faceted, and not quite touching the ground
// ---------------------------------------------------------------------------

/// A double-pointed crystal standing on its tip.
fn shard(m: &mut MeshBuilder, c: P, r: f32, down: f32, up: f32, sides: usize, rot: f32) {
    m.frustum([c[0], c[1]], r * 0.10, r, c[2] - down, c[2], sides, rot);
    m.frustum([c[0], c[1]], r, r * 0.06, c[2], c[2] + up, sides, rot);
}

fn sentinel(m: &mut MeshBuilder) {
    m.material = Skin;
    shard(m, [0.0, 0.0, 0.33], 0.135, 0.27, 0.20, 6, 0.26);
    m.material = Livery;
    for side in [-1.0, 1.0] {
        shard(m, [-0.02, side * 0.185, 0.39], 0.068, 0.17, 0.16, 5, 0.3);
    }
    shard(m, [0.02, 0.0, 0.625], 0.074, 0.075, 0.125, 6, 0.26);
    m.material = Energy;
    m.box_([0.075, -0.040, 0.605], [0.105, 0.040, 0.640]);
    m.ball([0.115, 0.0, 0.355], [0.048, 0.048, 0.048], 6, 4);
    // Levelled lance.
    m.joint = 2.0;
    m.material = Gunmetal;
    m.limb(
        [-0.12, -0.195, 0.285],
        [0.28, -0.195, 0.300],
        0.019,
        0.019,
        6,
    );
    m.material = Energy;
    m.limb(
        [0.26, -0.195, 0.299],
        [0.50, -0.195, 0.308],
        0.042,
        0.003,
        4,
    );
}

fn warden(m: &mut MeshBuilder) {
    m.material = Skin;
    shard(m, [-0.02, 0.0, 0.36], 0.170, 0.30, 0.21, 6, 0.26);
    m.material = Livery;
    shard(m, [0.0, 0.0, 0.660], 0.070, 0.065, 0.115, 6, 0.26);
    // Two slab shields taller than most soldiers, the near one face-on.
    for side in [-1.0f32, 1.0] {
        let (a, b) = (side * 0.285, side * 0.325);
        let (y0, y1) = (a.min(b), a.max(b));
        m.material = Livery;
        m.tapered_box([0.02, y0], [0.12, y1], [-0.12, y0], [0.26, y1], 0.03, 0.25);
        m.tapered_box([-0.12, y0], [0.26, y1], [-0.02, y0], [0.16, y1], 0.25, 0.58);
        m.material = Energy;
        let (g0, g1) = (y0 - 0.010, y1 + 0.010);
        m.tapered_box([0.055, g0], [0.085, g1], [0.03, g0], [0.11, g1], 0.13, 0.28);
        m.tapered_box([0.03, g0], [0.11, g1], [0.060, g0], [0.080, g1], 0.28, 0.46);
    }
    m.ball([0.145, 0.0, 0.40], [0.055, 0.055, 0.055], 6, 4);
}

fn colossus(m: &mut MeshBuilder) {
    // Three stilts, jointed well above the hull.
    for (i, a) in [0.55f32, 2.65, 4.45].into_iter().enumerate() {
        let (c, s) = (a.cos(), a.sin());
        m.joint = if i == 1 { -1.0 } else { 1.0 };
        m.material = Gunmetal;
        m.limb(
            [c * 0.09, s * 0.09, 0.47],
            [c * 0.27, s * 0.27, 0.60],
            0.046,
            0.042,
            6,
        );
        m.limb(
            [c * 0.40, s * 0.40, 0.0],
            [c * 0.27, s * 0.27, 0.60],
            0.022,
            0.044,
            6,
        );
        m.material = Livery;
        m.ball([c * 0.27, s * 0.27, 0.60], [0.062, 0.062, 0.062], 6, 4);
    }
    m.joint = 0.0;
    m.material = Skin;
    shard(m, [0.0, 0.0, 0.53], 0.215, 0.20, 0.15, 8, 0.2);
    m.material = Livery;
    for (x, y, h) in [
        (-0.02, 0.0, 0.33),
        (-0.12, 0.09, 0.22),
        (-0.12, -0.09, 0.22),
    ] {
        shard(m, [x, y, 0.66], 0.066, 0.06, h, 5, 0.3);
    }
    m.material = Energy;
    m.ball([0.185, 0.0, 0.535], [0.075, 0.085, 0.070], 8, 6);
    m.joint = 2.0;
    for y in [-0.17, 0.17] {
        m.material = Gunmetal;
        m.limb([0.05, y, 0.500], [0.32, y, 0.480], 0.036, 0.032, 6);
        m.material = Energy;
        m.limb([0.30, y, 0.481], [0.50, y, 0.465], 0.046, 0.004, 5);
    }
}

// ---------------------------------------------------------------------------
// Vanguard: buildings
// ---------------------------------------------------------------------------

/// A lit doorway in a dark frame, on the south wall at `y`.
fn door(m: &mut MeshBuilder, x: f32, y: f32, z: f32, w: f32, h: f32) {
    m.material = Gunmetal;
    m.box_(
        [x - w * 0.5 - 0.018, y - 0.022, z],
        [x + w * 0.5 + 0.018, y + 0.02, z + h + 0.018],
    );
    m.material = Glass;
    m.box_([x - w * 0.5, y - 0.028, z], [x + w * 0.5, y, z + h]);
    m.material = Energy;
    m.box_(
        [x - w * 0.5, y - 0.032, z + h - 0.016],
        [x + w * 0.5, y, z + h],
    );
}

/// A row of lit windows along the south wall at `y`.
fn windows(m: &mut MeshBuilder, x0: f32, x1: f32, y: f32, z: f32, h: f32, n: usize) {
    let step = (x1 - x0) / n as f32;
    m.material = Glow;
    for i in 0..n {
        let x = x0 + step * i as f32;
        m.box_(
            [x + step * 0.16, y - 0.008, z],
            [x + step * 0.84, y + 0.01, z + h],
        );
    }
}

fn headquarters(m: &mut MeshBuilder) {
    m.material = Gunmetal;
    m.tapered_box(
        [-0.56, -0.43],
        [0.56, 0.43],
        [-0.53, -0.40],
        [0.53, 0.40],
        0.0,
        0.055,
    );
    // Two lower wings with bright roofs around a taller hall.
    for side in [-1.0f32, 1.0] {
        let (a, b) = (side * 0.20, side * 0.49);
        let (x0, x1) = (a.min(b), a.max(b));
        m.material = Skin;
        m.box_([x0, -0.23, 0.055], [x1, 0.31, 0.275]);
        m.material = Livery;
        m.tapered_box(
            [x0 - 0.02, -0.255],
            [x1 + 0.02, 0.335],
            [x0 + 0.05, -0.15],
            [x1 - 0.05, 0.23],
            0.275,
            0.345,
        );
        windows(m, x0 + 0.02, x1 - 0.02, -0.23, 0.165, 0.045, 4);
        m.material = Gunmetal;
        m.box_(
            [side * 0.345 - 0.055, -0.02, 0.335],
            [side * 0.345 + 0.055, 0.09, 0.385],
        );
    }
    m.material = Plain;
    m.tapered_box(
        [-0.225, -0.31],
        [0.225, 0.30],
        [-0.195, -0.25],
        [0.195, 0.27],
        0.055,
        0.42,
    );
    m.material = Livery;
    m.box_([-0.215, -0.272, 0.42], [0.215, 0.29, 0.455]);
    door(m, 0.0, -0.312, 0.055, 0.19, 0.155);
    m.material = Livery;
    m.box_([-0.15, -0.350, 0.245], [0.15, -0.275, 0.285]);
    // Command tower with a glazed bridge: the tallest thing the player owns.
    m.material = Plain;
    m.tapered_box(
        [-0.125, -0.08],
        [0.125, 0.20],
        [-0.100, -0.05],
        [0.100, 0.17],
        0.455,
        0.67,
    );
    m.material = Glass;
    m.tapered_box(
        [-0.145, -0.115],
        [0.145, 0.215],
        [-0.165, -0.135],
        [0.165, 0.235],
        0.67,
        0.75,
    );
    m.material = Glow;
    m.box_([-0.140, -0.132, 0.695], [0.140, -0.115, 0.722]);
    m.material = Livery;
    m.tapered_box(
        [-0.180, -0.150],
        [0.180, 0.250],
        [-0.110, -0.080],
        [0.110, 0.180],
        0.75,
        0.805,
    );
    m.material = Gunmetal;
    m.limb([0.06, 0.05, 0.80], [0.06, 0.05, 1.08], 0.013, 0.007, 6);
    m.material = Energy;
    m.ball([0.06, 0.05, 1.085], [0.022, 0.022, 0.022], 7, 5);
    // Uplink dish on the west wing.
    m.material = Gunmetal;
    m.limb([-0.345, 0.17, 0.34], [-0.345, 0.17, 0.47], 0.024, 0.020, 8);
    m.material = Bone;
    m.limb(
        [-0.345, 0.150, 0.480],
        [-0.375, 0.080, 0.545],
        0.030,
        0.125,
        14,
    );
    m.material = Energy;
    m.limb(
        [-0.375, 0.080, 0.545],
        [-0.390, 0.045, 0.578],
        0.012,
        0.010,
        6,
    );
    // Marked apron in front of the door.
    m.material = Plain;
    m.box_([-0.17, -0.40, 0.055], [0.17, -0.33, 0.064]);
    m.material = Energy;
    for x in [-0.47, 0.47] {
        m.box_([x - 0.018, -0.375, 0.055], [x + 0.018, -0.339, 0.105]);
    }
}

fn barracks(m: &mut MeshBuilder) {
    m.material = Gunmetal;
    m.tapered_box(
        [-0.50, -0.40],
        [0.50, 0.37],
        [-0.47, -0.37],
        [0.47, 0.35],
        0.0,
        0.045,
    );
    // Twin barrel-vaulted sheds, gable ends to the camera.
    let vault = |cx: f32, r: f32, h: f32| {
        [
            [cx - r, 0.045],
            [cx + r, 0.045],
            [cx + r, 0.045 + h * 0.52],
            [cx + r * 0.80, 0.045 + h * 0.80],
            [cx + r * 0.42, 0.045 + h * 0.96],
            [cx, 0.045 + h],
            [cx - r * 0.42, 0.045 + h * 0.96],
            [cx - r * 0.80, 0.045 + h * 0.80],
            [cx - r, 0.045 + h * 0.52],
        ]
    };
    for cx in [-0.225, 0.225] {
        m.material = Plain;
        m.extrude_y(&vault(cx, 0.195, 0.345), -0.255, 0.31);
        m.material = Livery;
        for (a, b) in [(-0.275, -0.190), (-0.02, 0.075), (0.235, 0.325)] {
            m.extrude_y(&vault(cx, 0.207, 0.362), a, b);
        }
        door(m, cx, -0.277, 0.045, 0.22, 0.175);
        m.material = Glow;
        m.box_([cx - 0.055, -0.285, 0.285], [cx + 0.055, -0.27, 0.320]);
    }
    // Watch post and a drill yard with kit laid out.
    m.material = Skin;
    m.box_([-0.055, -0.10, 0.045], [0.055, 0.20, 0.44]);
    m.material = Livery;
    m.tapered_box(
        [-0.085, -0.13],
        [0.085, 0.23],
        [-0.045, -0.06],
        [0.045, 0.16],
        0.44,
        0.50,
    );
    m.material = Gunmetal;
    m.limb([0.0, 0.05, 0.49], [0.0, 0.05, 0.70], 0.011, 0.008, 6);
    m.material = Livery;
    m.extrude_y(
        &[[0.01, 0.58], [0.19, 0.61], [0.19, 0.69], [0.01, 0.70]],
        0.044,
        0.056,
    );
    m.material = Wood;
    for x in [-0.44, -0.37, 0.39] {
        m.box_([x - 0.028, -0.355, 0.045], [x + 0.028, -0.30, 0.10]);
    }
}

fn refinery(m: &mut MeshBuilder) {
    m.material = Gunmetal;
    m.tapered_box(
        [-0.53, -0.38],
        [0.53, 0.38],
        [-0.50, -0.35],
        [0.50, 0.35],
        0.0,
        0.045,
    );
    // Two fat tanks.
    for (x, y, r, h) in [(-0.315, 0.10, 0.175, 0.40), (-0.055, 0.17, 0.140, 0.50)] {
        m.material = Bone;
        m.limb([x, y, 0.045], [x, y, h], r, r, 18);
        m.ball([x, y, h], [r, r, 0.065], 18, 6);
        m.material = Livery;
        m.limb(
            [x, y, h * 0.55],
            [x, y, h * 0.55 + 0.075],
            r * 1.035,
            r * 1.035,
            18,
        );
        m.material = Gunmetal;
        m.limb([x, y, h + 0.05], [x, y, h + 0.095], 0.032, 0.032, 8);
    }
    // Smelter with a hot mouth and a stack.
    m.material = Skin;
    m.box_([0.14, -0.10, 0.045], [0.45, 0.29, 0.30]);
    m.material = Livery;
    m.tapered_box(
        [0.12, -0.12],
        [0.47, 0.31],
        [0.18, -0.03],
        [0.41, 0.22],
        0.30,
        0.375,
    );
    m.material = Gunmetal;
    m.box_([0.195, -0.125, 0.045], [0.395, -0.09, 0.215]);
    m.material = Ember;
    m.box_([0.220, -0.134, 0.060], [0.370, -0.10, 0.180]);
    m.material = Gunmetal;
    m.limb([0.365, 0.17, 0.33], [0.365, 0.17, 0.71], 0.062, 0.046, 10);
    m.material = Livery;
    m.limb([0.365, 0.17, 0.60], [0.365, 0.17, 0.655], 0.058, 0.055, 10);
    m.material = Ember;
    m.limb([0.365, 0.17, 0.705], [0.365, 0.17, 0.715], 0.036, 0.036, 8);
    // Pipework tying it together, and ore on the receiving pad.
    m.material = Brass;
    m.limb([-0.315, -0.10, 0.16], [0.16, -0.045, 0.16], 0.024, 0.024, 8);
    m.limb([-0.055, 0.05, 0.40], [0.20, 0.05, 0.345], 0.022, 0.022, 8);
    m.material = Plain;
    m.tapered_box(
        [-0.30, -0.335],
        [0.06, -0.135],
        [-0.27, -0.31],
        [0.03, -0.16],
        0.045,
        0.075,
    );
    m.material = Brass;
    for (x, y, r) in [
        (-0.17, -0.235, 0.075),
        (-0.07, -0.225, 0.055),
        (-0.115, -0.27, 0.05),
    ] {
        m.ball([x, y, 0.080], [r, r * 0.8, r * 0.75], 7, 5);
    }
}

fn depot(m: &mut MeshBuilder) {
    m.material = Gunmetal;
    m.tapered_box(
        [-0.43, -0.34],
        [0.43, 0.34],
        [-0.41, -0.32],
        [0.41, 0.32],
        0.0,
        0.035,
    );
    // Shipping containers, stacked and offset.
    let mut crate_ = |x0: f32, y0: f32, z0: f32, w: f32, d: f32, h: f32, livery: bool| {
        m.material = if livery { Livery } else { Bone };
        m.box_([x0, y0, z0], [x0 + w, y0 + d, z0 + h]);
        m.material = Gunmetal;
        for i in 0..4 {
            let x = x0 + w * (0.02 + i as f32 * 0.3133);
            m.box_([x, y0 - 0.008, z0], [x + w * 0.02, y0 + 0.004, z0 + h]);
        }
    };
    crate_(-0.36, 0.05, 0.035, 0.42, 0.20, 0.17, true);
    crate_(-0.31, 0.06, 0.205, 0.38, 0.18, 0.16, false);
    crate_(-0.34, -0.22, 0.035, 0.36, 0.19, 0.165, false);
    crate_(0.11, 0.02, 0.035, 0.26, 0.24, 0.26, true);
    m.material = Wood;
    for (x, y, z) in [
        (0.12, -0.24, 0.035),
        (0.24, -0.25, 0.035),
        (0.18, -0.235, 0.135),
    ] {
        m.box_([x - 0.052, y - 0.045, z], [x + 0.052, y + 0.055, z + 0.10]);
    }
    // Loading gantry.
    m.material = Brass;
    for x in [-0.38, 0.39] {
        m.box_([x - 0.018, -0.03, 0.035], [x + 0.018, 0.02, 0.50]);
    }
    m.box_([-0.40, -0.035, 0.475], [0.41, 0.025, 0.520]);
    m.material = Gunmetal;
    m.box_([-0.03, -0.055, 0.425], [0.07, 0.045, 0.485]);
    m.limb([0.02, -0.005, 0.37], [0.02, -0.005, 0.43], 0.007, 0.007, 5);
}

fn tower(m: &mut MeshBuilder) {
    m.material = Gunmetal;
    m.frustum([0.0, 0.0], 0.29, 0.25, 0.0, 0.07, 8, 0.39);
    m.material = Plain;
    m.frustum([0.0, 0.0], 0.205, 0.125, 0.07, 0.62, 8, 0.39);
    m.material = Livery;
    m.frustum([0.0, 0.0], 0.172, 0.160, 0.28, 0.36, 8, 0.39);
    door(m, 0.0, -0.188, 0.07, 0.085, 0.13);
    m.material = Gunmetal;
    m.frustum([0.0, 0.0], 0.150, 0.215, 0.62, 0.69, 8, 0.39);
    // Gun house, angled out over the ground it covers.
    m.material = Livery;
    m.tapered_box(
        [-0.19, -0.165],
        [0.15, 0.165],
        [-0.13, -0.115],
        [0.09, 0.115],
        0.69,
        0.89,
    );
    m.material = Skin;
    m.box_([0.10, -0.125, 0.715], [0.20, 0.125, 0.845]);
    m.material = Gunmetal;
    for y in [-0.072, 0.072] {
        m.limb([0.17, y, 0.785], [0.47, y, 0.745], 0.034, 0.028, 8);
        m.limb([0.43, y, 0.750], [0.50, y, 0.741], 0.042, 0.042, 8);
    }
    m.material = Energy;
    m.ball([-0.02, 0.0, 0.905], [0.055, 0.055, 0.050], 10, 6);
    m.material = Gunmetal;
    m.limb([-0.11, 0.07, 0.87], [-0.11, 0.07, 1.08], 0.010, 0.006, 5);
}

/// Research annexes and anything without a model of its own.
fn workshop(m: &mut MeshBuilder) {
    m.material = Gunmetal;
    m.tapered_box(
        [-0.42, -0.33],
        [0.42, 0.33],
        [-0.40, -0.31],
        [0.40, 0.31],
        0.0,
        0.04,
    );
    m.material = Skin;
    m.box_([-0.34, -0.19, 0.04], [0.20, 0.27, 0.28]);
    // Saw-tooth roof: the universal sign for a workshop.
    for i in 0..3 {
        let x = -0.36 + i as f32 * 0.195;
        m.material = Livery;
        m.extrude_y(
            &[[x, 0.28], [x + 0.195, 0.28], [x + 0.195, 0.405]],
            -0.21,
            0.29,
        );
        m.material = Glow;
        m.box_([x + 0.192, -0.17, 0.30], [x + 0.200, 0.25, 0.385]);
    }
    door(m, -0.07, -0.192, 0.04, 0.17, 0.15);
    m.material = Plain;
    m.limb([0.30, 0.08, 0.04], [0.30, 0.08, 0.36], 0.095, 0.095, 12);
    m.material = Energy;
    m.limb([0.30, 0.08, 0.36], [0.30, 0.08, 0.41], 0.070, 0.055, 12);
}

fn foundry(m: &mut MeshBuilder) {
    m.material = Gunmetal;
    m.tapered_box(
        [-0.54, -0.40],
        [0.54, 0.40],
        [-0.51, -0.37],
        [0.51, 0.37],
        0.0,
        0.045,
    );
    // One long assembly hall with a vehicle-sized door and a tank on the ramp.
    m.material = Skin;
    m.box_([-0.46, -0.13, 0.045], [0.28, 0.32, 0.37]);
    m.material = Livery;
    m.extrude_x(
        &[[-0.155, 0.37], [0.345, 0.37], [0.21, 0.50], [-0.02, 0.50]],
        -0.48,
        0.30,
    );
    m.material = Gunmetal;
    for x in [-0.36, -0.10, 0.16] {
        m.box_([x - 0.05, 0.02, 0.49], [x + 0.05, 0.17, 0.545]);
    }
    m.box_([-0.33, -0.155, 0.045], [0.09, -0.12, 0.31]);
    m.material = Ember;
    m.box_([-0.295, -0.163, 0.045], [0.055, -0.13, 0.275]);
    m.material = Gunmetal;
    for x in [-0.19, -0.07] {
        m.box_([x - 0.012, -0.170, 0.045], [x + 0.012, -0.13, 0.275]);
    }
    // Twin stacks and a crane arm.
    for y in [0.02, 0.22] {
        m.material = Gunmetal;
        m.limb([0.41, y, 0.045], [0.41, y, 0.74], 0.070, 0.050, 10);
        m.material = Livery;
        m.limb([0.41, y, 0.60], [0.41, y, 0.67], 0.062, 0.058, 10);
        m.material = Ember;
        m.limb([0.41, y, 0.735], [0.41, y, 0.745], 0.040, 0.040, 8);
    }
    m.material = Brass;
    m.box_([0.33, -0.31, 0.045], [0.385, -0.255, 0.50]);
    m.limb([0.36, -0.28, 0.49], [-0.02, -0.29, 0.56], 0.026, 0.018, 6);
    m.material = Gunmetal;
    m.limb([0.0, -0.29, 0.40], [0.0, -0.29, 0.56], 0.007, 0.007, 5);
    m.material = Plain;
    m.box_([-0.07, -0.33, 0.33], [0.07, -0.25, 0.40]);
}

fn lab(m: &mut MeshBuilder) {
    m.material = Gunmetal;
    m.frustum([0.0, 0.0], 0.48, 0.45, 0.0, 0.05, 12, 0.0);
    m.material = Skin;
    m.frustum([0.0, 0.0], 0.38, 0.35, 0.05, 0.20, 12, 0.26);
    m.material = Livery;
    m.frustum([0.0, 0.0], 0.38, 0.33, 0.20, 0.245, 12, 0.26);
    // A glowing dome under a cage of ribs.
    m.material = Energy;
    m.ball([0.0, 0.0, 0.245], [0.255, 0.255, 0.255], 16, 10);
    m.material = Plain;
    for i in 0..3 {
        let a = i as f32 * std::f32::consts::PI / 3.0 + 0.5;
        let (c, s) = (a.cos(), a.sin());
        for k in 0..8 {
            let t0 = std::f32::consts::PI * k as f32 / 8.0;
            let t1 = std::f32::consts::PI * (k + 1) as f32 / 8.0;
            let at = |t: f32| {
                [
                    c * t.cos() * 0.275,
                    s * t.cos() * 0.275,
                    0.245 + t.sin() * 0.275,
                ]
            };
            m.limb(at(t0), at(t1), 0.018, 0.018, 6);
        }
    }
    m.material = Gunmetal;
    m.limb([0.0, 0.0, 0.51], [0.0, 0.0, 0.74], 0.022, 0.012, 8);
    m.material = Energy;
    m.ball([0.0, 0.0, 0.76], [0.042, 0.042, 0.042], 8, 6);
    door(m, 0.0, -0.355, 0.05, 0.12, 0.12);
}

// ---------------------------------------------------------------------------
// Enemy buildings, resources
// ---------------------------------------------------------------------------

fn hive(m: &mut MeshBuilder) {
    m.material = Rock;
    m.frustum([0.0, 0.0], 0.54, 0.44, 0.0, 0.08, 14, 0.1);
    // A heaped mound with a burning maw.
    m.material = Plain;
    m.ball([0.0, 0.05, 0.10], [0.42, 0.36, 0.34], 16, 9);
    m.material = Skin;
    m.ball([0.02, 0.08, 0.32], [0.27, 0.24, 0.25], 14, 8);
    m.material = Livery;
    m.ball([0.03, 0.10, 0.50], [0.165, 0.15, 0.155], 12, 7);
    m.material = Energy;
    m.ball([0.03, 0.08, 0.625], [0.085, 0.080, 0.050], 10, 5);
    m.material = Gunmetal;
    m.ball([0.0, -0.265, 0.115], [0.15, 0.085, 0.125], 12, 7);
    m.material = Energy;
    m.ball([0.0, -0.305, 0.105], [0.105, 0.065, 0.085], 10, 6);
    // Ribs closing over it.
    m.material = Bone;
    for i in 0..9 {
        let a = -std::f32::consts::FRAC_PI_2 + (i as f32 + 0.5) / 9.0 * std::f32::consts::TAU;
        let (c, s) = (a.cos(), a.sin());
        let knee = [c * 0.49, s * 0.43 + 0.03, 0.30];
        m.limb([c * 0.46, s * 0.41 + 0.03, 0.04], knee, 0.042, 0.034, 6);
        m.limb(knee, [c * 0.31, s * 0.27 + 0.05, 0.56], 0.034, 0.003, 6);
    }
    m.material = Livery;
    for (x, y, r) in [
        (-0.35, -0.23, 0.085),
        (0.34, -0.22, 0.095),
        (0.43, 0.05, 0.07),
        (-0.44, 0.02, 0.065),
    ] {
        m.ball([x, y, 0.10], [r, r, r * 1.15], 9, 6);
    }
}

fn monolith(m: &mut MeshBuilder) {
    m.material = Gunmetal;
    m.frustum([0.0, 0.0], 0.44, 0.41, 0.0, 0.07, 4, 0.785);
    m.material = Skin;
    m.frustum([0.0, 0.0], 0.34, 0.30, 0.07, 0.17, 4, 0.785);
    m.material = Gunmetal;
    m.frustum([0.0, 0.0], 0.22, 0.14, 0.17, 0.24, 4, 0.785);
    // The obelisk hangs clear of its own plinth.
    m.material = Skin;
    m.frustum([0.0, 0.0], 0.05, 0.165, 0.29, 0.46, 4, 0.785);
    m.frustum([0.0, 0.0], 0.165, 0.100, 0.46, 0.98, 4, 0.785);
    m.material = Livery;
    m.frustum([0.0, 0.0], 0.100, 0.004, 0.98, 1.16, 4, 0.785);
    m.material = Energy;
    m.tapered_box(
        [-0.030, -0.124],
        [0.030, -0.09],
        [-0.018, -0.082],
        [0.018, -0.05],
        0.49,
        0.94,
    );
    m.ball([0.0, 0.0, 0.265], [0.075, 0.075, 0.035], 8, 5);
    m.material = Livery;
    for i in 0..4 {
        let a = i as f32 * std::f32::consts::FRAC_PI_2 + 0.785;
        shard(
            m,
            [a.cos() * 0.33, a.sin() * 0.33, 0.35],
            0.060,
            0.13,
            0.20,
            4,
            0.3,
        );
    }
}

fn gold_mine(m: &mut MeshBuilder) {
    // Rock cut open around a seam of gold, with a timbered adit.
    m.material = Rock;
    m.frustum([0.0, 0.05], 0.47, 0.30, 0.0, 0.17, 9, 0.2);
    m.frustum([-0.13, 0.11], 0.30, 0.15, 0.12, 0.35, 7, 0.6);
    m.frustum([0.18, 0.14], 0.23, 0.10, 0.10, 0.27, 6, 0.1);
    m.material = Brass;
    let spire = |m: &mut MeshBuilder, a: P, b: P, r: f32| m.limb_faceted(a, b, r, r * 0.12, 5);
    spire(m, [-0.10, 0.08, 0.26], [-0.17, 0.07, 0.60], 0.095);
    spire(m, [0.02, 0.05, 0.20], [0.09, 0.02, 0.48], 0.082);
    spire(m, [-0.24, 0.03, 0.18], [-0.40, -0.03, 0.42], 0.074);
    spire(m, [0.21, 0.08, 0.18], [0.36, 0.04, 0.40], 0.078);
    spire(m, [0.33, -0.08, 0.05], [0.46, -0.16, 0.22], 0.058);
    spire(m, [-0.35, -0.14, 0.04], [-0.46, -0.22, 0.19], 0.052);
    m.material = Glass;
    m.box_([-0.085, -0.375, 0.0], [0.085, -0.20, 0.155]);
    m.material = Wood;
    for x in [-0.10, 0.10] {
        m.box_([x - 0.022, -0.395, 0.0], [x + 0.022, -0.345, 0.18]);
    }
    m.box_([-0.145, -0.40, 0.165], [0.145, -0.335, 0.205]);
    m.material = Brass;
    for (x, y, r) in [
        (0.20, -0.33, 0.045),
        (0.27, -0.28, 0.034),
        (-0.21, -0.32, 0.038),
    ] {
        m.ball([x, y, r * 0.6], [r, r, r * 0.8], 6, 4);
    }
}

fn aether_rift(m: &mut MeshBuilder) {
    m.material = Rock;
    m.frustum([0.0, 0.0], 0.36, 0.24, 0.0, 0.09, 9, 0.3);
    m.material = Energy;
    m.frustum([0.0, 0.0], 0.20, 0.17, 0.09, 0.105, 9, 0.3);
    // A cold fan of crystal, tallest in the middle.
    for (a, b, r) in [
        ([0.0, 0.03, 0.06], [0.03, 0.05, 0.86], 0.095),
        ([-0.11, 0.0, 0.05], [-0.25, 0.02, 0.60], 0.074),
        ([0.12, 0.0, 0.05], [0.27, -0.02, 0.54], 0.070),
        ([0.03, -0.11, 0.05], [0.09, -0.22, 0.37], 0.058),
        ([-0.08, -0.12, 0.05], [-0.17, -0.24, 0.29], 0.048),
    ] {
        let mid = [
            a[0] + (b[0] - a[0]) * 0.72,
            a[1] + (b[1] - a[1]) * 0.72,
            a[2] + (b[2] - a[2]) * 0.72,
        ];
        m.material = Energy;
        m.limb_faceted(a, mid, r * 0.8, r, 5);
        m.limb_faceted(mid, b, r, 0.002, 5);
    }
}

// ---------------------------------------------------------------------------
// Scenery
// ---------------------------------------------------------------------------

// Keep the original footprint, height, materials and wind joints. A simplified
// crown replaces small clumps. Riflemen keep all moving parts with fewer facets.
pub(crate) fn compact_model(kind: MeshKind) -> Option<MeshBuilder> {
    let mut m = MeshBuilder::new();
    match kind {
        MeshKind::Infantry => infantry(&mut m, true),
        MeshKind::PineTree => pine(&mut m, 5),
        MeshKind::LeafTree => {
            m.material = Wood;
            m.limb([0.; 3], [0.02, 0., 0.4], 0.055, 0.036, 4);
            m.material = Skin;
            m.joint = 3.;
            m.ball([0., -0.02, 0.54], [0.32, 0.26, 0.23], 6, 4);
            m.ball([0.04, 0.03, 0.67], [0.18, 0.18, 0.16], 5, 3);
        }
        MeshKind::Shrub => {
            m.material = Skin;
            m.ball([0., -0.04, 0.10], [0.29, 0.20, 0.14], 6, 3);
        }
        _ => return None,
    }
    Some(m)
}

fn pine(m: &mut MeshBuilder, sides: usize) {
    m.material = Wood;
    m.limb(
        [0.0, 0.0, 0.0],
        [0.0, 0.0, 0.24],
        0.055,
        0.042,
        sides.min(7),
    );
    // Smooth-shaded skirts, each leaning a little, so a wood is not a grid of
    // identical spinning tops.
    m.material = Skin;
    m.joint = 3.0;
    for (r, z0, z1, x, y) in [
        (0.265, 0.15, 0.50, 0.0, 0.0),
        (0.205, 0.37, 0.70, 0.012, -0.010),
        (0.140, 0.58, 0.93, -0.004, 0.006),
    ] {
        m.limb([x, y, z0], [x * 0.5, y * 0.5, z1], r, 0.006, sides);
    }
}

fn leaf_tree(m: &mut MeshBuilder) {
    m.material = Wood;
    m.limb([0.0, 0.0, 0.0], [0.02, 0.0, 0.40], 0.055, 0.036, 7);
    m.limb([0.01, 0.0, 0.24], [0.14, -0.05, 0.42], 0.028, 0.018, 5);
    m.material = Skin;
    m.joint = 3.0;
    for (x, y, z, r) in [
        (0.0, 0.02, 0.56, 0.225),
        (0.16, -0.05, 0.47, 0.155),
        (-0.16, -0.03, 0.48, 0.165),
        (0.03, -0.12, 0.44, 0.150),
        (0.04, 0.03, 0.70, 0.150),
    ] {
        m.ball([x, y, z], [r, r, r * 0.84], 9, 6);
    }
}

fn shrub(m: &mut MeshBuilder) {
    m.material = Skin;
    for (x, y, r) in [
        (0.0, 0.0, 0.17),
        (0.15, -0.05, 0.12),
        (-0.14, -0.03, 0.13),
        (0.02, -0.12, 0.11),
    ] {
        m.ball([x, y, r * 0.62], [r, r, r * 0.80], 8, 5);
    }
}

fn boulder(m: &mut MeshBuilder) {
    m.frustum([0.0, 0.0], 0.27, 0.15, 0.0, 0.21, 7, 0.15);
    m.frustum([0.02, 0.01], 0.15, 0.05, 0.21, 0.27, 7, 0.15);
    m.frustum([0.24, -0.06], 0.14, 0.07, 0.0, 0.11, 6, 0.8);
    m.frustum([-0.20, -0.14], 0.10, 0.05, 0.0, 0.075, 5, 1.3);
}

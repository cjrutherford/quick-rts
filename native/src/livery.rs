//! Army skins: the paint a side goes to war in.
//!
//! A livery is data, not code. The built-in ones live in `content/liveries.json`,
//! and a player's own arrives through the same JSON, so anything the game can wear
//! the Studio can make. Liveries are cosmetic: nothing in the simulation reads
//! them and they are not part of the state checksum.

use serde::{Deserialize, Serialize};

/// The sides that wear a livery. Neutral things keep their own colours.
pub const SIDES: usize = 3;

/// How the primary colour is laid over the armour. Order matches `livery_pattern`
/// in `shader.wgsl`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Pattern {
    /// Bare plating with panel seams.
    #[default]
    Plates = 0,
    Camo = 1,
    Digital = 2,
    Splinter = 3,
    Chevrons = 4,
    Circuit = 5,
    Hazard = 6,
    /// Mottled, for things that grew their armour.
    Hide = 7,
    /// Veined crystal.
    Facets = 8,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Finish {
    Matte,
    #[default]
    Satin,
    Polished,
}

impl Finish {
    fn gloss(self) -> f32 {
        match self {
            Finish::Matte => 0.12,
            Finish::Satin => 0.45,
            Finish::Polished => 1.0,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Livery {
    pub id: String,
    pub name: String,
    /// Which side the picker offers it to. Any side can wear any livery.
    #[serde(default)]
    pub side: u8,
    #[serde(default)]
    pub story: String,
    /// `#rrggbb`. The colour that says whose unit this is.
    pub primary: String,
    pub hull: String,
    pub trim: String,
    #[serde(default)]
    pub pattern: Pattern,
    #[serde(default)]
    pub finish: Finish,
}

fn rgb(hex: &str) -> Option<[f32; 3]> {
    let digits = hex.strip_prefix('#').filter(|d| d.len() == 6)?;
    let n = u32::from_str_radix(digits, 16).ok()?;
    Some([16, 8, 0].map(|shift| ((n >> shift) & 255) as f32 / 255.0))
}

impl Livery {
    /// Reads and checks one livery. A bad colour is an error, never a black army.
    pub fn from_json(json: &str) -> Result<Self, String> {
        let livery: Livery = serde_json::from_str(json).map_err(|e| e.to_string())?;
        for hex in [&livery.primary, &livery.hull, &livery.trim] {
            rgb(hex).ok_or_else(|| format!("{hex:?} is not a #rrggbb colour"))?;
        }
        Ok(livery)
    }

    pub fn primary_rgb(&self) -> [f32; 3] {
        rgb(&self.primary).unwrap_or([0.5; 3])
    }

    /// `[hull rgb, gloss], [trim rgb, pattern]`, as `Globals::livery` wants it.
    pub fn uniforms(&self) -> [[f32; 4]; 2] {
        let h = rgb(&self.hull).unwrap_or([0.5; 3]);
        let t = rgb(&self.trim).unwrap_or([0.5; 3]);
        [
            [h[0], h[1], h[2], self.finish.gloss()],
            [t[0], t[1], t[2], self.pattern as u8 as f32],
        ]
    }
}

#[derive(Deserialize)]
struct Book {
    liveries: Vec<Livery>,
}

pub const BUILT_IN_JSON: &str = include_str!("../content/liveries.json");

/// Every livery the game ships with.
pub fn built_in() -> &'static [Livery] {
    static BOOK: std::sync::OnceLock<Vec<Livery>> = std::sync::OnceLock::new();
    BOOK.get_or_init(|| {
        serde_json::from_str::<Book>(BUILT_IN_JSON)
            .expect("content/liveries.json is valid")
            .liveries
    })
}

/// What each side wears until told otherwise: the first livery listed for it.
pub fn defaults() -> [Livery; SIDES] {
    std::array::from_fn(|side| {
        built_in()
            .iter()
            .find(|l| l.side as usize == side)
            .expect("every side has a livery")
            .clone()
    })
}

impl crate::game::GameState {
    pub fn liveries_json(&self) -> String {
        serde_json::json!({ "book": built_in(), "worn": self.liveries }).to_string()
    }

    pub fn set_livery(&mut self, side: u8, json: &str) -> Result<(), String> {
        let livery = Livery::from_json(json)?;
        *self
            .liveries
            .get_mut(side as usize)
            .ok_or_else(|| format!("side {side} wears no livery"))? = livery;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn built_in_liveries_are_valid_and_distinct() {
        let mut seen = std::collections::HashSet::new();
        for livery in built_in() {
            assert!(seen.insert(&livery.id), "{} twice", livery.id);
            let json = serde_json::to_string(livery).unwrap();
            assert_eq!(&Livery::from_json(&json).unwrap(), livery);
        }
        for side in 0..SIDES as u8 {
            assert!(built_in().iter().filter(|l| l.side == side).count() >= 3);
        }
    }

    /// Whatever the player picks, the enemy must not look like the player.
    #[test]
    fn no_player_livery_can_be_mistaken_for_an_enemy_one() {
        for ours in built_in().iter().filter(|l| l.side == 0) {
            for theirs in built_in().iter().filter(|l| l.side != 0) {
                let (a, b) = (ours.primary_rgb(), theirs.primary_rgb());
                let gap: f32 = (0..3).map(|i| (a[i] - b[i]).abs()).sum();
                assert!(gap > 0.45, "{} and {}: {gap}", ours.id, theirs.id);
            }
        }
    }

    #[test]
    fn a_livery_outlives_the_map_and_leaves_the_battle_alone() {
        let mut game = crate::game::GameState::new();
        game.load_campaign_mission(0);
        let before = game.compute_state_checksum();
        let gold = built_in().iter().find(|l| l.id == "coronation").unwrap();
        game.set_livery(0, &serde_json::to_string(gold).unwrap())
            .unwrap();
        assert_eq!(game.compute_state_checksum(), before);
        game.load_campaign_mission(1);
        assert_eq!(game.liveries[0].id, "coronation");
        assert!(game.set_livery(9, "{}").is_err());
        assert_eq!(game.liveries[1], defaults()[1]);
    }

    #[test]
    fn a_bad_colour_is_refused() {
        let mut livery = defaults()[0].clone();
        for bad in ["blue", "#12345", "#gggggg", ""] {
            livery.primary = bad.into();
            assert!(Livery::from_json(&serde_json::to_string(&livery).unwrap()).is_err());
        }
    }
}

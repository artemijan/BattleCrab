//! `ai/areas/DwellingOfSpiritsResidence/ResidenceOfKingIgnis`: King Ignis
//! (29105) answers each hit with Fire Rage (50050), its level picked by the
//! HP band he is in. The cast goes out a second after the hit, at the NPC's
//! current target, and only if `checkUseConditions` lets it (Fire Rage has a
//! three-minute reuse per level). A hit while that band's timer is pending
//! adds nothing.
//!
//! Ignis lives in the Dwelling of Spirits instance, which comes with the
//! instances milestone; this script has no instance check and works on an
//! Ignis anywhere.
//!
//! Java quirks kept:
//! - The bands for levels 7-9 compare against 0.7, 0.5 and 0.3 where 0.07,
//!   0.05 and 0.03 were meant. Level 7's band (`< 10%` and `> 70%`) is empty,
//!   and 8 and 9 sit behind the earlier bands that already cover 30-70%, so
//!   levels 7-9 are never cast and anything under 10% casts level 10.
//! - The bands are open at both ends, so a hit that leaves Ignis at exactly
//!   99%, 70%, 50%, 40%, 25% or 15% casts nothing.

use crate::game_loop::quests::{QuestCtx, QuestScript};

const IGNIS: i32 = 29105;
const FIRE_RAGE: i32 = 50050;
const CAST_DELAY_MS: u64 = 1000;
const EVENT_PREFIX: &str = "CAST_FIRE_RAGE_";

/// `onAttack`'s if/else chain, as written: the Fire Rage level for an HP
/// ratio, or none.
fn rage_level(hp: f64) -> Option<i32> {
    let between = |hi: f64, lo: f64| hp < hi && hp > lo;
    if between(0.99, 0.70) {
        Some(1)
    } else if between(0.70, 0.50) {
        Some(2)
    } else if between(0.50, 0.40) {
        Some(3)
    } else if between(0.40, 0.25) {
        Some(4)
    } else if between(0.25, 0.15) {
        Some(5)
    } else if between(0.15, 0.10) {
        Some(6)
    } else if between(0.10, 0.7) {
        Some(7)
    } else if between(0.7, 0.5) {
        Some(8)
    } else if between(0.5, 0.3) {
        Some(9)
    } else if hp < 0.3 {
        Some(10)
    } else {
        None
    }
}

pub struct ResidenceOfKingIgnis;

impl QuestScript for ResidenceOfKingIgnis {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "ResidenceOfKingIgnis"
    }
    fn html_dir(&self) -> &'static str {
        "ai/areas/DwellingOfSpiritsResidence"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[]
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }
    fn attack_npcs(&self) -> &[i32] {
        &[IGNIS]
    }
    fn on_attack(&self, ctx: &mut QuestCtx) {
        let Some(level) = rage_level(ctx.npc_hp_ratio()) else {
            return;
        };
        let event = format!("{EVENT_PREFIX}{level}");
        let npc = ctx.npc;
        if !ctx.has_timer(&event, npc, 0) {
            ctx.add_timer(&event, CAST_DELAY_MS, npc, 0);
        }
    }
    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        let Some(level) = event
            .strip_prefix(EVENT_PREFIX)
            .and_then(|l| l.parse::<i32>().ok())
        else {
            return;
        };
        let npc = ctx.npc;
        ctx.npc_do_cast(npc, FIRE_RAGE, level);
    }
}

#[cfg(test)]
mod tests {
    use super::rage_level;

    #[test]
    fn bands_follow_the_java_chain() {
        assert_eq!(rage_level(1.0), None);
        assert_eq!(rage_level(0.99), None);
        assert_eq!(rage_level(0.98), Some(1));
        assert_eq!(rage_level(0.70), None);
        assert_eq!(rage_level(0.60), Some(2));
        assert_eq!(rage_level(0.45), Some(3));
        assert_eq!(rage_level(0.30), Some(4));
        assert_eq!(rage_level(0.20), Some(5));
        assert_eq!(rage_level(0.12), Some(6));
        // Levels 7-9 are unreachable: everything under 10% is level 10.
        assert_eq!(rage_level(0.10), Some(10));
        assert_eq!(rage_level(0.06), Some(10));
        assert_eq!(rage_level(0.01), Some(10));
    }
}

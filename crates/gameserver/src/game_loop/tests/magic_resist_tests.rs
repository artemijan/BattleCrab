//! `MagicalSuccessResistance` → `Stat::MAGIC_SUCCESS_RES` (G19).
//!
//! Anti Magic 146 and M. Def. 147 are mage-defence passives that make incoming
//! spells more likely to be resisted. The port fixed Java's `resModifier` at
//! 1.0 on the grounds that the only *items* touching `magicSuccRes` declare it
//! additively — which overlooked that **skills** grant it multiplicatively,
//! which is exactly what `getMul` reads.

use data::model::formulas::magic::{MagicSuccess, calc_magic_success_rate};

/// A PvP-branch input with a known failure term, so the resist multiplier's
/// effect is arithmetic rather than incidental.
fn pvp_input(res_modifier: f64) -> MagicSuccess<'static> {
    MagicSuccess {
        pve: false,
        target_level: 40,
        effective_level: 40,
        caster_player_level: Some(40),
        target_is_raid: false,
        min_npc_level_for_magic_penalty: 78,
        skill_chance_penalty: &[],
        // The step table bands on `magic_accuracy - magic_evasion`:
        //   > -20 → 2, > -25 → 30, > -30 → 60, > -35 → 90, else 100.
        // A deficit of **26** lands in the 60 band (-26 > -30). Picking -31
        // instead lands in the 90 band, which is what tripped my first draft.
        magic_accuracy: 0,
        magic_evasion: 26,
        res_modifier,
    }
}

/// The modifier scales the **failure** term (60 here), so raising it *lowers*
/// the attacker's rate; backwards, a defensive passive would be an offensive
/// one. Below 1 it helps the caster: the product is not clamped at either end
/// (Java's own comment: the rate "may fall below 0, meaning always fails").
#[test]
fn the_res_modifier_scales_the_failure_term() {
    for (modifier, rate) in [(1.0, 100 - 60), (1.5, 100 - 90), (0.5, 100 - 30)] {
        let got = calc_magic_success_rate(&pvp_input(modifier));
        assert_eq!(got, rate, "modifier {modifier}");
    }
}

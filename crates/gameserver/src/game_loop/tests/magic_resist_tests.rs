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

/// Identity leaves the old behaviour exactly as it was — the guarantee that
/// keeps the existing magic-success tests meaningful.
#[test]
fn an_identity_res_modifier_changes_nothing() {
    assert_eq!(calc_magic_success_rate(&pvp_input(1.0)), 100 - 60);
}

/// The modifier scales the **failure** term, so raising it *lowers* the
/// attacker's success rate. Getting the direction backwards would turn a
/// defensive passive into an offensive one.
#[test]
fn a_higher_res_modifier_lowers_the_success_rate() {
    let base = calc_magic_success_rate(&pvp_input(1.0));
    let resisted = calc_magic_success_rate(&pvp_input(1.5));
    assert!(
        resisted < base,
        "more resistance means less success: {base} -> {resisted}"
    );
    // 60 * 1.5 = 90, so the rate is 100 - 90 = 10.
    assert_eq!(resisted, 10);
}

/// And a modifier below 1 makes the caster *more* likely to land — the mirror
/// case, worth pinning so the multiplication isn't quietly clamped.
///
/// Note the rate is deliberately unclamped at both ends (Java's own comment:
/// it "may fall below 0, meaning always fails"), so a large enough resist can
/// drive it negative rather than to zero.
#[test]
fn a_lower_res_modifier_raises_the_success_rate() {
    assert_eq!(calc_magic_success_rate(&pvp_input(0.5)), 100 - 30);
}

use data::model::formulas::magic::{MagicSuccess, calc_magic_success_rate};

fn pvp_input(res_modifier: f64) -> MagicSuccess<'static> {
    MagicSuccess {
        pve: false,
        target_level: 40,
        effective_level: 40,
        caster_player_level: Some(40),
        target_is_raid: false,
        min_npc_level_for_magic_penalty: 78,
        skill_chance_penalty: &[],
        // The step table bands on `magic_accuracy - magic_evasion`: > -20 gives
        // 2, > -25 30, > -30 60, > -35 90, else 100.
        magic_accuracy: 0,
        magic_evasion: 26,
        res_modifier,
    }
}

/// The modifier scales the failure term, so raising it lowers the attacker's
/// rate; the product is deliberately not clamped.
#[test]
fn the_res_modifier_scales_the_failure_term() {
    for (modifier, rate) in [(1.0, 100 - 60), (1.5, 100 - 90), (0.5, 100 - 30)] {
        let got = calc_magic_success_rate(&pvp_input(modifier));
        assert_eq!(got, rate, "modifier {modifier}");
    }
}

//! The `pub(crate) use` lines re-export only this module's own submodules;
//! callers import anything else from the module that owns it.

mod html;
mod lookup;
mod send;
mod vitals;

pub(crate) use html::{html_text, read_htm_for, read_htm_for_client, read_npc_page};
pub(crate) use lookup::{
    account_name, account_var, allows_transaction, are_two_players, client_for_player,
    client_player, format_amount, get_others_in_matching_room, has_item_request, instance_of,
    is_gm, is_invisible, is_npc, is_playable, is_teleporting, level_of, maybe_object_name, nth_arg,
    object_name, player, player_and_fields, player_and_ints, player_fields_and_rest, player_ip,
    player_name, player_name_or_empty, player_of, player_or_npc_name, player_race,
    player_race_or_human, player_var, player_var_int, reuses_mut, set_account_var, set_player_var,
    set_player_var_int, shown_name_or_empty, unset_account_var, unset_player_var,
    update_admin_flags,
};
pub(crate) use send::{
    announce_to_all_online, disconnect_player, kick_client, send_action_failed, send_any_to_player,
    send_etc_status_update, send_html_unvalidated, send_message, send_sm_and_action_failed,
    send_sm_bare_to_client, send_sm_bare_to_player, send_sm_to_client, send_sm_to_player,
    send_text, send_to_client, send_to_each, send_to_player, skill_list_packet, skill_list_rows,
};
pub(crate) use vitals::{
    absorb_into_hp, current_hp_percent, get_value, hp_fraction, hp_pair, in_zone, is_alike_dead,
    is_dead, is_fake_death, is_friend, recalculate_player_stats,
    recalculate_player_stats_and_vitals, relation_mask, restore_hp_mp, spend_mp, stat_add,
    stat_mul, stat_value, vitals_pair, whole_percent,
};

pub(crate) fn key_where<'a, K: Copy + 'a, V: 'a>(
    entries: impl IntoIterator<Item = (&'a K, &'a V)>,
    wanted: impl Fn(&V) -> bool,
) -> Option<K> {
    entries
        .into_iter()
        .find_map(|(&key, value)| wanted(value).then_some(key))
}

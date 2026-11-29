//! Java `ClientSettings`: the preferences window's toggles, kept in the
//! `CLIENT_SETTINGS` player variable, and its two requests,
//! `ExInteractModify` (0xD0:0x161) and `ExSaveItemAnnounceSetting` (0x1A2).
//!
//! As Java writes it:
//! - the variable is a `HashMap.toString()` ("{K=V, K=V}") in that map's
//!   bucket order, read back by splitting on "," and "=" with braces and
//!   spaces removed;
//! - `setAnnounceEnabled(enabled)` stores `ANNOUNCE_DISABLED = enabled`, and
//!   the request passes `byte == 1` straight through, echoing it in
//!   `ExItemAnnounceSetting`;
//! - an unknown `ExInteractModify` type changes nothing;
//! - a hidden announcer is "Someone", or "Некто" for a player whose
//!   language is `ru`.

use crate::game_loop::helpers::{player_var, send_to_client, set_player_var};
use crate::model::Player;
use crate::network::enter_world::ex_item_announce_setting;
use crate::world::World;

/// The `CLIENT_SETTINGS` variable key.
pub(crate) const CLIENT_SETTINGS_VAR: &str = "CLIENT_SETTINGS";

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct ClientSettings {
    pub announce_disabled: bool,
    pub party_request_restricted_from_others: bool,
    pub party_request_restricted_from_clan: bool,
    pub party_request_restricted_from_friends: bool,
    pub friend_request_restricted_from_others: bool,
    pub friend_request_restricted_from_clan: bool,
    pub party_contribution_type: i32,
}

/// `new ClientSettings(player)`.
pub(crate) fn client_settings(world: &World, player: i32) -> ClientSettings {
    parse(player_var(world, player, CLIENT_SETTINGS_VAR).unwrap_or(""))
}

/// The variable's parse: absent or unparsable keys keep the default.
pub(crate) fn parse(raw: &str) -> ClientSettings {
    let mut s = ClientSettings::default();
    if raw.is_empty() {
        return s;
    }
    for entry in raw.split(',') {
        let mut kv = entry.split('=');
        let (Some(k), Some(v)) = (kv.next(), kv.next()) else {
            continue;
        };
        let key = k.replace(['{', ' '], "");
        let value = v.replace(['}', ' '], "");
        // `StatSet.getBoolean` on a string: `Boolean.parseBoolean`.
        let flag = value.eq_ignore_ascii_case("true");
        match key.as_str() {
            "ANNOUNCE_DISABLED" => s.announce_disabled = flag,
            "PARTY_REQUEST_RESTRICTED_FROM_OTHERS" => s.party_request_restricted_from_others = flag,
            "PARTY_REQUEST_RESTRICTED_FROM_CLAN" => s.party_request_restricted_from_clan = flag,
            "PARTY_REQUEST_RESTRICTED_FROM_FRIENDS" => {
                s.party_request_restricted_from_friends = flag;
            }
            "FRIENDS_REQUEST_RESTRICTED_FROM_OTHERS" => {
                s.friend_request_restricted_from_others = flag;
            }
            "FRIENDS_REQUEST_RESTRICTED_FROM_CLAN" => s.friend_request_restricted_from_clan = flag,
            "PARTY_CONTRIBUTION_TYPE" => {
                if let Ok(n) = value.parse() {
                    s.party_contribution_type = n;
                }
            }
            _ => {}
        }
    }
    s
}

/// `storeSettings`: the seven keys in `HashMap<String, Object>` order (by
/// `String.hashCode` bucket of 16, ties in `set` order).
pub(crate) fn store_settings(world: &mut World, player: i32, s: &ClientSettings) {
    let value = format!(
        "{{PARTY_CONTRIBUTION_TYPE={}, ANNOUNCE_DISABLED={}, \
         FRIENDS_REQUEST_RESTRICTED_FROM_OTHERS={}, PARTY_REQUEST_RESTRICTED_FROM_FRIENDS={}, \
         FRIENDS_REQUEST_RESTRICTED_FROM_CLAN={}, PARTY_REQUEST_RESTRICTED_FROM_OTHERS={}, \
         PARTY_REQUEST_RESTRICTED_FROM_CLAN={}}}",
        s.party_contribution_type,
        s.announce_disabled,
        s.friend_request_restricted_from_others,
        s.party_request_restricted_from_friends,
        s.friend_request_restricted_from_clan,
        s.party_request_restricted_from_others,
        s.party_request_restricted_from_clan,
    );
    set_player_var(world, player, CLIENT_SETTINGS_VAR, value);
}

/// `ExInteractModify`: `type`, `settings` bits.
pub(crate) fn handle_interact_modify(world: &mut World, client_id: u32, body: &[u8]) {
    let (Some(&kind), Some(&bits)) = (body.first(), body.get(1)) else {
        return;
    };
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    let mut s = client_settings(world, player);
    match kind {
        0 => {
            s.party_request_restricted_from_others = bits & 1 == 1;
            s.party_request_restricted_from_clan = bits & 2 == 2;
            s.party_request_restricted_from_friends = bits & 4 == 4;
        }
        1 => {
            s.friend_request_restricted_from_others = bits & 1 == 1;
            s.friend_request_restricted_from_clan = bits & 2 == 2;
        }
        _ => return,
    }
    store_settings(world, player, &s);
}

/// `ExSaveItemAnnounceSetting`: `byte == 1`.
pub(crate) fn handle_save_item_announce_setting(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(&flag) = body.first() else {
        return;
    };
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    let announce = flag == 1;
    let mut s = client_settings(world, player);
    s.announce_disabled = announce;
    store_settings(world, player, &s);
    send_to_client(world, client_id, ex_item_announce_setting(announce));
}

/// `RequestJoinParty`'s first step: the requestor's contribution type
/// follows the invite's, stored only when it changed.
pub(crate) fn set_party_contribution_type(world: &mut World, player: i32, kind: i32) {
    let mut s = client_settings(world, player);
    if s.party_contribution_type != kind {
        s.party_contribution_type = kind;
        store_settings(world, player, &s);
    }
}

/// The name `ExItemAnnounce` / `ExRelicsAnnounce` show for `player`.
pub(crate) fn announce_name(world: &World, player: i32) -> String {
    let Some(p) = world.objects.get_component::<Player>(&player) else {
        return String::new();
    };
    if !client_settings(world, player).announce_disabled {
        p.name.clone()
    } else if p.lang.as_deref() == Some("ru") {
        "Некто".to_string()
    } else {
        "Someone".to_string()
    }
}

/// `RequestJoinParty.checkInviteByIgnoredSettings`: refusing others, unless
/// the requestor is a friend (friends not refused) or a clanmate (clan not
/// refused).
pub(crate) fn refuses_party_invite(world: &World, target: i32, requestor: i32) -> bool {
    let s = client_settings(world, target);
    if !s.party_request_restricted_from_others {
        return false;
    }
    let friend = world
        .objects
        .get_component::<crate::model::components::social::Friends>(&target)
        .is_some_and(|f| f.0.iter().any(|e| e.char_id == requestor));
    !((!s.party_request_restricted_from_friends && friend)
        || (!s.party_request_restricted_from_clan && same_clan(world, target, requestor)))
}

/// `RequestFriendInvite.checkInviteByIgnoredSettings`.
pub(crate) fn refuses_friend_invite(world: &World, target: i32, requestor: i32) -> bool {
    let s = client_settings(world, target);
    s.friend_request_restricted_from_others
        && !(!s.friend_request_restricted_from_clan && same_clan(world, target, requestor))
}

fn same_clan(world: &World, a: i32, b: i32) -> bool {
    let clan = |oid: i32| {
        world
            .objects
            .get_component::<Player>(&oid)
            .map_or(0, |p| p.clan_id)
    };
    let ca = clan(a);
    ca != 0 && ca == clan(b)
}

#[cfg(test)]
mod tests {
    /// `storeSettings`' order is `HashMap`'s for these keys.
    #[test]
    fn the_stored_keys_follow_java_hash_order() {
        let keys = [
            "ANNOUNCE_DISABLED",
            "PARTY_REQUEST_RESTRICTED_FROM_OTHERS",
            "PARTY_REQUEST_RESTRICTED_FROM_CLAN",
            "PARTY_REQUEST_RESTRICTED_FROM_FRIENDS",
            "FRIENDS_REQUEST_RESTRICTED_FROM_OTHERS",
            "FRIENDS_REQUEST_RESTRICTED_FROM_CLAN",
            "PARTY_CONTRIBUTION_TYPE",
        ];
        let mut order = keys.to_vec();
        order.sort_by_key(|k| {
            let h = crate::game_loop::social::contacts::java_string_hash(k);
            (h ^ ((h as u32) >> 16) as i32) & 15
        });
        assert_eq!(
            order,
            [
                "PARTY_CONTRIBUTION_TYPE",
                "ANNOUNCE_DISABLED",
                "FRIENDS_REQUEST_RESTRICTED_FROM_OTHERS",
                "PARTY_REQUEST_RESTRICTED_FROM_FRIENDS",
                "FRIENDS_REQUEST_RESTRICTED_FROM_CLAN",
                "PARTY_REQUEST_RESTRICTED_FROM_OTHERS",
                "PARTY_REQUEST_RESTRICTED_FROM_CLAN",
            ]
        );
    }
}

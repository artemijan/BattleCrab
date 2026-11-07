//! The player's language — Java `Player.setLang`/`getLang`/`getHtmlPrefix`
//! — and the `.lang` voiced command (`handlers/chat/commands/voiced/Lang`).
//!
//! With `MultiLangEnable` a player always has a language: the stored one when
//! it is allowed, else `MultiLangDefault`. Without it, none. The language is
//! read where Java reads it: html is looked up under `data/lang/{lang}/`
//! first (not for `en`), and the client's session carries it so that what
//! it is sent can be rewritten (`data::localisation`).
//!
//! `.lang` shows the allowed languages, and `.lang <code>` sets one. Kept from
//! Java: a code that is not allowed (the list is lower-cased, so `EL` is not)
//! still resets the language, to the default, before the error page. On a
//! change every NPC in the world with a localised name in any language is
//! deleted for the player and its `NpcInfo` sent again a second later, near
//! or not, and the target is cleared.

use std::sync::Arc;

use crate::config::MultilingualConfig;
use crate::data::localisation::{Localisations, Recipient};
use crate::game_loop::helpers;
use crate::model::npc::Npc;
use crate::network::server_packets as sp;
use crate::scheduler::{ScheduledTask, ms_to_ticks};
use crate::session::ClientSession;
use crate::world::World;

/// `Player.setLang`'s choice for `lang`, and whether it was allowed (Java's
/// return).
pub(crate) fn resolve(cfg: &MultilingualConfig, lang: Option<&str>) -> (Option<String>, bool) {
    if !cfg.enable {
        return (None, false);
    }
    match lang.filter(|l| cfg.allowed.iter().any(|a| a == l)) {
        Some(l) => (Some(l.to_string()), true),
        None => (Some(cfg.default.clone()), false),
    }
}

/// `Player.getHtmlPrefix`: `data/lang/{lang}/` for a language other than
/// `en`, with `MultiLangEnable`.
pub(crate) fn html_prefix(world: &World, oid: i32) -> Option<String> {
    if !world.cfg.multilingual.enable {
        return None;
    }
    let lang = world
        .objects
        .get_component::<crate::model::Player>(&oid)?
        .lang
        .as_deref()?;
    (lang != "en").then(|| format!("data/lang/{lang}/"))
}

/// The language a player's client is written in, `None` for `en` or none.
pub(crate) fn client_lang(world: &World, oid: i32) -> Option<&str> {
    let client = helpers::client_for_player(world, oid)?;
    Some(world.clients.get(&client)?.recipient()?.lang.as_str())
}

/// `target.getName()` for the damage lines `viewer` is sent
/// (`Player.sendDamageMessage`, `PlayerStatus.reduceHp`): an npc's localised
/// name in the viewer's language, with `MultiLangEnable`.
pub(crate) fn creature_name_for(world: &World, viewer: i32, oid: i32) -> String {
    let name = crate::game_loop::skills::effects::creature_name(world, oid);
    if !world.cfg.multilingual.enable {
        return name;
    }
    let Some(npc_id) = crate::game_loop::npc::npc_id_of(world, oid) else {
        return name;
    };
    world
        .objects
        .get_component::<crate::model::Player>(&viewer)
        .and_then(|p| p.lang.as_deref())
        .and_then(|lang| world.localisations.npc_name(lang, npc_id))
        .map_or(name, |l| l[0].clone())
}

/// Give the player's session the rewrite its language calls for: at
/// `EnterWorld` and after `.lang`.
pub(crate) fn sync_session(world: &mut World, oid: i32) {
    let lang = world
        .objects
        .get_component::<crate::model::Player>(&oid)
        .and_then(|p| p.lang.clone());
    let recipient = Recipient::of(lang.as_deref(), &world.localisations);
    if let Some(client) = helpers::client_for_player(world, oid)
        && let Some(ClientSession::InGame(s)) = world.clients.get_mut(&client)
    {
        s.recipient = recipient;
    }
}

/// `//reload localisations`: the new tables, for every client at once.
pub(crate) fn install_tables(world: &mut World, tables: Arc<Localisations>) {
    world.localisations = tables;
    let players: Vec<i32> = world.in_game_player_oids().collect();
    for oid in players {
        sync_session(world, oid);
    }
}

/// `Player.setLang` on a player in the world, with the session following.
fn set_lang(world: &mut World, oid: i32, lang: &str) -> bool {
    let (lang, allowed) = resolve(&world.cfg.multilingual, Some(lang));
    if let Some(p) = world
        .objects
        .get_component_mut::<crate::model::Player>(&oid)
    {
        p.lang = lang;
    }
    sync_session(world, oid);
    allowed
}

/// `NpcHtmlMessage.setFile(player, path)` and the send.
fn send_page(world: &World, client_id: u32, page: &str, list: Option<&str>) {
    let path = format!("data/html/mods/Lang/{page}");
    let html = crate::data::htm_cache::read_htm_for_client(
        world,
        client_id,
        format!("{}{path}", world.data.root),
    )
    .unwrap_or_else(|| {
        tracing::warn!("NpcHtmlMessage: Missing html page {path}");
        format!("<html><body>My Text is missing:<br>{path}</body></html>")
    });
    let html = match list {
        Some(list) => html.replace("%list%", list),
        None => html,
    };
    helpers::send_to_client(world, client_id, sp::npc_html_message(0, &html));
}

/// `Lang.onCommand`; `false` where Java returns it.
pub(crate) fn handle_voiced(
    world: &mut World,
    client_id: u32,
    oid: i32,
    params: Option<&str>,
) -> bool {
    let cfg = &world.cfg.multilingual;
    if !cfg.enable || !cfg.voiced_allow {
        return false;
    }
    let Some(params) = params else {
        let list: String = cfg
            .allowed
            .iter()
            .map(|lang| {
                format!(
                    "<button value=\"{}\" action=\"bypass -h voice .lang {lang}\" width=60 height=21 back=\"L2UI_ct1.button_df\" fore=\"L2UI_ct1.button_df\"><br>",
                    lang.to_uppercase()
                )
            })
            .collect();
        send_page(world, client_id, "LanguageSelect.htm", Some(&list));
        return true;
    };
    // `StringTokenizer`'s delimiters.
    let Some(lang) = params
        .split([' ', '\t', '\n', '\r', '\u{c}'])
        .find(|t| !t.is_empty())
    else {
        return false;
    };
    if !set_lang(world, oid, lang.trim()) {
        send_page(world, client_id, "Error.htm", None);
        return true;
    }
    send_page(world, client_id, "Ok.htm", None);
    let mut npcs = Vec::new();
    world
        .objects
        .for_each_mut::<&Npc>(|npc| npcs.push((npc.object_id, npc.npc_id)));
    let due = world.tick + ms_to_ticks(1000);
    for (npc_oid, npc_id) in npcs {
        if world.localisations.has_npc_name(npc_id) {
            helpers::send_to_client(world, client_id, sp::delete_object(npc_oid));
            world.scheduler.schedule(
                due,
                ScheduledTask::LangNpcInfo {
                    player_oid: oid,
                    npc_oid,
                },
            );
        }
    }
    crate::game_loop::combat::target::set_target(world, client_id, oid, None);
    true
}

/// `.lang`'s second-later `new NpcInfo(npc)`, in the player's language then.
pub(crate) fn resend_npc_info(world: &World, player_oid: i32, npc_oid: i32) {
    let lang = client_lang(world, player_oid);
    if let Some(pkt) = crate::game_loop::space::visibility::npc_info_plain(world, npc_oid, lang) {
        helpers::send_to_player(world, player_oid, pkt);
    }
}

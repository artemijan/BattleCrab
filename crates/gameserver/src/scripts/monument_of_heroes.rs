//! Monument of Heroes NPCs — port of
//! `dist/game/data/scripts/ai/others/MonumentOfHeroes/MonumentOfHeroes.java`:
//! the certification of a new hero, an Infinity weapon and the Wings of Destiny
//! Circlet for a hero, and a cloak for the first three of each class.
//!
//! **F259:** Java hands out the weapon of a `give_` bypass to anyone who sends
//! one, as often as they like; here the gates of the weapon list hold for it.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::network::server_packets::sm_ids;

pub struct MonumentOfHeroes;

const MONUMENTS: &[i32] = &[31690, 31769, 31770, 31771, 31772];
const HERO_CLOAK: i32 = 30372;
const GLORIOUS_CLOAK: i32 = 30373;
const WINGS_OF_DESTINY_CIRCLET: i32 = 6842;
/// `MonumentOfHeroes.WEAPONS`: the Infinity weapons, 30392 to 30405.
const HERO_WEAPONS: std::ops::RangeInclusive<i32> = 30392..=30405;
/// The first of the "a new hero" lines, one a class.
const HERO_LINE_OF_CLASS_0: i32 = 13357;
/// `ExShowScreenMessage.TOP_CENTER`.
const TOP_CENTER: i32 = 2;

impl QuestScript for MonumentOfHeroes {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "MonumentOfHeroes"
    }
    fn html_dir(&self) -> &'static str {
        "ai/others/MonumentOfHeroes"
    }
    fn start_npcs(&self) -> &[i32] {
        MONUMENTS
    }
    fn talk_npcs(&self) -> &[i32] {
        MONUMENTS
    }
    fn first_talk_npcs(&self) -> &[i32] {
        MONUMENTS
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        Some(first_talk_page(ctx).to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if let Some(id) = event.strip_prefix("give_").and_then(|s| s.parse().ok()) {
            if HERO_WEAPONS.contains(&id)
                && is_hero(ctx)
                && !has_weapon(ctx)
                && ctx.is_inventory_under_80()
            {
                ctx.give_items(id, 1);
            }
            return None;
        }
        match event {
            "MonumentOfHeroes-reward.html" => Some(event.to_string()),
            "index" => Some(first_talk_page(ctx).to_string()),
            "heroWeapon" => hero_weapon(ctx),
            "heroCirclet" => hero_circlet(ctx),
            "receiveCloak" => receive_cloak(ctx),
            "heroCertification" => Some(hero_certification(ctx).to_string()),
            "heroConfirm" => Some(hero_confirm(ctx).to_string()),
            "heroList" => {
                crate::game_loop::olympiad::send_hero_list(ctx.world, ctx.client_id);
                None
            }
            _ => None,
        }
    }
}

fn first_talk_page(ctx: &QuestCtx) -> &'static str {
    if ctx.is_noble() {
        "MonumentOfHeroes-noblesse.html"
    } else {
        "MonumentOfHeroes-noNoblesse.html"
    }
}

fn is_hero(ctx: &QuestCtx) -> bool {
    ctx.world.olympiad.is_hero(ctx.player)
}

fn has_item(ctx: &QuestCtx, item_id: i32) -> bool {
    ctx.quest_items_count(item_id) > 0
}

fn has_weapon(ctx: &QuestCtx) -> bool {
    HERO_WEAPONS.into_iter().any(|w| has_item(ctx, w))
}

fn send_inventory_full(ctx: &QuestCtx) {
    crate::game_loop::helpers::send_sm_bare_to_client(
        ctx.world,
        ctx.client_id,
        sm_ids::UNABLE_TO_PROCESS_THIS_REQUEST_UNTIL_YOUR_INVENTORY_S_WEIGHT_AND_SLOT_COUNT_ARE_LESS_THAN_80_PERCENT_OF_CAPACITY,
    );
}

/// `heroWeapon`: a hero opens the Infinity-weapon list (or the "already have
/// one" page), gated on the inventory-80 % check.
fn hero_weapon(ctx: &QuestCtx) -> Option<String> {
    if !is_hero(ctx) {
        return Some("MonumentOfHeroes-weaponNo.html".to_string());
    }
    if !ctx.is_inventory_under_80() {
        send_inventory_full(ctx);
        return None;
    }
    Some(
        if has_weapon(ctx) {
            "MonumentOfHeroes-weaponHave.html"
        } else {
            "MonumentOfHeroes-weaponList.html"
        }
        .to_string(),
    )
}

/// `heroCirclet`: a hero receives the Wings of Destiny Circlet once.
fn hero_circlet(ctx: &mut QuestCtx) -> Option<String> {
    if !is_hero(ctx) {
        return Some("MonumentOfHeroes-circletNo.html".to_string());
    }
    if has_item(ctx, WINGS_OF_DESTINY_CIRCLET) {
        return Some("MonumentOfHeroes-circletHave.html".to_string());
    }
    if !ctx.is_inventory_under_80() {
        send_inventory_full(ctx);
        return None;
    }
    ctx.give_items(WINGS_OF_DESTINY_CIRCLET, 1);
    None
}

/// `receiveCloak`: the first of the player's class on the leaderboard gets the
/// Hero Cloak, the second and third the Glorious Cloak.
fn receive_cloak(ctx: &mut QuestCtx) -> Option<String> {
    let name = ctx.player_name();
    let place = crate::game_loop::olympiad::class_leader_board(ctx.world, ctx.player_class_id())
        .iter()
        .take(3)
        .position(|n| *n == name);
    let cloak = match place {
        Some(0) => HERO_CLOAK,
        Some(_) => GLORIOUS_CLOAK,
        None => return Some("MonumentOfHeroes-cloakNo.html".to_string()),
    };
    if has_item(ctx, HERO_CLOAK) || has_item(ctx, GLORIOUS_CLOAK) {
        return Some("MonumentOfHeroes-cloakHave.html".to_string());
    }
    if !ctx.is_inventory_under_80() {
        send_inventory_full(ctx);
        return None;
    }
    ctx.give_items(cloak, 1);
    None
}

/// `heroCertification`: the crowned-but-unclaimed noble is offered the
/// certification, an already-claimed hero the "already certified" page, and
/// everyone else the "not a hero" page.
fn hero_certification(ctx: &QuestCtx) -> &'static str {
    if ctx.world.olympiad.is_unclaimed_hero(ctx.player) {
        "MonumentOfHeroes-heroCertification.html"
    } else if is_hero(ctx) {
        "MonumentOfHeroes-heroCertificationAlready.html"
    } else {
        "MonumentOfHeroes-heroCertificationNo.html"
    }
}

/// `heroConfirm` — the button on `MonumentOfHeroes-heroCertification.html`: a
/// crowned-but-unclaimed noble on their **base** class, level 85+, collects
/// hero status here (Java `Hero.claimHero` plus its fanfare).
fn hero_confirm(ctx: &mut QuestCtx) -> &'static str {
    if !ctx.world.olympiad.is_unclaimed_hero(ctx.player) {
        return "MonumentOfHeroes-heroCertificationNo.html";
    }
    if ctx.is_subclass_active() {
        return "MonumentOfHeroes-heroCertificationSub.html";
    }
    if ctx.player_level() < 85 {
        return "MonumentOfHeroes-heroCertificationLevel.html";
    }
    crate::game_loop::olympiad::claim_hero(ctx.world, ctx.player);
    let line = HERO_LINE_OF_CLASS_0 + ctx.player_class_id();
    ctx.send_screen_message_npc_string(line, TOP_CENTER, 5000);
    crate::game_loop::net::broadcast::broadcast_including_self(
        ctx.world,
        ctx.player,
        &crate::network::server_packets::play_sound("ns01_f"),
    );
    "MonumentOfHeroes-heroCertificationsDone.html"
}

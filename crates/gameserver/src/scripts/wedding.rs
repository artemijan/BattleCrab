//! The Wedding Manager (`custom/events/Wedding/Wedding.java`): Andromeda
//! (50007) marries an engaged couple in formal wear for `WeddingPrice`
//! adena each. The engagement itself, `.divorce` and `.gotolove` are in
//! [`crate::game_loop::character::wedding`].
//!
//! The script answers whatever `AllowWedding` says, but with it False (this
//! dist) nobody gets engaged, so every ask ends at "no partner". The
//! template ships in `stats/npcs/custom/` and no spawn file places it.
//!
//! # Java quirks kept
//!
//! - The asked partner's first click on either button only re-shows the
//!   question and clears both requests; the second click answers.
//! - Every refusal page (no formal wear, no adena, declined, accepted) goes
//!   to the partner as an NPC-less dialog and to the asker as well.
//! - The instructions page's "Back" sends `start`, which no branch answers:
//!   past the partner checks it shows nothing.

use crate::game_loop::character::wedding;
use crate::game_loop::quests::{QuestCtx, QuestScript};

/// `MANAGER_ID`.
const ANDROMEDA: i32 = 50007;
/// `FORMAL_WEAR`.
const FORMAL_WEAR: i32 = 6408;
/// The wedding march.
const WEDDING_MARCH: i32 = 2230;
/// `CommonSkill.LARGE_FIREWORK`.
const LARGE_FIREWORK: (i32, i32) = (2025, 1);

pub struct Wedding;

impl QuestScript for Wedding {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "Wedding"
    }
    fn html_dir(&self) -> &'static str {
        "custom/events/Wedding"
    }
    fn start_npcs(&self) -> &[i32] {
        &[ANDROMEDA]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[ANDROMEDA]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[ANDROMEDA]
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        let price = ctx.world.cfg.wedding.price;
        Some(
            ctx.get_htm("Start.html")
                .replace("%fee%", &price.to_string()),
        )
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        let me = wedding::state(ctx.world, ctx.player);
        if me.partner_id == 0 {
            return Some("NoPartner.html".to_string());
        }
        let partner = me.partner_id;
        if !ctx
            .world
            .objects
            .has_component::<crate::model::Player>(&partner)
        {
            return Some("NotFound.html".to_string());
        }
        if me.married {
            return Some("Already.html".to_string());
        }
        if me.marry_accepted {
            return Some("WaitForPartner.html".to_string());
        }
        let formal = |ctx: &QuestCtx| {
            wearing_formal_wear(ctx, ctx.player) && wearing_formal_wear(ctx, partner)
        };
        if me.marry_request {
            if !formal(ctx) {
                return Some(send_html(ctx, partner, "NoFormal.html", None));
            }
            wedding::state_mut(ctx.world, ctx.player).marry_request = false;
            wedding::state_mut(ctx.world, partner).marry_request = false;
            let name = crate::game_loop::helpers::player_name_or_empty(ctx.world, partner);
            return Some(ctx.get_htm("Ask.html").replace("%player%", &name));
        }
        match event {
            "ask" => {
                if !formal(ctx) {
                    return Some(send_html(ctx, partner, "NoFormal.html", None));
                }
                wedding::state_mut(ctx.world, ctx.player).marry_accepted = true;
                wedding::state_mut(ctx.world, partner).marry_request = true;
                let me_name =
                    crate::game_loop::helpers::player_name_or_empty(ctx.world, ctx.player);
                send_html(ctx, partner, "Ask.html", Some(("%player%", &me_name)));
                let name = crate::game_loop::helpers::player_name_or_empty(ctx.world, partner);
                Some(ctx.get_htm("Requested.html").replace("%player%", &name))
            }
            "accept" => {
                if !formal(ctx) {
                    return Some(send_html(ctx, partner, "NoFormal.html", None));
                }
                let price = ctx.world.cfg.wedding.price;
                let adena = |ctx: &QuestCtx, oid| {
                    crate::game_loop::character::inventory::adena(ctx.world, oid)
                };
                if adena(ctx, ctx.player) < price || adena(ctx, partner) < price {
                    return Some(send_html(
                        ctx,
                        partner,
                        "Adena.html",
                        Some(("%fee%", &price.to_string())),
                    ));
                }
                for oid in [ctx.player, partner] {
                    let client_id =
                        crate::game_loop::helpers::client_for_player(ctx.world, oid).unwrap_or(0);
                    crate::game_loop::character::inventory::destroy_item_by_item_id(
                        ctx.world,
                        client_id,
                        oid,
                        crate::data::item_data::ADENA_ID,
                        price,
                        true,
                    );
                }
                wedding::state_mut(ctx.world, ctx.player).marry_accepted = true;
                wedding::marry(ctx.world, me.couple_id);
                for oid in [ctx.player, partner] {
                    crate::game_loop::helpers::send_message_to_player(
                        ctx.world,
                        oid,
                        "Congratulations you are married!",
                    );
                    let s = wedding::state_mut(ctx.world, oid);
                    s.married = true;
                    s.marry_request = false;
                }
                for oid in [ctx.player, partner] {
                    celebrate(ctx, oid);
                }
                let (a, b) = (
                    crate::game_loop::helpers::player_name_or_empty(ctx.world, ctx.player),
                    crate::game_loop::helpers::player_name_or_empty(ctx.world, partner),
                );
                crate::game_loop::helpers::announce_to_all_online(
                    ctx.world,
                    &format!("Congratulations to {a} and {b}! They have been married."),
                );
                Some(send_html(ctx, partner, "Accepted.html", None))
            }
            "decline" => {
                for oid in [ctx.player, partner] {
                    let s = wedding::state_mut(ctx.world, oid);
                    s.marry_request = false;
                    s.marry_accepted = false;
                }
                crate::game_loop::helpers::send_message_to_player(
                    ctx.world,
                    ctx.player,
                    "You declined your partner's marriage request.",
                );
                crate::game_loop::helpers::send_message_to_player(
                    ctx.world,
                    partner,
                    "Your partner declined your marriage request.",
                );
                Some(send_html(ctx, partner, "Declined.html", None))
            }
            _ => None,
        }
    }
}

/// The wedding march (`MagicSkillUse` 2230) and a large firework cast.
fn celebrate(ctx: &mut QuestCtx, oid: i32) {
    if let Some(pos) = crate::game_loop::space::position::maybe_position(ctx.world, oid) {
        let at = (oid, pos.x, pos.y, pos.z);
        let msu = crate::network::server_packets::magic_skill_use_raw(at, at, WEDDING_MARCH, 1, 1);
        crate::game_loop::net::broadcast::broadcast_including_self(ctx.world, oid, &msu);
    }
    let (id, level) = LARGE_FIREWORK;
    if let Some(skill) = crate::game_loop::skills::skill_by_id(ctx.world, id, level) {
        let client_id = crate::game_loop::helpers::client_for_player(ctx.world, oid).unwrap_or(0);
        crate::game_loop::skills::cast::start_casting(ctx.world, client_id, oid, &skill, oid);
    }
}

/// `sendHtml`: the page read for `to`, one replacement made, sent as an
/// NPC-less dialog, and returned.
fn send_html(ctx: &QuestCtx, to: i32, file: &str, replace: Option<(&str, &str)>) -> String {
    let mut html = ctx.get_htm_for(to, file);
    if let Some((from, with)) = replace {
        html = html.replace(from, with);
    }
    crate::game_loop::helpers::send_to_player(
        ctx.world,
        to,
        crate::network::server_packets::npc_html_message(0, &html),
    );
    html
}

/// `isWearingFormalWear`: the chest slot holds Formal Wear, when
/// `WeddingFormalWear` asks for it.
fn wearing_formal_wear(ctx: &QuestCtx, oid: i32) -> bool {
    if !ctx.world.cfg.wedding.formal_wear {
        return true;
    }
    ctx.world
        .objects
        .get_component::<crate::model::inventory::Inventory>(&oid)
        .is_some_and(|inv| {
            inv.paperdoll_item_id(crate::model::inventory::PaperdollSlot::Chest) == FORMAL_WEAR
        })
}

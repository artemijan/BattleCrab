//! Stig Mach (34361) and Tarti (34359) outside the nests, and where a Balthus
//! Knight wakes who logged out inside one — port of
//! `dist/game/data/scripts/ai/others/BalthusKnights/Npcs/{StigMach,Tarti}/`,
//! Java's `BalthusKnightZone` and `BalthusKnightManager`.
//!
//! F253: Tarti looked at one place of the equipment after another, so that only
//! the last of them told whether the player was dressed. The word that Tarti is
//! worried hung on a monster's range and never came; for anybody at all it
//! would have gone back to the first phase.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::instances::balthus_knights::antharas_nest::BALTHUS_PHASE;
use data::model::inventory::{Inventory, PaperdollSlot as Slot};
use data::zone_data::ZoneKind;
use network::server_packets::ex_show_screen_message_npc_string;

const STIG: i32 = 34361;
const TARTI: i32 = 34359;
const KNIGHT_MEMBER: (i32, i32) = (32130, 1);
const TOP_CENTER: i32 = 2;

const HYDRO_ATTACK: i32 = 1_803_458;
const ELEMENTAL_SPIKE: i32 = 1_803_459;
const DARK_BLAST: i32 = 1_803_460;
const OPEN_THE_SKILL_WINDOW: i32 = 1_803_435;
const DOUBLE_CLICK_THE_SET: i32 = 1_717_989;
const TARTI_IS_WORRIED: i32 = 1_717_898;

const CLOTHES: [Slot; 11] = [
    Slot::Head,
    Slot::Gloves,
    Slot::Chest,
    Slot::Legs,
    Slot::Feet,
    Slot::RHand,
    Slot::RFinger,
    Slot::LFinger,
    Slot::REar,
    Slot::LEar,
    Slot::Neck,
];

/// The first camp, and the knights' by the cage.
const CAMP: (i32, i32, i32) = (190_441, 168_020, -11232);
const CAGE_CAMP: (i32, i32, i32) = (178_306, 177_018, -12104);

pub struct BalthusStigMach;

impl QuestScript for BalthusStigMach {
    fn id(&self) -> i32 {
        -1
    }

    fn name(&self) -> &'static str {
        "StigMach"
    }

    fn html_dir(&self) -> &'static str {
        "ai/others/BalthusKnights/Npcs/StigMach"
    }

    fn start_npcs(&self) -> &[i32] {
        &[]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[]
    }

    fn first_talk_npcs(&self) -> &[i32] {
        &[STIG]
    }

    fn menu_select_npcs(&self) -> &[i32] {
        &[STIG]
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        let first = ctx.player_var_int(BALTHUS_PHASE, 1) == 1;
        Some(if first { "stig001.htm" } else { "stig002.htm" }.to_string())
    }

    fn on_menu_select(&self, ctx: &mut QuestCtx, ask: i32, reply: i32) {
        if (ask, reply) == (-10552, 1) {
            ctx.npc_cast(ctx.npc, ctx.player, KNIGHT_MEMBER.0, KNIGHT_MEMBER.1);
        }
    }

    fn handles_global_events(&self) -> bool {
        true
    }

    /// `BalthusKnightManager.checkSpawnLocation`.
    fn on_login(&self, ctx: &mut QuestCtx) {
        let Some((x, y, z, _)) = ctx.npc_location(ctx.player) else {
            return;
        };
        let inside = ctx
            .world
            .data
            .zone_data
            .zones_at(x, y, z)
            .any(|zone| zone.kind == ZoneKind::BalthusKnight);
        if !inside || !ctx.is_in_category("ALLOWED_BALTHUS_CLASSES") {
            return;
        }
        let (x, y, z) = match ctx.player_var_int(BALTHUS_PHASE, 1) {
            1 => CAMP,
            2 => CAGE_CAMP,
            _ => {
                ctx.set_player_var_int(BALTHUS_PHASE, 2);
                CAGE_CAMP
            }
        };
        ctx.teleport_to(x, y, z);
    }
}

pub struct BalthusTarti;

impl QuestScript for BalthusTarti {
    fn id(&self) -> i32 {
        -1
    }

    fn name(&self) -> &'static str {
        "Tarti"
    }

    fn html_dir(&self) -> &'static str {
        "ai/others/BalthusKnights/Npcs/Tarti"
    }

    fn start_npcs(&self) -> &[i32] {
        &[]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[]
    }

    fn first_talk_npcs(&self) -> &[i32] {
        &[TARTI]
    }

    fn creature_see_npcs(&self) -> &[i32] {
        &[TARTI]
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.player_var_int(BALTHUS_PHASE, 1) >= 3 {
            return Some("tarti_balthus002.htm".to_string());
        }
        let dressed = ctx
            .world
            .objects
            .get_component::<Inventory>(&ctx.player)
            .is_some_and(|inv| CLOTHES.iter().any(|&s| inv.paperdoll_item(s).is_some()));
        let (words, show, page) = if dressed {
            let words = match ctx.player_class_id() {
                191 => HYDRO_ATTACK,
                143 => ELEMENTAL_SPIKE,
                146 => DARK_BLAST,
                _ => OPEN_THE_SKILL_WINDOW,
            };
            (words, 9, "tarti_balthus001.htm")
        } else {
            (DOUBLE_CLICK_THE_SET, 16, "tarti_balthus007.htm")
        };
        ctx.send_screen_message_npc_string(words, TOP_CENTER, 30000);
        ctx.tutorial_show_id(show);
        Some(page.to_string())
    }

    fn on_creature_see(&self, ctx: &mut QuestCtx, _creature: i32) {
        if ctx.player == 0
            || ctx.is_oid_dead(ctx.player)
            || !ctx.is_in_category("ALLOWED_BALTHUS_CLASSES")
            || ctx.player_var_int(BALTHUS_PHASE, 1) != 1
        {
            return;
        }
        ctx.tutorial_show_id(5);
        ctx.tutorial_show_html_file("popup.htm");
        ctx.set_player_var_int(BALTHUS_PHASE, 1);
        let words = ex_show_screen_message_npc_string(
            TARTI_IS_WORRIED,
            TOP_CENTER,
            300_000,
            &[&ctx.player_name()],
        );
        crate::game_loop::helpers::send_to_client(ctx.world, ctx.client_id, words);
    }
}

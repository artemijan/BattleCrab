//! Bloody Battle - Rescue the Smiths (10845) — port of
//! `dist/game/data/scripts/quests/Q10845_BloodyBattleRescueTheSmiths/`: the
//! five captive blacksmiths of Atelia Fortress set free, for Hurak, once, from
//! 101 after "Seizing Supplies" for those the Royal Guards trust. F176 on the
//! start button. F237: no page of the captives has the button that frees them,
//! and three have no page at all; who has the quest now gets one. A captive
//! was freed by anyone, at any step.

use crate::game_loop::character::faction::Faction;
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::network::server_packets::quest_sounds;

const HURAK: i32 = 34064;
const CAPTIVE_BLACKSMITH_KARROD: i32 = 34139;
const CAPTIVE_BLACKSMITH_BRONK: i32 = 34141;
const CAPTIVE_BLACKSMITH_AIOS: i32 = 34140;
const CAPTIVE_BLACKSMITH_BRUNON: i32 = 34142;
const CAPTIVE_BLACKSMITH_SUMARI: i32 = 34143;
const CAPTIVE_BLACKSMITH_TRAINEE_LANSIA: i32 = 34144;
const MIN_LEVEL: i32 = 101;
const RESCUING_KARROD: i32 = 584505;
const RESCUING_AIOS: i32 = 584506;
const RESCUING_BRUNON: i32 = 584508;
const RESCUING_SUMARI: i32 = 584509;
const RESCUING_LANSIA: i32 = 584510;

/// The captive, who they are once free, and the line of the mission window.
const CAPTIVES: [(i32, i32, i32); 5] = [
    (CAPTIVE_BLACKSMITH_KARROD, 34145, RESCUING_KARROD),
    (CAPTIVE_BLACKSMITH_AIOS, 34146, RESCUING_AIOS),
    (CAPTIVE_BLACKSMITH_BRUNON, 34148, RESCUING_BRUNON),
    (CAPTIVE_BLACKSMITH_SUMARI, 34149, RESCUING_SUMARI),
    (CAPTIVE_BLACKSMITH_TRAINEE_LANSIA, 34150, RESCUING_LANSIA),
];
/// Bronk, whom nobody asks for.
const FREED_BRONK: i32 = 34147;
pub struct Q10845BloodyBattleRescueTheSmiths;

impl QuestScript for Q10845BloodyBattleRescueTheSmiths {
    fn id(&self) -> i32 {
        10845
    }

    fn name(&self) -> &'static str {
        "Q10845_BloodyBattleRescueTheSmiths"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10845_BloodyBattleRescueTheSmiths"
    }

    fn start_npcs(&self) -> &[i32] {
        &[HURAK]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[HURAK]
    }

    fn first_talk_npcs(&self) -> &[i32] {
        &[
            CAPTIVE_BLACKSMITH_KARROD,
            CAPTIVE_BLACKSMITH_AIOS,
            CAPTIVE_BLACKSMITH_BRUNON,
            CAPTIVE_BLACKSMITH_SUMARI,
            CAPTIVE_BLACKSMITH_TRAINEE_LANSIA,
        ]
    }

    fn menu_select_npcs(&self) -> &[i32] {
        &[
            HURAK,
            CAPTIVE_BLACKSMITH_KARROD,
            CAPTIVE_BLACKSMITH_AIOS,
            CAPTIVE_BLACKSMITH_BRONK,
            CAPTIVE_BLACKSMITH_BRUNON,
            CAPTIVE_BLACKSMITH_SUMARI,
            CAPTIVE_BLACKSMITH_TRAINEE_LANSIA,
        ]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL
            || ctx.faction_level(Faction::KingdomRoyalGuards) < 3
            || !ctx.other_quest_completed("Q10844_BloodyBattleSeizingSupplies"))
        .then(|| "blackbird_hurak_q10845_02.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "quest_accept" => {
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
                Some("blackbird_hurak_q10845_05.htm".to_string())
            }
            _ => None,
        }
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if ctx.is_completed() {
            return Some(ctx.already_completed_html());
        }
        let page = match (ctx.npc_id, ctx.cond()) {
            (_, _) if ctx.is_created() => "blackbird_hurak_q10845_01.htm",
            (_, 1) if ctx.is_started() => "blackbird_hurak_q10845_06.htm",
            (_, 2) if ctx.is_started() => "blackbird_hurak_q10845_07.htm",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        if !ctx.is_cond(1) {
            return Vec::new();
        }
        CAPTIVES
            .iter()
            .map(|&(id, _, line)| (line, true, ctx.get_int(&id.to_string())))
            .collect()
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        if !ctx.has_qs() || !ctx.is_cond(1) || ctx.get_int(&ctx.npc_id.to_string()) > 0 {
            return None;
        }
        Some(format!(
            "<html><body>Captive Blacksmith {}:<br>If you are here to save me, please save me now! I need get out of here.<br><Button ALIGN=LEFT ICON=\"NORMAL\" action=\"bypass -h menu_select?ask=10845&reply=1\">\"Let's go.\"</Button></body></html>",
            ctx.npc_name()
        ))
    }

    fn on_menu_select(&self, ctx: &mut QuestCtx, ask: i32, reply: i32) {
        if ask != self.id() || !ctx.has_qs() {
            return;
        }
        if ctx.npc_id == HURAK {
            match reply {
                1 => ctx.show_html_file("blackbird_hurak_q10845_03.htm"),
                2 => ctx.show_html_file("blackbird_hurak_q10845_04.htm"),
                10 if ctx.is_cond(2) && ctx.player_level() >= MIN_LEVEL => {
                    ctx.exit_quest(false, true);
                    ctx.add_exp_and_sp(7_262_301_690, 17_429_400);
                    ctx.show_html_file("blackbird_hurak_q10845_08.htm");
                }
                _ => {}
            }
            return;
        }
        if reply != 1 || !ctx.is_cond(1) {
            return;
        }
        let captive = ctx.npc;
        let Some(place) = ctx.npc_location(captive) else {
            return;
        };
        let freed =
            if let Some(&(id, freed, _)) = CAPTIVES.iter().find(|(id, ..)| *id == ctx.npc_id) {
                if ctx.get_int(&id.to_string()) == 0 {
                    ctx.set_var(&id.to_string(), "1".to_string());
                    ctx.play_sound(quest_sounds::ITEMGET);
                    ctx.send_npc_log_list();
                }
                freed
            } else {
                FREED_BRONK
            };
        let player = ctx.player;
        ctx.npc_do_die(captive, player);
        ctx.add_spawn(freed, place, false, 180_000, 0);
        if CAPTIVES
            .iter()
            .all(|(id, ..)| ctx.get_int(&id.to_string()) > 0)
        {
            ctx.set_cond(2, true);
        }
    }
}

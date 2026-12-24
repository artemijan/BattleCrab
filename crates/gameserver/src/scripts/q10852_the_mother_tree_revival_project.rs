//! The Mother Tree Revival Project (10852) — port of
//! `dist/game/data/scripts/quests/Q10852_TheMotherTreeRevivalProject/`: three
//! hundred of each flower nymph and a hundred sentinels, for Irene's
//! spellbook, once, from 102 for those the Mother Tree Guardians trust. F176
//! on the start button.

use crate::game_loop::character::faction::Faction;
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::network::server_packets::quest_sounds;

const IRENE: i32 = 34233;
const NYMPH_SENTINEL: i32 = 23578;
const ROSE: [i32; 2] = [23566, 23567];
const LILY: [i32; 2] = [23568, 23569];
const TULIP: [i32; 2] = [23570, 23571];
const COSMOS: [i32; 2] = [23572, 23573];
const RUNE_STONE: i32 = 39738;
const SPELLBOOK_PEGASUS: i32 = 47150;
const MIN_LEVEL: i32 = 102;

/// The kind, what counts for it, and how many.
const HUNT: [(i32, &[i32], i32); 5] = [
    (TULIP[0], &TULIP, 300),
    (COSMOS[0], &COSMOS, 300),
    (LILY[0], &LILY, 300),
    (ROSE[0], &ROSE, 300),
    (NYMPH_SENTINEL, &[NYMPH_SENTINEL], 100),
];
fn killed(ctx: &QuestCtx, kind: i32) -> i32 {
    ctx.get_int(&format!("killed_{kind}"))
}
pub struct Q10852TheMotherTreeRevivalProject;

impl QuestScript for Q10852TheMotherTreeRevivalProject {
    fn id(&self) -> i32 {
        10852
    }

    fn name(&self) -> &'static str {
        "Q10852_TheMotherTreeRevivalProject"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10852_TheMotherTreeRevivalProject"
    }

    fn start_npcs(&self) -> &[i32] {
        &[IRENE]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[IRENE]
    }

    fn kill_npcs(&self) -> &[i32] {
        &[
            23572,
            23573,
            23570,
            23571,
            23568,
            23569,
            23566,
            23567,
            NYMPH_SENTINEL,
        ]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL || ctx.faction_level(Faction::MotherTreeGuardians) < 6)
            .then(|| "34233-00.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "34233-02.htm" | "34233-03.htm" | "34233-04.htm" | "34233-08.html" => {}
            "34233-05.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
                return Some("34233-05.html".to_string());
            }
            "34233-09.html" if ctx.is_cond(2) => {
                ctx.give_items(RUNE_STONE, 1);
                ctx.give_items(SPELLBOOK_PEGASUS, 1);
                ctx.add_exp_and_sp(444_428_559_000, 444_427_200);
                ctx.exit_quest(false, true);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if ctx.is_completed() {
            return Some(ctx.already_completed_html());
        }
        let page = match (ctx.npc_id, ctx.cond()) {
            (_, _) if ctx.is_created() => "34233-01.htm",
            (_, 1) if ctx.is_started() => "34233-06.html",
            (_, 2) if ctx.is_started() => "34233-07.html",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.has_qs() {
            return;
        }
        if !ctx.is_cond(1) {
            return;
        }
        let Some(&(kind, _, needed)) = HUNT.iter().find(|(_, mobs, _)| mobs.contains(&ctx.npc_id))
        else {
            return;
        };
        let count = killed(ctx, kind);
        if count >= needed {
            return;
        }
        ctx.set_var(&format!("killed_{kind}"), (count + 1).to_string());
        ctx.play_sound(quest_sounds::ITEMGET);
        if HUNT
            .iter()
            .all(|&(kind, _, needed)| killed(ctx, kind) >= needed)
        {
            ctx.set_cond(2, true);
        }
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        if !ctx.is_cond(1) {
            return Vec::new();
        }
        HUNT.iter()
            .map(|&(kind, ..)| (kind, false, killed(ctx, kind)))
            .collect()
    }
}

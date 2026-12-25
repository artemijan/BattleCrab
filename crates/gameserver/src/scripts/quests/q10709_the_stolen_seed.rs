//! The Stolen Seed (10709) — port of
//! `dist/game/data/scripts/quests/Q10709_TheStolenSeed/`: after 10403,
//! Akum's memory fragment at the magic circle control device replays the
//! Embryo stealing Kartia's seed from the Guardian Giant, who comes back
//! cursed; his fragment goes to Novian.
//!
//! F178: the device's button (from its default page) replays the memory at
//! whichever NPC the player last talked to. The port answers it only at the
//! device. F176: Novian's start button checks nothing; the port checks his
//! offer.

use crate::game_loop::quests::{QuestCtx, QuestScript};

pub const QUEST_NAME: &str = "Q10709_TheStolenSeed";

// NPCs
const NOVIAN: i32 = 33866;
const CONTROL_DEVICE: i32 = 33961;
const REMEMBERED_AKUM: i32 = 27524;
const REMEMBERED_EMBRYO: i32 = 27525;
const CURSED_AKUM: i32 = 27520;
// Items
const FRAGMENT: i32 = 39511;
const MEMORY_FRAGMENT: i32 = 39510;
const SOULSHOT: i32 = 1466;
const SPIRITSHOT: i32 = 3951;
const BLESSED_SCROLL_OF_ESCAPE: i32 = 33640;
const PAULINA_EQUIPMENT_SET: i32 = 46851;

const MIN_LEVEL: i32 = 56;
const MAX_LEVEL: i32 = 61;
/// The embryo's NPC variable naming the Akum it fights (Java: its target).
const AKUM_VAR: &str = "AKUM";
const ARGH_WHO_IS_HIDING_THERE: i32 = 1802497;
const THE_KARTIA_S_SEED_IS_OURS: i32 = 1802498;
const KARTIA_S_SEED_GOT_IT: i32 = 1802499;
const ARGHH: i32 = 1802504;
const CURSE_YOU_FOR_ETERNITY: i32 = 1802500;

pub struct Q10709TheStolenSeed;

impl QuestScript for Q10709TheStolenSeed {
    fn id(&self) -> i32 {
        10709
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10709_TheStolenSeed"
    }
    fn start_npcs(&self) -> &[i32] {
        &[NOVIAN]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[NOVIAN, CONTROL_DEVICE]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[CURSED_AKUM]
    }
    fn quest_items(&self) -> &[i32] {
        &[FRAGMENT, MEMORY_FRAGMENT]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if let Some(html) = ctx.cond_level(MIN_LEVEL, MAX_LEVEL, "33866-08.htm") {
            return Some(html);
        }
        (!ctx.other_quest_completed(crate::scripts::quests::q10403_the_guardian_giant::QUEST_NAME))
            .then(|| "33866-08.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if event == "action" {
            if ctx.npc_id != CONTROL_DEVICE {
                return None;
            }
            if !(ctx.has_qs() && ctx.is_cond(1) && ctx.quest_items_count(MEMORY_FRAGMENT) >= 1) {
                return Some("33961-01.html".to_string());
            }
            ctx.take_items(MEMORY_FRAGMENT, -1);
            let (x, y, z, _) = ctx.npc_location(ctx.npc)?;
            let akum = ctx.add_spawn(REMEMBERED_AKUM, (x + 100, y + 100, z, 0), false, 0, 0)?;
            ctx.npc_say_of(akum, ARGH_WHO_IS_HIDING_THERE);
            let embryo = ctx.add_spawn(REMEMBERED_EMBRYO, (x + 200, y + 200, z, 0), false, 0, 0)?;
            ctx.npc_say_of(embryo, THE_KARTIA_S_SEED_IS_OURS);
            // Java starts the fight with a point of damage each way (the
            // three-argument `reduceCurrentHp`), ahead of the invul flags.
            ctx.npc_reduce_current_hp(akum, 1.0, embryo);
            ctx.npc_reduce_current_hp(embryo, 1.0, akum);
            ctx.npc_set_invul(embryo, true);
            ctx.npc_set_invul(akum, true);
            ctx.set_npc_var_int_of(embryo, AKUM_VAR, akum);
            ctx.add_timer("EMBRYO_DELAY", 3000, embryo, ctx.player);
            return None;
        }
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "33866-02.htm" | "33866-03.htm" => {}
            "33866-04.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; the rest of the start runs again there (a second
                // item, a reset step) and a failed offer is refused (J, fixed:
                // once, from CREATED).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                    ctx.give_items(MEMORY_FRAGMENT, 1);
                }
            }
            "33866-07.html" if ctx.is_cond(3) && ctx.quest_items_count(FRAGMENT) >= 1 => {
                ctx.exit_quest(false, true);
                ctx.take_items(FRAGMENT, -1);
                ctx.give_items(SOULSHOT, 6000);
                ctx.give_items(SPIRITSHOT, 6000);
                ctx.give_items(BLESSED_SCROLL_OF_ESCAPE, 3);
                ctx.give_items(PAULINA_EQUIPMENT_SET, 1);
                ctx.give_story_quest_reward();
                ctx.give_adena(990000, true);
                if ctx.player_level() >= MIN_LEVEL {
                    ctx.add_exp_and_sp(5598386, 175);
                }
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        let embryo = ctx.npc;
        if event != "EMBRYO_DELAY" || embryo == 0 || ctx.player == 0 || !ctx.has_qs() {
            return;
        }
        let akum = ctx.npc_var_int_of(embryo, AKUM_VAR);
        if crate::game_loop::npc::npc_id_of(ctx.world, akum) != Some(REMEMBERED_AKUM) {
            return;
        }
        ctx.set_cond(2, true);
        ctx.npc_say_of(embryo, KARTIA_S_SEED_GOT_IT);
        ctx.npc_say_of(akum, ARGHH);
        ctx.npc_say_of(embryo, CURSE_YOU_FOR_ETERNITY);
        if let Some(at) = ctx.npc_location(akum) {
            ctx.add_spawn(CURSED_AKUM, at, false, 0, 0);
        }
        ctx.delete_npc_of(embryo);
        ctx.delete_npc_of(akum);
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let page = if ctx.npc_id != NOVIAN {
            None
        } else if ctx.is_created() {
            Some("33866-01.htm")
        } else if ctx.is_started() {
            match ctx.cond() {
                1 | 2 => Some("33866-05.html"),
                3 => Some("33866-06.html"),
                _ => None,
            }
        } else {
            return Some(ctx.already_completed_html());
        };
        Some(page.map_or_else(|| ctx.no_quest_html(), str::to_string))
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if ctx.has_qs() && ctx.is_started() && ctx.is_cond(2) {
            // Through 0, as Java does: the quest log's step flags
            // (`__compltdStateFlags`) come from that jump.
            ctx.set_cond(0, false);
            ctx.set_cond(3, true);
            ctx.give_items(FRAGMENT, 1);
        }
    }
}

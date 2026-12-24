//! Devil's Treasure, Tauti (833) — port of
//! `dist/game/data/scripts/quests/Q00833_DevilsTreasureTauti/`: the story of
//! Tauti, lived again in the Mystic Tavern: it starts before Deton's eyes and
//! is paid by Settlen. The story itself (`StoryOfTauti`), which sets the steps
//! between the kills, is R17's. F237: the reward button paid at any step.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::network::server_packets::quest_sounds;

const DETON: i32 = 34170;
const SETTLEN: i32 = 34180;
const FLAME_SCORPION: i32 = 23682;
const FLAME_GOLEM: i32 = 23680;
const FLAME_SCARAB: i32 = 23709;
const SEAL_TOMBSTONE: i32 = 19607;
const FRENZED_TAUTIS_FRAGMENT: i32 = 47884;
const INSANE_KELBIMS_FRAGMENT: i32 = 47885;
const SOE_MISTYC_TAVERN: i32 = 46564;
const MYSTIC_ARMOR_PIACE: i32 = 46587;
const FLAME_FLOWER: i32 = 46554;
const MOVIE_EPIC_TAUTI_SLIDE: i32 = 114;

const OF_EACH: i32 = 5;
pub struct Q00833DevilsTreasureTauti;

impl QuestScript for Q00833DevilsTreasureTauti {
    fn id(&self) -> i32 {
        833
    }

    fn name(&self) -> &'static str {
        "Q00833_DevilsTreasureTauti"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q00833_DevilsTreasureTauti"
    }

    fn start_npcs(&self) -> &[i32] {
        &[DETON]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[SETTLEN]
    }

    fn kill_npcs(&self) -> &[i32] {
        &[FLAME_SCORPION, FLAME_GOLEM, FLAME_SCARAB, SEAL_TOMBSTONE]
    }

    fn creature_see_npcs(&self) -> &[i32] {
        &[DETON]
    }

    fn quest_items(&self) -> &[i32] {
        &[FLAME_FLOWER]
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "34180-02.html" if ctx.is_cond(8) => {
                let prize = match ctx.roll(100) {
                    ..=10 => FRENZED_TAUTIS_FRAGMENT,
                    11..=20 => INSANE_KELBIMS_FRAGMENT,
                    21..=40 => MYSTIC_ARMOR_PIACE,
                    _ => SOE_MISTYC_TAVERN,
                };
                ctx.give_items(prize, 1);
                ctx.add_exp_and_sp(6_362_541_900, 15_270_101);
                ctx.exit_quest(true, true);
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
            (_, 8) if ctx.is_started() => "34180-01.html",
            (_, _) if ctx.is_started() => "34180-03.html",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let range = ctx.world.cfg.character.alt_party_range;
        for player in ctx.players_for_each(true, false) {
            if !ctx.in_range_of_npc(player, range, true) {
                continue;
            }
            ctx.retarget(player);
            match ctx.npc_id {
                FLAME_GOLEM => {
                    if ctx.is_cond(3) {
                        ctx.set_cond(5, true);
                    }
                }
                SEAL_TOMBSTONE => {
                    if ctx.is_cond(5) {
                        ctx.set_cond(6, true);
                    }
                }
                monster => {
                    let (during, next) = if monster == FLAME_SCORPION {
                        (1, 2)
                    } else {
                        (4, 5)
                    };
                    if !ctx.is_cond(during) {
                        continue;
                    }
                    let counter = format!("killed_{monster}");
                    let killed = ctx.get_int(&counter) + 1;
                    ctx.set_var(&counter, killed.to_string());
                    // Round 22: every counted kill plays the item sound, the
                    // fifth as well (before the step's), as in Java.
                    ctx.play_sound(quest_sounds::ITEMGET);
                    if killed >= OF_EACH {
                        ctx.set_cond(next, true);
                    }
                    ctx.send_npc_log_list();
                }
            }
        }
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        if !ctx.is_cond(1) && !ctx.is_cond(4) {
            return Vec::new();
        }
        [FLAME_SCORPION, FLAME_SCARAB]
            .iter()
            .map(|&id| (id, false, ctx.get_int(&format!("killed_{id}"))))
            .collect()
    }

    fn on_creature_see(&self, ctx: &mut QuestCtx, _creature: i32) {
        if ctx.player == 0 {
            return;
        }
        ctx.ensure_qs();
        if ctx.is_created() {
            let player = ctx.player;
            ctx.play_movie(player, MOVIE_EPIC_TAUTI_SLIDE);
            ctx.start_quest();
        }
    }
}

//! Kamael's Technological Advancement (10568) — port of
//! `dist/game/data/scripts/quests/Q10568_KamaelsTechnologicalAdvancement/`:
//! ten of the Embryo's hunters for Histie, with the party, once, from 102 with
//! the Giant Trackers' trust and three pieces of a hunter's stone in hand.
//! F176 on the start button. F237: the pay was there for the button alone.
//! F237: it asked for faction level 7, where that faction ends at 6.

use crate::game_loop::character::faction::Faction;
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::network::server_packets::quest_sounds;

const HISTIE: i32 = 34243;
const MONSTERS: [i32; 2] = [23816, 23817];
const HUNTERS_STONE_FRAGMENT: i32 = 48166;
const MIN_LEVEL: i32 = 102;
const HUNTERS_STONE: i32 = 48167;
const DEFEAT_THE_HUNTER: i32 = 556805;

/// The last level the faction has.
const TRUST: i32 = 6;
/// The name the log has always kept the count under.
const KILLED: &str = "AncientGhosts";
const NEEDED: i32 = 10;
pub struct Q10568KamaelsTechnologicalAdvancement;

impl QuestScript for Q10568KamaelsTechnologicalAdvancement {
    fn id(&self) -> i32 {
        10568
    }

    fn name(&self) -> &'static str {
        "Q10568_KamaelsTechnologicalAdvancement"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10568_KamaelsTechnologicalAdvancement"
    }

    fn start_npcs(&self) -> &[i32] {
        &[HISTIE]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[HISTIE]
    }

    fn kill_npcs(&self) -> &[i32] {
        &MONSTERS
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL
            || ctx.faction_level(Faction::GiantTrackers) < TRUST
            || ctx.quest_items_count(HUNTERS_STONE_FRAGMENT) < 3)
            .then(|| "34243-00.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "34243-02.htm" | "34243-03.htm" | "34243-04.htm" | "34243-08.html" => {}
            "34243-05.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "34243-09.html" if ctx.is_cond(2) => {
                ctx.give_items(HUNTERS_STONE, 1);
                ctx.add_exp_and_sp(44_442_855_900, 44_442_720);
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
            (_, _) if ctx.is_created() => "34243-01.htm",
            (_, 1) if ctx.is_started() => "34243-06.html",
            (_, _) if ctx.is_started() => "34243-07.html",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let killer = ctx.player;
        if !ctx.retarget_random_party_member(1, 3) {
            return;
        }
        let killed = ctx.get_int(KILLED) + 1;
        ctx.set_var(KILLED, killed.to_string());
        // Java plays the item sound for every one, and the step's on top
        // at the last.
        ctx.play_sound(quest_sounds::ITEMGET);
        if killed >= NEEDED {
            ctx.set_cond(2, true);
        }
        // J, fixed: Java sends the killer's list, which did not move when
        // another member took the kill; the one who took it gets theirs (the
        // kill dispatch's tail sends the killer's).
        if ctx.player != killer {
            ctx.send_npc_log_list();
        }
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        if !ctx.is_cond(1) {
            return Vec::new();
        }
        vec![(DEFEAT_THE_HUNTER, true, ctx.get_int(KILLED))]
    }
}

//! Declaration Of War (10569) — port of
//! `dist/game/data/scripts/quests/Q10569_DeclarationOfWar/`: war on the Embryo
//! in the Superion for Kekropus and Histie: a thousand soldiers, Ramona, and
//! twenty hunters, with the party, once, from 102 with the Giant Trackers'
//! highest trust. F176 on the start button. F237: any kill stood for Ramona's,
//! and the hunters were counted on from the soldiers, so one was enough.
//! Ramona's fight is in `ramona.rs`. F237: it asked for faction level 10, where
//! that faction ends at 6.

use crate::game_loop::character::faction::Faction;
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::network::server_packets::quest_sounds;

const KEKROPUS: i32 = 34222;
const HISTIE: i32 = 34243;
const RAMONA: i32 = 26143;
const MONSTERS: [i32; 10] = [
    23774, 23775, 23776, 23777, 23778, 23779, 23780, 23781, 23782, 23783,
];
const MONSTERS2: [i32; 2] = [23816, 23817];
const MIN_LEVEL: i32 = 102;
const RUNE_STONE: i32 = 39738;
const SELECT_QUEST_STAGE_15: i32 = 93211;

/// The last level the faction has.
const TRUST: i32 = 6;
const KILLED: &str = "AncientGhosts";
const SOLDIERS: i32 = 1000;
const HUNTERS: i32 = 20;
pub struct Q10569DeclarationOfWar;

impl QuestScript for Q10569DeclarationOfWar {
    fn id(&self) -> i32 {
        10569
    }

    fn name(&self) -> &'static str {
        "Q10569_DeclarationOfWar"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10569_DeclarationOfWar"
    }

    fn start_npcs(&self) -> &[i32] {
        &[KEKROPUS]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[KEKROPUS, HISTIE]
    }

    fn kill_npcs(&self) -> &[i32] {
        &[
            23774, 23775, 23776, 23777, 23778, 23779, 23780, 23781, 23782, 23783, RAMONA, 23816,
            23817,
        ]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL || ctx.faction_level(Faction::GiantTrackers) < TRUST)
            .then(|| "34222-00.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "34222-02.htm" | "34222-03.htm" | "34222-05.htm" | "34243-02.htm" | "34243-08.html" => {
            }
            "34222-04.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "teleport" if ctx.is_started() => {
                ctx.teleport_to(79827, 152588, 2309);
                return None;
            }
            "34243-03.htm" if ctx.is_cond(1) => {
                ctx.set_cond(2, true);
            }
            "34243-05.html" if ctx.is_cond(3) => {
                ctx.set_cond(4, true);
            }
            "34243-09.html" if ctx.is_cond(5) => {
                ctx.unset(KILLED);
                ctx.set_cond(6, true);
            }
            "34222-07.html" if ctx.is_cond(7) => {
                ctx.add_exp_and_sp(444_428_559_000, 444_427_200);
                ctx.give_items(RUNE_STONE, 1);
                ctx.exit_quest(false, true);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        // J, fixed: Java's COMPLETED branch is a daily's template that never
        // has a restart time, so it falls through to CREATED and offers the
        // quest again; the quest is once, as the rest of the story reads.
        if ctx.is_completed() {
            return Some(ctx.already_completed_html());
        }
        let page = match (ctx.npc_id, ctx.cond()) {
            (KEKROPUS, _) if ctx.is_created() => "34222-01.htm",
            (KEKROPUS, 1) if ctx.is_started() => "34222-04.htm",
            (KEKROPUS, 7) if ctx.is_started() => "34222-06.html",
            (HISTIE, 1) if ctx.is_started() => "34243-01.htm",
            (HISTIE, 2) if ctx.is_started() => "34243-03.htm",
            (HISTIE, 3) if ctx.is_started() => "34243-04.html",
            (HISTIE, 4) if ctx.is_started() => "34243-06.html",
            (HISTIE, 5) if ctx.is_started() => "34243-07.html",
            (HISTIE, 6) if ctx.is_started() => "34243-09.html",
            (HISTIE, 7) if ctx.is_started() => "34243-10.html",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let killer = ctx.player;
        if !ctx.retarget_random_party_member(-1, 3) {
            return;
        }
        let id = ctx.npc_id;
        if id == RAMONA {
            if ctx.is_cond(4) {
                ctx.set_cond(5, true);
            }
            return;
        }
        let (needed, next) = match ctx.cond() {
            2 if MONSTERS.contains(&id) => (SOLDIERS, 3),
            6 if MONSTERS2.contains(&id) => (HUNTERS, 7),
            _ => return,
        };
        let killed = ctx.get_int(KILLED) + 1;
        ctx.set_var(KILLED, killed.to_string());
        // Java plays the item sound for every one, and the step's on top
        // at the last.
        ctx.play_sound(quest_sounds::ITEMGET);
        if killed >= needed {
            ctx.set_cond(next, true);
        }
        // J, fixed: only the killer's list goes out in Java (the kill
        // dispatch's tail), which did not move when another member took the
        // kill; the one who took it gets theirs.
        if ctx.player != killer {
            ctx.send_npc_log_list();
        }
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        if !ctx.is_cond(2) && !ctx.is_cond(6) {
            return Vec::new();
        }
        vec![(SELECT_QUEST_STAGE_15, true, ctx.get_int(KILLED))]
    }
}

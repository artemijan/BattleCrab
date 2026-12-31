use crate::game_loop::quests::tables::{
    ALREADY_COMPLETED, ANY,
    Cond::{FactionLevel, MinLevel},
    StartRule, TalkPage,
    When::{At, Completed, Created},
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use data::enums::Faction;
use network::server_packets::quest_sounds;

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

const TRUST: i32 = 6;
const KILLED: &str = "AncientGhosts";
const SOLDIERS: i32 = 1000;
const HUNTERS: i32 = 20;

const START: &[StartRule] = &[
    (MinLevel(MIN_LEVEL), "34222-00.htm"),
    (FactionLevel(Faction::GiantTrackers, TRUST), "34222-00.htm"),
];

const TALK: &[TalkPage] = &[
    (KEKROPUS, Created, "34222-01.htm"),
    (KEKROPUS, At(1), "34222-04.htm"),
    (KEKROPUS, At(7), "34222-06.html"),
    (HISTIE, At(1), "34243-01.htm"),
    (HISTIE, At(2), "34243-03.htm"),
    (HISTIE, At(3), "34243-04.html"),
    (HISTIE, At(4), "34243-06.html"),
    (HISTIE, At(5), "34243-07.html"),
    (HISTIE, At(6), "34243-09.html"),
    (HISTIE, At(7), "34243-10.html"),
    (ANY, Completed, ALREADY_COMPLETED),
];

const KILL_NPCS: &[i32] = &[
    23774, 23775, 23776, 23777, 23778, 23779, 23780, 23781, 23782, 23783, RAMONA, 23816, 23817,
];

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
        KILL_NPCS
    }

    fn start_rules(&self) -> &[StartRule] {
        START
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "34222-02.htm" | "34222-03.htm" | "34222-05.htm" | "34243-02.htm" | "34243-08.html" => {
            }
            "34222-04.htm" => {
                ctx.accept_quest()?;
            }
            "teleport" if ctx.is_started() => {
                ctx.teleport_to(79827, 152_588, 2309);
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

    fn talk_pages(&self) -> &[TalkPage] {
        TALK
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
        let kills = ctx.get_int(KILLED) + 1;
        ctx.set_var(KILLED, kills.to_string());
        ctx.play_sound(quest_sounds::ITEMGET);
        if kills >= needed {
            ctx.set_cond(next, true);
        }
        // The kill dispatch sends only the killer's quest list, so a member
        // credited instead gets theirs here.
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

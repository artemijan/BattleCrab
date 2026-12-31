use crate::game_loop::quests::tables::{
    ALREADY_COMPLETED, ANY, Button,
    Cond::{FactionLevel, Holds, MinLevel},
    Press::{Accept, Do, Show},
    StartRule,
    Step::{ExpSp, Finish, Give},
    TalkPage,
    When::{At, Completed, Created, Started},
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quest_kinds::kills;
use data::enums::Faction;
use network::server_packets::quest_sounds;

const HISTIE: i32 = 34243;
const MONSTERS: [i32; 2] = [23816, 23817];
const HUNTERS_STONE_FRAGMENT: i32 = 48166;
const MIN_LEVEL: i32 = 102;
const HUNTERS_STONE: i32 = 48167;
const DEFEAT_THE_HUNTER: i32 = 556_805;

const TRUST: i32 = 6;
const KILLED: &str = "AncientGhosts";
const NEEDED: i32 = 10;

const START: &[StartRule] = &[
    (MinLevel(MIN_LEVEL), "34243-00.htm"),
    (FactionLevel(Faction::GiantTrackers, TRUST), "34243-00.htm"),
    (Holds(HUNTERS_STONE_FRAGMENT, 3), "34243-00.htm"),
];

const BUTTONS: &[Button] = &[
    ("34243-02.htm", Show),
    ("34243-03.htm", Show),
    ("34243-04.htm", Show),
    ("34243-08.html", Show),
    ("34243-05.htm", Accept),
    (
        "34243-09.html",
        Do(
            2,
            &[
                Give(HUNTERS_STONE, 1),
                ExpSp(44_442_855_900, 44_442_720),
                Finish,
            ],
        ),
    ),
];

const TALK: &[TalkPage] = &[
    (ANY, Created, "34243-01.htm"),
    (ANY, At(1), "34243-06.html"),
    (ANY, Started, "34243-07.html"),
    (ANY, Completed, ALREADY_COMPLETED),
];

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

    fn start_rules(&self) -> &[StartRule] {
        START
    }

    fn buttons(&self) -> &[Button] {
        BUTTONS
    }

    fn talk_pages(&self) -> &[TalkPage] {
        TALK
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let killer = ctx.player;
        if !ctx.retarget_random_party_member(1, 3) {
            return;
        }
        let kills = ctx.get_int(KILLED) + 1;
        ctx.set_var(KILLED, kills.to_string());
        ctx.play_sound(quest_sounds::ITEMGET);
        if kills >= NEEDED {
            ctx.set_cond(2, true);
        }
        // The kill dispatch sends only the killer's quest list, so a member
        // credited instead gets theirs here.
        if ctx.player != killer {
            ctx.send_npc_log_list();
        }
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        kills::log(ctx, 1, (DEFEAT_THE_HUNTER, true), KILLED)
    }
}

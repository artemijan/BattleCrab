//! Looking For The Blackbird Clan Member (10837) — port of
//! `dist/game/data/scripts/quests/Q10837_LookingForTheBlackbirdClanMember/`: a
//! captain and two kinds of soldiers of Atelia Fortress, for Glenkinchie's
//! report, once, from 101 with the Blackbird seal in the bag. F176 on the
//! start button. F237: the last button paid at any step.

use crate::game_loop::quests::tables::{
    ALREADY_COMPLETED, ANY, Button,
    Cond::{Holds, MinLevel},
    Press::{Accept, Do, Show},
    StartRule,
    Step::{ExpSp, Finish, Give, Tell},
    TalkPage,
    When::{At, Completed, Created, Started},
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quest_kinds::kills;
use network::server_packets::quest_sounds;

const ADOLF: i32 = 34058;
const GLENKINCHIE: i32 = 34063;
const FORTRESS_GUARDIAN_CAPTAIN: i32 = 23506;
const FORTRESS_RAIDER: i32 = 23505;
const ATELIA_PASSIONATE_SOLDIER: i32 = 23507;
const BLACKBIRD_REPORT_GLENKINCHIE: i32 = 46134;
const BLACKBIRD_SEAL: i32 = 46132;
const MIN_LEVEL: i32 = 101;

const HUNT: [(i32, i32); 3] = [
    (FORTRESS_GUARDIAN_CAPTAIN, 40),
    (FORTRESS_RAIDER, 60),
    (ATELIA_PASSIONATE_SOLDIER, 60),
];

/// Who may take the quest.
const START: &[StartRule] = &[
    (MinLevel(MIN_LEVEL), "34058-00.htm"),
    (Holds(BLACKBIRD_SEAL, 1), "34058-06.htm"),
];

/// The buttons on its pages.
const BUTTONS: &[Button] = &[
    ("34058-02.htm", Show),
    ("34058-03.htm", Show),
    ("34058-04.htm", Accept),
    (
        "34063-02.html",
        Do(
            2,
            &[
                Give(BLACKBIRD_REPORT_GLENKINCHIE, 1),
                ExpSp(9_683_068_920, 23_239_200),
                Finish,
                Tell("Q10836_DisappearedClanMember", "REPORT"),
            ],
        ),
    ),
];

/// What its NPCs say.
const TALK: &[TalkPage] = &[
    (ADOLF, Created, "34058-01.htm"),
    (ADOLF, Started, "34058-05.html"),
    (GLENKINCHIE, At(1), "34063-00.html"),
    (GLENKINCHIE, At(2), "34063-01.html"),
    (ANY, Completed, ALREADY_COMPLETED),
];

pub struct Q10837LookingForTheBlackbirdClanMember;

impl QuestScript for Q10837LookingForTheBlackbirdClanMember {
    fn id(&self) -> i32 {
        10837
    }

    fn name(&self) -> &'static str {
        "Q10837_LookingForTheBlackbirdClanMember"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10837_LookingForTheBlackbirdClanMember"
    }

    fn start_npcs(&self) -> &[i32] {
        &[ADOLF]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[ADOLF, GLENKINCHIE]
    }

    fn kill_npcs(&self) -> &[i32] {
        &[
            FORTRESS_GUARDIAN_CAPTAIN,
            FORTRESS_RAIDER,
            ATELIA_PASSIONATE_SOLDIER,
        ]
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
        if !ctx.has_qs() {
            return;
        }
        if !ctx.is_cond(1) {
            return;
        }
        let Some(&(mob, needed)) = HUNT.iter().find(|(mob, _)| *mob == ctx.npc_id) else {
            return;
        };
        let killed = ctx.get_int(&mob.to_string());
        if killed >= needed {
            return;
        }
        ctx.set_var(&mob.to_string(), (killed + 1).to_string());
        ctx.play_sound(quest_sounds::ITEMGET);
        ctx.send_npc_log_list();
        if HUNT
            .iter()
            .all(|&(mob, needed)| ctx.get_int(&mob.to_string()) >= needed)
        {
            ctx.set_cond(2, true);
        }
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        kills::log_each(ctx, 1, &HUNT.map(|(mob, _)| mob))
    }
}

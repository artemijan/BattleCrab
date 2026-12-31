//! Immortal Honor (10883) — port of
//! `dist/game/data/scripts/quests/Q10883_ImmortalHonor/`: Camille and Kain van
//! Halter felled, for Admiral Keucereus' certificate, once, from 104 while
//! Lionel's fifth test is on. F176 on the start button. F237: the step was
//! never passed, so the last button did nothing; the certificate was Settlen's
//! (47837). Waits for the two fights: neither stands anywhere yet.

use crate::game_loop::quests::tables::{
    ALREADY_COMPLETED, ANY, Button,
    Cond::{Begun, Holds, MinLevel},
    Press::{AcceptHolding, Do, Show},
    StartRule,
    Step::{ExpSp, Finish, Give, NeedLevel},
    TalkPage,
    When::{At, Completed, Created},
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use network::server_packets::quest_sounds;

const KEUCEREUS_ADMIRAL: i32 = 32548;
const CAMILLE: i32 = 26236;
const KAIN_VAN_HALTER: i32 = 26235;
const LIONEL_HUNTERS_LIST_PART_5: (i32, i64) = (47834, 1);
const MIN_LEVEL: i32 = 104;

/// "Keucereus' Certificate".
const CERTIFICATE: i32 = 47838;

/// Who may take the quest.
const START: &[StartRule] = &[
    (MinLevel(MIN_LEVEL), "32548-00.htm"),
    (Begun("Q10879_ExaltedGuideToPower"), "32548-00.htm"),
    (Holds(LIONEL_HUNTERS_LIST_PART_5.0, 1), "noItem.html"),
];

/// The buttons on its pages.
const BUTTONS: &[Button] = &[
    ("32548-02.htm", Show),
    ("32548-03.htm", Show),
    // Java's case: the page, and a start, while the hunter's list is held
    // (J, fixed: a re-press starts nothing again, nor clears the two kills).
    ("32548-04.html", AcceptHolding(LIONEL_HUNTERS_LIST_PART_5.0)),
    (
        "32548-07.html",
        Do(
            2,
            &[
                NeedLevel(MIN_LEVEL),
                Give(CERTIFICATE, 1),
                ExpSp(104_491_683_840, 1_064_491_683),
                Finish,
            ],
        ),
    ),
];

/// What its NPCs say.
const TALK: &[TalkPage] = &[
    (ANY, Created, "32548-01.htm"),
    (ANY, At(1), "32548-05.html"),
    (ANY, At(2), "32548-06.htm"),
    (ANY, Completed, ALREADY_COMPLETED),
];

pub struct Q10883ImmortalHonor;

impl QuestScript for Q10883ImmortalHonor {
    fn id(&self) -> i32 {
        10883
    }

    fn name(&self) -> &'static str {
        "Q10883_ImmortalHonor"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10883_ImmortalHonor"
    }

    fn start_npcs(&self) -> &[i32] {
        &[KEUCEREUS_ADMIRAL]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[KEUCEREUS_ADMIRAL]
    }

    fn kill_npcs(&self) -> &[i32] {
        &[CAMILLE, KAIN_VAN_HALTER]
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
        let range = ctx.world.cfg.character.alt_party_range;
        let killer = ctx.player;
        for player in ctx.players_for_each(true, false) {
            if !ctx.in_range_of_npc(player, range, true) {
                continue;
            }
            ctx.retarget(player);
            if !ctx.is_cond(1) {
                continue;
            }
            ctx.set_var(&ctx.npc_id.to_string(), "1".to_string());
            let done = [CAMILLE, KAIN_VAN_HALTER]
                .iter()
                .all(|boss| ctx.get_int(&boss.to_string()) > 0);
            // Each member's list once: the kill dispatch's tail already sends
            // the killer's while the step lasts. The last kill's full list
            // goes after the `cond` write's empty one, so the tracker keeps it.
            if done {
                let log = self.npc_log_list(ctx);
                ctx.set_cond(2, true);
                ctx.send_npc_log(&log);
            } else if player != killer {
                ctx.send_npc_log_list();
            }
            if !done {
                ctx.play_sound(quest_sounds::MIDDLE);
            }
        }
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        if !ctx.is_cond(1) {
            return Vec::new();
        }
        [CAMILLE, KAIN_VAN_HALTER]
            .into_iter()
            .map(|boss| (boss, false, ctx.get_int(&boss.to_string())))
            .collect()
    }
}

use crate::game_loop::quests::tables::{
    ALREADY_COMPLETED, ANY,
    Cond::{Begun, Holds, MinLevel},
    StartRule, TalkPage,
    When::{At, Completed, Created, Meets, Started},
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quest_kinds::kills::each_within_reach_at;
use data::enums::Faction;
use network::server_packets::quest_sounds;

const CAPTAIN_SPORCHA: i32 = 34230;
const LEONA_BLACKBIRD: i32 = 31595;
const MONSTERS: [i32; 32] = [
    23811, 23812, 23813, 23814, 23815, 23354, 23355, 23356, 23357, 23360, 23361, 23367, 23368,
    23369, 23372, 23373, 23727, 23728, 23729, 23733, 23734, 23735, 23736, 23737, 23738, 23742,
    23743, 23744, 23746, 23747, 23749, 23754,
];
const PROOF_OF_QUALIFICATION: i32 = 47839;
const LIONEL_HUNTERS_LIST_PART_4: (i32, i64) = (47829, 1);
const LEONA_CERTIFICATE: i32 = 47830;
const FP: i32 = 4500;
const MIN_LEVEL: i32 = 103;
const PROOF_OF_QUALIFICATION_NEEDED: i32 = 10000;

fn proofs_full(ctx: &QuestCtx) -> bool {
    ctx.quest_items_count(PROOF_OF_QUALIFICATION) >= i64::from(PROOF_OF_QUALIFICATION_NEEDED)
}

const START: &[StartRule] = &[
    (MinLevel(MIN_LEVEL), "34230-00.html"),
    (Begun("Q10873_ExaltedReachingAnotherLevel"), "34230-00.html"),
    (Holds(LIONEL_HUNTERS_LIST_PART_4.0, 1), "34230-00.html"),
];

const TALK: &[TalkPage] = &[
    (CAPTAIN_SPORCHA, Created, "34230-01.htm"),
    (CAPTAIN_SPORCHA, Meets(proofs_full), "34230-07.html"),
    (CAPTAIN_SPORCHA, At(1), "34230-06.html"),
    (CAPTAIN_SPORCHA, Started, "34230-07.html"),
    (LEONA_BLACKBIRD, At(1), "31595-00.html"),
    (LEONA_BLACKBIRD, At(2), "31595-01.htm"),
    (LEONA_BLACKBIRD, At(3), "31595-05.htm"),
    (ANY, Completed, ALREADY_COMPLETED),
];

pub struct Q10874AgainstTheNewEnemy;

impl QuestScript for Q10874AgainstTheNewEnemy {
    fn id(&self) -> i32 {
        10874
    }

    fn name(&self) -> &'static str {
        "Q10874_AgainstTheNewEnemy"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10874_AgainstTheNewEnemy"
    }

    fn start_npcs(&self) -> &[i32] {
        &[CAPTAIN_SPORCHA]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[CAPTAIN_SPORCHA, LEONA_BLACKBIRD]
    }

    fn kill_npcs(&self) -> &[i32] {
        &MONSTERS
    }

    fn quest_items(&self) -> &[i32] {
        &[PROOF_OF_QUALIFICATION]
    }

    fn start_rules(&self) -> &[StartRule] {
        START
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "31595-02.htm" | "34230-02.htm" | "34230-03.htm" | "34230-04.htm" => {}
            "34230-05.html" => {
                ctx.accept_quest_holding(LIONEL_HUNTERS_LIST_PART_4.0)?;
            }
            "31595-03.htm" if ctx.is_cond(2) => {
                ctx.add_faction_points(Faction::GiantTrackers, FP);
                ctx.play_sound(quest_sounds::ITEMGET);
                ctx.set_cond(3, true);
            }
            "31595-04.htm" if ctx.is_cond(2) => {
                ctx.add_faction_points(Faction::BlackbirdClan, FP);
                ctx.play_sound(quest_sounds::ITEMGET);
                ctx.set_cond(3, true);
            }
            "31595-05.htm" | "31595-05.html" if ctx.is_cond(3) => {
                return Some("31595-05.htm".to_string());
            }
            "31595-06.html" if ctx.is_cond(3) => {
                ctx.take_items(PROOF_OF_QUALIFICATION, -1);
                ctx.give_items(LEONA_CERTIFICATE, 1);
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
        // The range check ignores height. The step moves on only from level
        // 103: who dropped below it with every proof moves on at the first kill
        // after regaining it.
        each_within_reach_at(ctx, 1, |ctx| {
            let given = !proofs_full(ctx) && ctx.roll(100) < 90;
            if given {
                ctx.give_items(PROOF_OF_QUALIFICATION, 1);
                ctx.play_sound(quest_sounds::ITEMGET);
            }
            if proofs_full(ctx) && ctx.player_level() >= MIN_LEVEL {
                ctx.set_cond(2, true);
            }
        });
    }
}

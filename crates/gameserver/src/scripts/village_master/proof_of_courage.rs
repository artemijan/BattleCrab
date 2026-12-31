use crate::game_loop::quests::{QuestCtx, QuestScript};
use data::model::class_names::class_level;

const COURAGE: [(i32, &[i32]); 6] = [
    (32146, &[125, 126]),
    (32147, &[19, 22, 26, 29]),
    (32150, &[45, 47]),
    (32153, &[1, 4, 7, 11, 15]),
    (32157, &[54, 56]),
    (32160, &[32, 35, 39, 42]),
];
const COURAGE_NPCS: [i32; 6] = [32146, 32147, 32150, 32153, 32157, 32160];

const JUSTICE: [(i32, &[i32]); 8] = [
    (30505, &[46, 48, 51, 52]),
    (30504, &[55, 57]),
    (30288, &[2, 3, 5, 6, 8, 9]),
    (30297, &[33, 34, 36, 37, 40, 41, 43]),
    (30158, &[27, 28, 30]),
    (30155, &[20, 21, 23, 24]),
    (30289, &[12, 13, 14, 16, 17]),
    (32196, &[127, 128, 129, 130]),
];
const JUSTICE_NPCS: [i32; 8] = [30505, 30504, 30288, 30297, 30158, 30155, 30289, 32196];

const JUSTICE_ITEM: i32 = 17822;

fn serves(list: &[(i32, &[i32])], npc_id: i32, class_id: i32) -> bool {
    list.iter()
        .any(|(npc, classes)| *npc == npc_id && classes.contains(&class_id))
}

pub struct ProofOfCourage;

impl QuestScript for ProofOfCourage {
    fn id(&self) -> i32 {
        -1
    }

    fn name(&self) -> &'static str {
        "ProofOfCourage"
    }

    fn html_dir(&self) -> &'static str {
        "village_master/ProofOfCourage"
    }

    fn start_npcs(&self) -> &[i32] {
        &COURAGE_NPCS
    }

    fn talk_npcs(&self) -> &[i32] {
        &COURAGE_NPCS
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        let class_id = ctx.player_class_id();
        if class_level(class_id) == 0 {
            return Some(format!("{}-noclass.html", ctx.npc_id));
        }
        if !serves(&COURAGE, ctx.npc_id, class_id) {
            return Some(format!("{}-no.html", ctx.npc_id));
        }
        ctx.show_multisell(717);
        None
    }
}

pub struct ProofOfJustice;

impl QuestScript for ProofOfJustice {
    fn id(&self) -> i32 {
        -1
    }

    fn name(&self) -> &'static str {
        "ProofOfJustice"
    }

    fn html_dir(&self) -> &'static str {
        "village_master/ProofOfJustice"
    }

    fn start_npcs(&self) -> &[i32] {
        &JUSTICE_NPCS
    }

    fn talk_npcs(&self) -> &[i32] {
        &JUSTICE_NPCS
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        let class_id = ctx.player_class_id();
        if class_level(class_id) < 2 {
            return Some(format!("{}-noclass.html", ctx.npc_id));
        }
        if ctx.quest_items_count(JUSTICE_ITEM) == 0 {
            return Some(format!("{}-noitem.html", ctx.npc_id));
        }
        if !serves(&JUSTICE, ctx.npc_id, class_id) {
            return Some(format!("{}-no.html", ctx.npc_id));
        }
        ctx.show_multisell(718);
        None
    }
}

use crate::game_loop::quests::{QuestCtx, QuestScript};

pub struct ShadowWeapons;

const COUPON_D: i32 = 8869;
const COUPON_C: i32 = 8870;

const NPCS: &[i32] = &[
    30037, 30066, 30070, 30109, 30115, 30120, 30174, 30175, 30176, 30187, 30191, 30195, 30288,
    30289, 30290, 30297, 30373, 30462, 30474, 30498, 30499, 30500, 30503, 30504, 30505, 30511,
    30512, 30513, 30595, 30676, 30677, 30681, 30685, 30687, 30689, 30694, 30699, 30704, 30845,
    30847, 30849, 30854, 30857, 30862, 30865, 30894, 30897, 30900, 30905, 30910, 30913, 31269,
    31272, 31276, 31285, 31288, 31314, 31317, 31321, 31324, 31326, 31328, 31331, 31334, 31336,
    31958, 31961, 31965, 31968, 31974, 31977, 31996, 32092, 32093, 32094, 32095, 32096, 32097,
    32098, 32193, 32196, 32199, 32202, 32205, 32206, 32213, 32214, 32221, 32222, 32229, 32230,
    32233, 32234,
];

impl QuestScript for ShadowWeapons {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "ShadowWeapons"
    }
    fn html_dir(&self) -> &'static str {
        "custom/ShadowWeapons"
    }
    fn start_npcs(&self) -> &[i32] {
        NPCS
    }
    fn talk_npcs(&self) -> &[i32] {
        NPCS
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        let has_d = ctx.quest_items_count(COUPON_D) > 0;
        let has_c = ctx.quest_items_count(COUPON_C) > 0;
        Some(
            match (has_d, has_c) {
                (true, true) => "exchange_both.html",
                (true, false) => "exchange_d.html",
                (false, true) => "exchange_c.html",
                (false, false) => "exchange_no.html",
            }
            .to_string(),
        )
    }
}

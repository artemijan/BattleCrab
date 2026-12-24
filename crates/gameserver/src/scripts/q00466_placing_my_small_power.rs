//! Placing My Small Power (466) — port of
//! `dist/game/data/scripts/quests/Q00466_PlacingMySmallPower/`: Asterios'
//! daily from 90. Noeti Mimilead wants what the Fairy Settlement's large
//! cocoons and the fairies out of them leave, for the recipe of Timiniel's
//! Tonic, and five tonics made from it. F216.

use crate::game_loop::quests::{QuestCtx, QuestScript, QuestType};
use crate::model::quest::state;
use crate::network::server_packets::quest_sounds;

const QUEST_NAME: &str = "Q00466_PlacingMySmallPower";

const ASTERIOS: i32 = 30154;
const NOETI_MIMILEAD: i32 = 32895;
const LARGE_CONTAMINATED_COCOON: i32 = 19394;
const FAIRY_WING: i32 = 17597;
const COCOON_FRAGMENT: i32 = 17598;
const KIMERIANS_BREATH: i32 = 17599;
const TIMINIELS_TONIC: i32 = 17596;
const TONIC_RECIPE: i32 = 17603;
const CERTIFICATE_OF_PROMISE: i32 = 30384;
const NEEDED: i64 = 5;
const MIN_LEVEL: i32 = 90;

pub struct Q00466PlacingMySmallPower;

/// What a monster leaves, and how often in a hundred: the cocoon itself, the
/// fairies out of it, or the enraged ones of a powerful attack.
fn ingredient(npc_id: i32) -> (i32, i32) {
    match npc_id {
        LARGE_CONTAMINATED_COCOON => (COCOON_FRAGMENT, 7),
        22870 | 22878 | 22886 | 22894 | 22902 => (KIMERIANS_BREATH, 12),
        _ => (FAIRY_WING, 10),
    }
}

impl QuestScript for Q00466PlacingMySmallPower {
    fn id(&self) -> i32 {
        466
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00466_PlacingMySmallPower"
    }
    fn start_npcs(&self) -> &[i32] {
        &[ASTERIOS]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[ASTERIOS, NOETI_MIMILEAD]
    }
    #[rustfmt::skip]
    fn kill_npcs(&self) -> &[i32] {
        &[
            LARGE_CONTAMINATED_COCOON,
            22863, 22864, 22867, 22875, 22883, 22891, 22899, 22907,
            22870, 22878, 22886, 22894, 22902,
        ]
    }
    fn quest_items(&self) -> &[i32] {
        &[
            FAIRY_WING,
            COCOON_FRAGMENT,
            KIMERIANS_BREATH,
            TIMINIELS_TONIC,
            TONIC_RECIPE,
        ]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL).then(|| "30154-00.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "30154-02.htm" => {}
            "32895-02.html" if ctx.is_cond(1) => {}
            "30154-03.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "32895-03.html" if ctx.is_cond(1) => ctx.set_cond(2, true),
            "30154-05.html" if ctx.is_cond(5) => {
                ctx.give_items(CERTIFICATE_OF_PROMISE, 1);
                ctx.exit_quest_type(QuestType::Daily, true);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if ctx.is_completed() && ctx.npc_id == ASTERIOS {
            if !ctx.is_now_available() {
                return Some("30154-00a.htm".to_string());
            }
            ctx.set_state(state::CREATED);
            if let Some(refusal) = self.start_condition_html(ctx) {
                return Some(refusal);
            }
        }
        let page = match (ctx.npc_id, ctx.cond()) {
            (ASTERIOS, _) if ctx.is_created() => "30154-01.htm",
            (ASTERIOS, 5) => "30154-05a.html",
            (ASTERIOS, _) => "30154-04.html",
            (_, 1) => "32895-01.html",
            (_, 2) => "32895-04.html",
            (_, 3) => {
                ctx.give_items(TONIC_RECIPE, 1);
                ctx.set_cond(4, true);
                "32895-05.html"
            }
            (_, 4) if ctx.quest_items_count(TIMINIELS_TONIC) < NEEDED => "32895-06.html",
            (_, 4) => {
                // Java's `setCond(5)`, without the sound.
                ctx.set_cond(5, false);
                "32895-07.html"
            }
            (_, 5) => "32895-07.html",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.is_cond(2) {
            return;
        }
        let (item, chance) = ingredient(ctx.npc_id);
        if ctx.quest_items_count(item) < NEEDED && ctx.roll(100) < chance {
            ctx.give_items(item, 1);
            ctx.play_sound(quest_sounds::ITEMGET);
        }
        if [COCOON_FRAGMENT, FAIRY_WING, KIMERIANS_BREATH]
            .iter()
            .all(|&item| ctx.quest_items_count(item) >= NEEDED)
        {
            ctx.set_cond(3, true);
        }
    }
}

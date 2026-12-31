use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quest_kinds::kills::{self, PartyDrop};
use commons::util::lookup;

const RADIA: i32 = 30088;
const RALFORD: i32 = 30165;
const VARAN: i32 = 30294;
const CORPSE_SPIDER: i32 = 23307;
const EXPLOSIVE_SPIDER: i32 = 23308;
const ARMOR_FRAGMENT: i32 = 36551;
const ACCESSORY_GEM: i32 = 36556;
const MYSTERIOUS_CLOTH: i32 = 7076;
const SKEIN_OF_YARN: i32 = 7161;
const SPINNERET: i32 = 7528;
const MIN_LEVEL: i32 = 85;
const SPINNERET_COUNT: i64 = 10;
const ARMOR_FRAGMENT_COUNT: i64 = 420;
const ACCESSORY_GEM_COUNT: i64 = 750;

const DROPS: &[PartyDrop] = &[PartyDrop {
    from: &[CORPSE_SPIDER, EXPLOSIVE_SPIDER],
    cond: 4,
    item: SPINNERET,
    needed: SPINNERET_COUNT,
    odds: Some((1, 2)),
}];

const MATERIALS: [(i32, i64); 2] = [
    (ARMOR_FRAGMENT, ARMOR_FRAGMENT_COUNT),
    (ACCESSORY_GEM, ACCESSORY_GEM_COUNT),
];

const RALFORD_PAGES: [(i32, &str); 4] = [
    (3, "30165-01.html"),
    (4, "30165-03.html"),
    (5, "30165-04.html"),
    (6, "30165-06.html"),
];

pub struct Q00034InSearchOfCloth;

impl QuestScript for Q00034InSearchOfCloth {
    fn id(&self) -> i32 {
        34
    }
    fn name(&self) -> &'static str {
        "Q00034_InSearchOfCloth"
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00034_InSearchOfCloth"
    }
    fn start_npcs(&self) -> &[i32] {
        &[RADIA]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[RADIA, RALFORD, VARAN]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[CORPSE_SPIDER, EXPLOSIVE_SPIDER]
    }
    fn quest_items(&self) -> &[i32] {
        &[SKEIN_OF_YARN, SPINNERET]
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let cond = ctx.cond();
        let html = match ctx.npc_id {
            RADIA => {
                if ctx.is_created() {
                    if ctx.player_level() >= MIN_LEVEL {
                        "30088-01.htm".to_string()
                    } else {
                        "30088-02.html".to_string()
                    }
                } else if ctx.is_completed() {
                    ctx.already_completed_html()
                } else {
                    match cond {
                        1 => "30088-04.html".to_string(),
                        2 => "30088-05.html".to_string(),
                        3 => "30088-07.html".to_string(),
                        6 if ctx.holds_each(&MATERIALS) => "30088-08.html".to_string(),
                        6 => "30088-09.html".to_string(),
                        _ => ctx.no_quest_html(),
                    }
                }
            }
            VARAN if ctx.is_started() => match cond {
                1 => "30294-01.html".to_string(),
                2 => "30294-03.html".to_string(),
                _ => ctx.no_quest_html(),
            },
            RALFORD if ctx.is_started() => {
                lookup(&RALFORD_PAGES, cond).map_or_else(|| ctx.no_quest_html(), str::to_string)
            }
            _ => ctx.no_quest_html(),
        };
        Some(html)
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "30088-03.htm" => {
                if ctx.is_created() {
                    if ctx.player_level() < MIN_LEVEL {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "30294-02.html" => ctx.set_cond(2, true),
            "30088-06.html" => ctx.set_cond(3, true),
            "30165-02.html" => ctx.set_cond(4, true),
            "30165-05.html" => {
                if ctx.quest_items_count(SPINNERET) < SPINNERET_COUNT {
                    return Some(ctx.no_quest_html());
                }
                ctx.take_items(SPINNERET, SPINNERET_COUNT);
                ctx.give_items(SKEIN_OF_YARN, 1);
                ctx.set_cond(6, true);
            }
            "30088-10.html" => {
                if ctx.holds_each(&MATERIALS) && ctx.quest_items_count(SKEIN_OF_YARN) > 0 {
                    ctx.take_items(SKEIN_OF_YARN, 1);
                    ctx.take_items(ARMOR_FRAGMENT, ARMOR_FRAGMENT_COUNT);
                    ctx.take_items(ACCESSORY_GEM, ACCESSORY_GEM_COUNT);
                    ctx.give_items(MYSTERIOUS_CLOTH, 1);
                    ctx.exit_quest(false, true);
                } else {
                    return Some("30088-11.html".to_string());
                }
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        kills::collect_for_one(ctx, DROPS);
    }
}

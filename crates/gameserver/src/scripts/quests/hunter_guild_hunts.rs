use crate::game_loop::quests::tables::DONE_FOR_TODAY;
use crate::game_loop::quests::{QuestCtx, QuestScript, QuestType};
use crate::scripts::quest_kinds::kills::{self, Reach};
use data::enums::Faction;

const ARCTURUS: i32 = 34267;
const COLIN: i32 = 30703;
const MIN_LEVEL: i32 = 85;

pub struct HunterGuildHunt {
    id: i32,
    name: &'static str,
    html_dir: &'static str,
    bosses: &'static [i32],
    amity: i32,
    points: i32,
}

#[rustfmt::skip]
pub const Q00666: HunterGuildHunt = HunterGuildHunt {
    id: 666,
    name: "Q00666_HunterGuildMembersKnowledge",
    html_dir: "quests/Q00666_HunterGuildMembersKnowledge",
    bosses: &[
        25932, 25875, 25879, 26077, 26078,
        26079, 26080, 26081, 26082, 26011,
        26012, 26013, 26014, 26015, 26016,
        25944, 3477, 25696, 25697, 25698,
        26000, 26001, 26002, 26003, 26004,
        26005, 3479, 25933, 26055, 26056,
        26057, 26058, 26059, 26060, 25989,
        25990, 25991, 25992, 25993, 25994,
        25943, 26066, 26067, 26068, 26069,
        26070, 26071, 3481, 25937, 25902,
        3473, 25886, 25887, 25888, 25978,
        25979, 25980, 25981, 25982, 25983,
        25967, 25968, 25969, 25970, 25971,
        25972,
    ],
    amity: 1,
    points: 150,
};

pub const Q00668: HunterGuildHunt = HunterGuildHunt {
    id: 668,
    name: "Q00668_ABattleWithTheGiants",
    html_dir: "quests/Q00668_ABattleWithTheGiants",
    bosses: &[29305, 26143, 26148, 26157, 26152],
    amity: 1,
    points: 150,
};

pub const Q00669: HunterGuildHunt = HunterGuildHunt {
    id: 669,
    name: "Q00669_DesperateFightWithTheDragons",
    html_dir: "quests/Q00669_DesperateFightWithTheDragons",
    bosses: &[29240, 29317, 29068, 29028],
    amity: 2,
    points: 200,
};

pub const Q00670: HunterGuildHunt = HunterGuildHunt {
    id: 670,
    name: "Q00670_DefeatingTheLordOfSeed",
    html_dir: "quests/Q00670_DefeatingTheLordOfSeed",
    bosses: &[29251, 29163, 29236, 29196],
    amity: 2,
    points: 100,
};

pub const Q00671: HunterGuildHunt = HunterGuildHunt {
    id: 671,
    name: "Q00671_PathToFindingThePast",
    html_dir: "quests/Q00671_PathToFindingThePast",
    bosses: &[
        23689, 23683, 26124, 24071, 23653, 23654, 23655, 23656, 23657, 23658, 23659, 23660, 23661,
        23662, 23663, 23664,
    ],
    amity: 3,
    points: 100,
};

pub const Q00672: HunterGuildHunt = HunterGuildHunt {
    id: 672,
    name: "Q00672_ArchenemyEmbryo",
    html_dir: "quests/Q00672_ArchenemyEmbryo",
    bosses: &[26124, 26236],
    amity: 4,
    points: 150,
};

pub const Q00673: HunterGuildHunt = HunterGuildHunt {
    id: 673,
    name: "Q00673_BelethAmbition",
    html_dir: "quests/Q00673_BelethAmbition",
    bosses: &[29218, 29250, 26249],
    amity: 3,
    points: 100,
};

impl QuestScript for HunterGuildHunt {
    fn id(&self) -> i32 {
        self.id
    }
    fn name(&self) -> &'static str {
        self.name
    }
    fn html_dir(&self) -> &'static str {
        self.html_dir
    }
    fn start_npcs(&self) -> &[i32] {
        &[ARCTURUS, COLIN]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[ARCTURUS, COLIN]
    }
    fn kill_npcs(&self) -> &[i32] {
        self.bosses
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL || !ctx.faction_trusts(Faction::HuntersGuild, self.amity))
            .then(|| "34267-00.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "30703-02.htm" | "30703-03.htm" | "34267-02.htm" | "34267-03.htm" => {}
            "30703-04.htm" | "34267-04.htm" => {
                ctx.accept_quest()?;
            }
            "30703-07.html" | "34267-07.html" if ctx.is_cond(2) => {
                ctx.add_faction_points(Faction::HuntersGuild, self.points);
                ctx.exit_quest_type(QuestType::Daily, true);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if let Some(answer) = ctx.done_today(DONE_FOR_TODAY) {
            return Some(answer);
        }
        let npc = ctx.npc_id;
        Some(if ctx.is_created() {
            format!("{npc}-01.htm")
        } else if ctx.is_cond(1) {
            format!("{npc}-05.html")
        } else {
            format!("{npc}-06.html")
        })
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        kills::advance_party_near(ctx, false, Reach::Centres);
    }
}

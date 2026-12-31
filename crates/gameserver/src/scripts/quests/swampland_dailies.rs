use crate::game_loop::quests::tables::DONE_FOR_TODAY;
use crate::game_loop::quests::{QuestCtx, QuestScript, QuestType};
use crate::scripts::{
    quests::altar_and_fairy_missions, quests::q00563_basic_mission_bloody_swampland,
};
use commons::number::ToNumber;
use data::item_data::ADENA_ID;

const LAPATHIA: i32 = 34414;
const VOLLODOS: i32 = 30137;
const NEEDED: i32 = 100;
const KILL_COUNT: &str = "KillCount";

pub struct SwamplandDaily {
    id: i32,
    pub name: &'static str,
    html_dir: &'static str,
    npc: [i32; 1],
    monsters: &'static [i32],
    trophy: [i32; 1],
    levels: (i32, i32),
    after: Option<&'static str>,
    mission: &'static str,
    exp: i64,
    sp: i64,
    adena: i64,
    log: (i32, i32),
}

pub const Q00581: SwamplandDaily = SwamplandDaily {
    id: 581,
    name: "Q00581_ThePurificationRitual",
    html_dir: "quests/Q00581_ThePurificationRitual",
    npc: [LAPATHIA],
    monsters: &[23174, 23175, 23177, 23179],
    trophy: [48377],
    levels: (85, 95),
    after: None,
    mission: altar_and_fairy_missions::ALTAR_OF_EVIL,
    exp: 231_860_550,
    sp: 231_840,
    adena: 505_080,
    log: (58102, 58104),
};

pub const Q00582: SwamplandDaily = SwamplandDaily {
    id: 582,
    name: "Q00582_WashBloodWithBlood",
    html_dir: "quests/Q00582_WashBloodWithBlood",
    npc: [LAPATHIA],
    monsters: &[23176, 23178, 23180, 23179],
    trophy: [48378],
    levels: (85, 95),
    after: Some(Q00581.name),
    mission: altar_and_fairy_missions::ALTAR_OF_EVIL,
    exp: 231_860_550,
    sp: 231_840,
    adena: 505_080,
    log: (58202, 58204),
};

pub const Q00583: SwamplandDaily = SwamplandDaily {
    id: 583,
    name: "Q00583_MeaningOfSurvival",
    html_dir: "quests/Q00583_MeaningOfSurvival",
    npc: [VOLLODOS],
    monsters: &[23162, 23163, 23166, 23167, 23171],
    trophy: [48379],
    levels: (86, 96),
    after: None,
    mission: q00563_basic_mission_bloody_swampland::QUEST_NAME,
    exp: 284_703_720,
    sp: 284_700,
    adena: 512_370,
    log: (58302, 58304),
};

pub const Q00584: SwamplandDaily = SwamplandDaily {
    id: 584,
    name: "Q00584_NeverSayGoodBye",
    html_dir: "quests/Q00584_NeverSayGoodBye",
    npc: [VOLLODOS],
    monsters: &[23164, 23168, 23169, 23170, 23172],
    trophy: [48380],
    levels: (86, 96),
    after: Some(Q00583.name),
    mission: q00563_basic_mission_bloody_swampland::QUEST_NAME,
    exp: 284_703_720,
    sp: 284_700,
    adena: 512_370,
    log: (58402, 58404),
};

impl QuestScript for SwamplandDaily {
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
        &self.npc
    }
    fn talk_npcs(&self) -> &[i32] {
        &self.npc
    }
    fn kill_npcs(&self) -> &[i32] {
        self.monsters
    }
    fn quest_items(&self) -> &[i32] {
        &self.trophy
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        let level = ctx.player_level();
        if level < self.levels.0 || level > self.levels.1 {
            return Some(ctx.no_quest_html());
        }
        self.after
            .is_some_and(|quest| !ctx.other_quest_completed(quest))
            .then(|| format!("{}-08.htm", self.npc[0]))
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event.strip_prefix(&format!("{}-", self.npc[0]))? {
            "01.htm" | "02.htm" | "07.html" => {}
            "03.htm" => {
                ctx.accept_quest()?;
            }
            "05.html"
                if ctx.is_cond(2) && ctx.quest_items_count(self.trophy[0]) >= NEEDED.into() =>
            {
                ctx.add_exp_and_sp(self.exp, self.sp);
                ctx.reward_items(ADENA_ID, self.adena);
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
        let page = if ctx.is_created() {
            "00.htm"
        } else if ctx.is_cond(1) {
            "03.htm"
        } else if ctx.other_quest_cond(self.mission) > 0 {
            "04.html"
        } else {
            "06.html"
        };
        Some(format!("{}-{page}", self.npc[0]))
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.retarget_random_party_member(1, 3) {
            return;
        }
        let trophy = self.trophy[0];
        ctx.give_item_randomly(trophy, 1, NEEDED.into(), 1.0, true);
        // The stored count stops one short: the last kill is the one that comes
        // with the last trophy.
        let kills = ctx.get_int(KILL_COUNT) + 1;
        if kills < NEEDED {
            ctx.set_var(KILL_COUNT, kills.to_string());
        } else if ctx.quest_items_count(trophy) >= NEEDED.into() {
            ctx.set_cond(2, true);
        }
        ctx.send_npc_log_list();
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        if !ctx.is_cond(1) {
            return Vec::new();
        }
        let trophies = ctx.quest_items_count(self.trophy[0]).to_i32();
        let kills = ctx.get_int(KILL_COUNT);
        vec![(self.log.0, true, trophies), (self.log.1, true, kills)]
    }
}

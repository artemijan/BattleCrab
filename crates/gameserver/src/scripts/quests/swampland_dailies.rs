//! The dailies of the Altar of Evil and the Bloody Swampland (581–584) —
//! port of `Q00581_ThePurificationRitual`, `Q00582_WashBloodWithBlood`,
//! `Q00583_MeaningOfSurvival` and `Q00584_NeverSayGoodBye` in
//! `dist/game/data/scripts/quests/`, the same script four times: a hundred
//! kills and a hundred trophies for Lapathia or Vollodos. Penny's missions
//! 562 and 563 each want a pair of them.
//!
//! F176 on the start buttons. F212: "I'll check the Adventure Guild's
//! mission" answered nothing, the reward page thanked at any step, and a
//! party's kill could fall to a member who had finished.

use crate::game_loop::quests::{QuestCtx, QuestScript, QuestType};
use crate::scripts::{
    quests::altar_and_fairy_missions, quests::q00563_basic_mission_bloody_swampland,
};
use data::item_data::ADENA_ID;
use data::model::quest::state;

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
    /// The quest that comes first.
    after: Option<&'static str>,
    /// Penny's mission that this is part of.
    mission: &'static str,
    exp: i64,
    sp: i64,
    adena: i64,
    /// `NpcStringId`s of the trophies and the kills.
    log: (i32, i32),
}

pub const Q00581: SwamplandDaily = SwamplandDaily {
    id: 581,
    name: "Q00581_ThePurificationRitual",
    html_dir: "quests/Q00581_ThePurificationRitual",
    npc: [LAPATHIA],
    monsters: &[
        23174, // Arbitor of Darkness
        23175, // Altar of Evil Spirit Offering Box
        23177, // Dartanion
        23179, // Dimensional Rifter
    ],
    trophy: [48377], // Traces of Evil Spirit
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
    monsters: &[
        23176, // Mutated Cerberos
        23178, // Insane Phions
        23180, // Hellgate Fighting Dog
        23179, // Dimensional Rifter
    ],
    trophy: [48378], // Monster Fragment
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
    monsters: &[
        23162, // Corpse Devourer
        23163, // Corpse Absorber
        23166, // Contaminated Rotten Root
        23167, // Decayed Spore
        23171, // Corpse Collector
    ],
    trophy: [48379], // Putrefied Extracts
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
    monsters: &[
        23164, // Corpse Shredder
        23168, // Swamp Tracker
        23169, // Swamp Assassin
        23170, // Swamp Watcher
        23172, // Delegate of Blood
    ],
    trophy: [48380], // Rotten Blood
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
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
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
        if ctx.is_completed() {
            if !ctx.is_now_available() {
                return Some(ctx.already_completed_daily_html());
            }
            ctx.set_state(state::CREATED);
            if let Some(refusal) = self.start_condition_html(ctx) {
                return Some(refusal);
            }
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
        // The count stops one short: the last kill is the one that comes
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
        let trophies = ctx.quest_items_count(self.trophy[0]) as i32;
        let kills = ctx.get_int(KILL_COUNT);
        vec![(self.log.0, true, trophies), (self.log.1, true, kills)]
    }
}

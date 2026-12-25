//! The Fairy Settlement's dailies (585, 586, 773, 774) — port of
//! `Q00585_CantGoAgainstTheTime`, `Q00586_MutatedCreatures`,
//! `Q00773_ToCalmTheFlood` and `Q00774_DreamingOfPeace` in
//! `dist/game/data/scripts/quests/`. The first two and the last are one
//! script; Penny's missions 565 and 566 each want a pair of the four.
//!
//! F176 on the start buttons. F213: 585, 586 and 774 paid at any step.

use crate::game_loop::quests::{QuestCtx, QuestScript, QuestType};
use crate::scripts::quests::q00749_ties_with_the_guardians as q749;
use data::model::quest::state;
use network::server_packets::quest_sounds;

const FAIRY_CITIZEN: i32 = 32921;
const NERUPA: i32 = 30370;
const KILL_COUNT: &str = "KillCount";
/// `NpcStringId.DEFEAT_THE_VIOLENT_MONSTERS`.
const DEFEAT_THE_VIOLENT_MONSTERS: i32 = 77405;

pub struct FairyDaily {
    id: i32,
    pub name: &'static str,
    html_dir: &'static str,
    npc: [i32; 1],
    levels: (i32, i32),
    refusal: &'static str,
    monsters: &'static [i32],
    /// What the monsters drop; without it the kills are counted.
    trophy: &'static [i32],
    needed: i32,
    adena: i64,
    exp: i64,
    sp: i64,
}

#[rustfmt::skip]
pub const Q00585: FairyDaily = FairyDaily {
    id: 585,
    name: "Q00585_CantGoAgainstTheTime",
    html_dir: "quests/Q00585_CantGoAgainstTheTime",
    npc: [FAIRY_CITIZEN],
    levels: (88, 98),
    refusal: "nolevel.html",
    // Warrior, Rogue, Knight, Satyr Wizard, Summoner, Witch, each
    monsters: &[
        22866, 22874, 22882, 22890, 22898, 22906, // Imperfect
        22865, 22873, 22881, 22889, 22897, 22905, // Mature
        22864, 22872, 22880, 22888, 22896, 22904, // Wicked
        19400, // Cocoon Destroyer
    ],
    trophy: &[48381], // Traces of Mutation
    needed: 100,
    adena: 536_520,
    exp: 429_526_470,
    sp: 429_510,
};

pub const Q00586: FairyDaily = FairyDaily {
    id: 586,
    name: "Q00586_MutatedCreatures",
    html_dir: "quests/Q00586_MutatedCreatures",
    npc: [NERUPA],
    levels: (90, 100),
    refusal: "nolevel.html",
    monsters: &[19294],
    trophy: &[48382], // Cocoon Destroyer Shell
    needed: 25,
    adena: 559_020,
    exp: 646_727_130,
    sp: 646_710,
};

#[rustfmt::skip]
pub const Q00774: FairyDaily = FairyDaily {
    id: 774,
    name: "Q00774_DreamingOfPeace",
    html_dir: "quests/Q00774_DreamingOfPeace",
    npc: [NERUPA],
    levels: (90, 100),
    refusal: "30370-00.htm",
    // Violent, Brutal, Fully Enraged, Slightly Enraged, each
    monsters: &[
        22867, 22868, 22869, 22870, // Fairy Warrior
        22875, 22876, 22877, 22878, // Fairy Rogue
        22883, 22884, 22885, 22886, // Fairy Knight
        22891, 22892, 22893, 22894, // Satyr Wizard
        22899, 22900, 22901, 22902, // Satyr Summoner
        22907, 22908, 22909, 22910, // Satyr Witch
        23763, 23765, 23767, 23769, 23771, 23773, // Enraged ones
    ],
    trophy: &[],
    needed: 300,
    adena: 559_020,
    exp: 646_727_130,
    sp: 646_710,
};

impl QuestScript for FairyDaily {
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
        self.trophy
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        let level = ctx.player_level();
        (level < self.levels.0 || level > self.levels.1).then(|| self.refusal.to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event.strip_prefix(&format!("{}-", self.npc[0]))? {
            "02.htm" | "03.htm" => {}
            "04.htm" => {
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "07.html" if ctx.is_cond(2) => {
                ctx.give_adena(self.adena, true);
                ctx.add_exp_and_sp(self.exp, self.sp);
                ctx.exit_quest_type(QuestType::Daily, true);
                // F217: Rafini's pages name 774 too.
                if self.id == 774 {
                    ctx.with_other_quest(q749::QUEST_NAME, q749::issue_solved);
                }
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
            "01.htm"
        } else if ctx.is_cond(1) {
            "05.html"
        } else {
            "06.html"
        };
        Some(format!("{}-{page}", self.npc[0]))
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.is_cond(1) {
            return;
        }
        if let [trophy] = *self.trophy {
            if ctx.give_item_randomly(trophy, 1, self.needed.into(), 1.0, true) {
                ctx.set_cond(2, true);
            }
            return;
        }
        let range = ctx.world.cfg.character.alt_party_range;
        if !ctx.in_range_of_npc(ctx.player, range, true) {
            return;
        }
        let kills = ctx.get_int(KILL_COUNT) + 1;
        ctx.set_var(KILL_COUNT, kills.to_string());
        if kills >= self.needed {
            ctx.set_cond(2, true);
        } else {
            ctx.play_sound(quest_sounds::ITEMGET);
        }
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        let kills = ctx.get_int(KILL_COUNT);
        if !ctx.is_cond(1) || kills == 0 {
            return Vec::new();
        }
        vec![(DEFEAT_THE_VIOLENT_MONSTERS, true, kills)]
    }
}

pub const TO_CALM_THE_FLOOD: &str = "Q00773_ToCalmTheFlood";
#[rustfmt::skip]
const FLOODED: [i32; 18] = [
    // Plain, Violent, Brutal, each: Fairy Warrior, Rogue, Knight
    22863, 22867, 22868, 22871, 22875, 22876, 22879, 22883, 22884,
    // and Satyr Wizard, Summoner, Witch
    22887, 22891, 22892, 22895, 22899, 22900, 22903, 22907, 22908,
];
const FIRST_SATYR: i32 = 22887;
/// The names the window counts under, which are also in the variables'.
const FAIRY: i32 = 19705;
const SATYR: i32 = 19706;
const FLOOD_NEEDED: i32 = 200;
const FLOOD_RANGE: i32 = 1000;

pub struct Q00773ToCalmTheFlood;

impl QuestScript for Q00773ToCalmTheFlood {
    fn id(&self) -> i32 {
        773
    }
    fn name(&self) -> &'static str {
        TO_CALM_THE_FLOOD
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00773_ToCalmTheFlood"
    }
    fn start_npcs(&self) -> &[i32] {
        &[FAIRY_CITIZEN]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[FAIRY_CITIZEN]
    }
    fn kill_npcs(&self) -> &[i32] {
        &FLOODED
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (!(88..=98).contains(&ctx.player_level()))
            .then(|| "fairy_civilian_quest_q0773_02.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "fairy_civilian_quest_q0773_03.htm" | "fairy_civilian_quest_q0773_04.htm" => {}
            "fairy_civilian_quest_q0773_05.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "fairy_civilian_quest_q0773_10.htm" if ctx.is_cond(2) => {
                if ctx.player_level() < 88 {
                    return Some(ctx.no_quest_level_reward_html());
                }
                ctx.exit_quest_type(QuestType::Daily, true);
                ctx.give_adena(1_448_604, true);
                ctx.add_exp_and_sp(429_526_470, 429_510);
                ctx.with_other_quest(q749::QUEST_NAME, q749::issue_solved);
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
        let number = if ctx.is_created() {
            1
        } else if ctx.is_cond(1) {
            6
        } else {
            7
        };
        Some(format!("fairy_civilian_quest_q0773_{number:02}.htm"))
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let kin = if ctx.npc_id < FIRST_SATYR {
            FAIRY
        } else {
            SATYR
        };
        for player in ctx.players_for_each(true, false) {
            ctx.retarget(player);
            if !ctx.is_cond(1) || !ctx.in_range_of_npc(player, FLOOD_RANGE, true) {
                continue;
            }
            let var = format!("killed_{kin}");
            let kills = ctx.get_int(&var);
            if kills < FLOOD_NEEDED {
                ctx.set_var(&var, (kills + 1).to_string());
                ctx.play_sound(quest_sounds::ITEMGET);
            }
            if [FAIRY, SATYR]
                .iter()
                .all(|kin| ctx.get_int(&format!("killed_{kin}")) >= FLOOD_NEEDED)
            {
                ctx.set_cond(2, true);
            } else {
                ctx.send_npc_log_list();
            }
        }
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        if !ctx.is_cond(1) {
            return Vec::new();
        }
        [FAIRY, SATYR]
            .map(|kin| (kin, false, ctx.get_int(&format!("killed_{kin}"))))
            .to_vec()
    }

    fn on_login(&self, ctx: &mut QuestCtx) {
        ctx.send_npc_log_list();
    }
}

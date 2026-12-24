//! Penny's special missions against raid bosses (571–574, 576) — port of
//! `Q00571_SpecialMissionProofOfUnityFieldRaid`,
//! `Q00572_SpecialMissionProofOfCourageFieldRaid`,
//! `Q00573_SpecialMissionProofOfStrengthFieldRaid`,
//! `Q00574_SpecialMissionNornilsGarden` and
//! `Q00576_SpecialMissionDefeatSpezion` in
//! `dist/game/data/scripts/quests/`: five field bosses by the player's own
//! hand, or one boss with the party.
//!
//! F176 on the start buttons. F213: the reward button paid at any step;
//! 571 and 572 showed who had outgrown their amity the refusal page and
//! started all the same; and 574's first click on the next day said "no
//! quest".

use crate::game_loop::character::faction::Faction;
use crate::game_loop::quests::{QuestCtx, QuestScript, QuestType};
use crate::model::quest::state;
use crate::network::server_packets::quest_sounds;

const PENNY: i32 = 34413;
const KILL_COUNT: &str = "KillCount";

pub struct BossMission {
    id: i32,
    name: &'static str,
    html_dir: &'static str,
    bosses: &'static [i32],
    /// How many of them.
    needed: i32,
    /// The `NpcStringId` the kills are counted under; 0 for a single boss,
    /// whose kill counts for the party.
    log: i32,
    levels: (i32, i32),
    /// Adventure Guild amity.
    amity: i32,
    kind: QuestType,
    scroll: Option<i32>,
    exp: i64,
    sp: i64,
    points: i32,
}

#[rustfmt::skip]
pub const Q00571: BossMission = BossMission {
    id: 571,
    name: "Q00571_SpecialMissionProofOfUnityFieldRaid",
    html_dir: "quests/Q00571_SpecialMissionProofOfUnityFieldRaid",
    bosses: &[
        25944, // Earth Terakan
        25932, // Transformed: Dartanion
        // Altar of Evil: Gagia, Fardune, Harsia, Bedukel, Rumilla, Sasia
        26011, 26012, 26013, 26014, 26015, 26016,
        // Gludio: Laum, Minotaur, Sarga, Hogliff, Artarot, Centaur
        26077, 26078, 26079, 26080, 26081, 26082,
    ],
    needed: 5,
    log: 57104,
    levels: (86, 88),
    amity: 1,
    kind: QuestType::Daily,
    scroll: None,
    exp: 569_407_440,
    sp: 569_400,
    points: 220,
};

#[rustfmt::skip]
pub const Q00572: BossMission = BossMission {
    id: 572,
    name: "Q00572_SpecialMissionProofOfCourageFieldRaid",
    html_dir: "quests/Q00572_SpecialMissionProofOfCourageFieldRaid",
    bosses: &[
        // Orc Barracks: four Amden and two Nerva Orcs
        26000, 26001, 26002, 26003, 26004, 26005,
        25943, // Wind Cassius
        // Elven Village: clones and embryos
        25989, 25990, 25991, 25992, 25993, 25994,
        // Fairy Settlement: Ekidna's Statues
        26055, 26056, 26057, 26058, 26059, 26060,
    ],
    needed: 5,
    log: 57204,
    levels: (88, 92),
    amity: 3,
    kind: QuestType::Daily,
    scroll: None,
    exp: 859_052_940,
    sp: 859_020,
    points: 240,
};

#[rustfmt::skip]
pub const Q00573: BossMission = BossMission {
    id: 573,
    name: "Q00573_SpecialMissionProofOfStrengthFieldRaid",
    html_dir: "quests/Q00573_SpecialMissionProofOfStrengthFieldRaid",
    bosses: &[
        25943, // Wind Cassius
        // Elven Village: clones and embryos
        25989, 25990, 25991, 25992, 25993, 25994,
        // Fairy Settlement: Ekidna's Statues
        26055, 26056, 26057, 26058, 26059, 26060,
        // Garden of Beasts: Radium, Typheron, Timarga, Tycepton, Tiverga, Supercium
        26066, 26067, 26068, 26069, 26070, 26071,
    ],
    needed: 5,
    log: 57304,
    levels: (92, 95),
    amity: 5,
    kind: QuestType::Daily,
    scroll: None,
    exp: 1_946_405_580,
    sp: 1_946_400,
    points: 260,
};

pub const Q00574: BossMission = BossMission {
    id: 574,
    name: "Q00574_SpecialMissionNornilsGarden",
    html_dir: "quests/Q00574_SpecialMissionNornilsGarden",
    bosses: &[25901], // Spicula Zero
    needed: 1,
    log: 0,
    levels: (93, 96),
    amity: 5,
    kind: QuestType::Daily,
    scroll: Some(39503), // Nornil's Cave
    exp: 1_193_302_530,
    sp: 1_193_280,
    points: 130,
};

pub const Q00576: BossMission = BossMission {
    id: 576,
    name: "Q00576_SpecialMissionDefeatSpezion",
    html_dir: "quests/Q00576_SpecialMissionDefeatSpezion",
    bosses: &[25779], // Spezion
    needed: 1,
    log: 0,
    levels: (90, 94),
    amity: 4,
    kind: QuestType::OneTime,
    scroll: Some(39500), // Prison of Darkness
    exp: 646_727_130,
    sp: 646_710,
    points: 125,
};

impl QuestScript for BossMission {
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
        &[PENNY]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[PENNY]
    }
    fn kill_npcs(&self) -> &[i32] {
        self.bosses
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        let level = ctx.player_level();
        (level < self.levels.0
            || level > self.levels.1
            || ctx.faction_level(Faction::AdventureGuild) < self.amity)
            .then(|| "34413-00.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "34413-02.htm" | "34413-03.htm" => Some(event.to_string()),
            "select_mission" | "34413-04.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
                Some("34413-04.htm".to_string())
            }
            "34413-07.html" if ctx.is_cond(2) => {
                if let Some(scroll) = self.scroll {
                    ctx.give_items(scroll, 1);
                }
                ctx.add_exp_and_sp(self.exp, self.sp);
                ctx.add_faction_points(Faction::AdventureGuild, self.points);
                ctx.exit_quest_type(self.kind, true);
                Some(event.to_string())
            }
            _ => None,
        }
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if ctx.is_completed() {
            if self.kind != QuestType::Daily {
                return Some(ctx.already_completed_html());
            }
            if !ctx.is_now_available() {
                return Some(ctx.already_completed_daily_html());
            }
            ctx.set_state(state::CREATED);
            if let Some(refusal) = self.start_condition_html(ctx) {
                return Some(refusal);
            }
        }
        let page = if ctx.is_created() {
            "34413-01.htm"
        } else if ctx.is_cond(1) {
            "34413-05.html"
        } else {
            "34413-06.html"
        };
        Some(page.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let range = ctx.world.cfg.character.alt_party_range;
        for player in ctx.players_for_each(self.log == 0, false) {
            ctx.retarget(player);
            if !ctx.is_cond(1) || !ctx.in_range_of_npc(player, range, true) {
                continue;
            }
            if self.log == 0 {
                // 574/576: the one kill finishes the step.
                ctx.set_cond(2, true);
                continue;
            }
            let kills = ctx.get_int(KILL_COUNT) + 1;
            ctx.set_var(KILL_COUNT, kills.to_string());
            if kills >= self.needed {
                ctx.set_cond(2, true);
                continue;
            }
            ctx.play_sound(quest_sounds::ITEMGET);
            // 571–573 `sendNpcLogList(killer)` below the count.
            ctx.send_npc_log_list();
        }
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        let kills = ctx.get_int(KILL_COUNT);
        if !ctx.is_cond(1) || kills == 0 {
            return Vec::new();
        }
        vec![(self.log, true, kills)]
    }
}

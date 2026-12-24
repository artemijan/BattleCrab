//! The Hunters Guild's daily hunts (666, 668–673) — port of
//! `Q00666_HunterGuildMembersKnowledge`, `Q00668_ABattleWithTheGiants`,
//! `Q00669_DesperateFightWithTheDragons`, `Q00670_DefeatingTheLordOfSeed`,
//! `Q00671_PathToFindingThePast`, `Q00672_ArchenemyEmbryo` and
//! `Q00673_BelethAmbition` in `dist/game/data/scripts/quests/`, the same
//! script seven times: from 85 and a level of amity, Arcturus or Colin asks
//! for any one of a list of bosses, which the whole party in range is
//! credited with.
//!
//! F176 on the start buttons. F211: the reward button paid at any cond; on
//! the next day 666, 668 and 669 answered the first click with "no quest";
//! and 672 went by 673's id, so the client could not tell the two apart.

use crate::game_loop::character::faction::Faction;
use crate::game_loop::quests::{QuestCtx, QuestScript, QuestType};
use crate::model::quest::state;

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
    // Raid bosses of 86 to 97.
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
    bosses: &[
        29305, // Helios
        26143, // Ramona
        26148, // Enhanced Mimir
        26157, // Enhanced Harnak's Wraith
        26152, // Enhanced Core
    ],
    amity: 1,
    points: 150,
};

pub const Q00669: HunterGuildHunt = HunterGuildHunt {
    id: 669,
    name: "Q00669_DesperateFightWithTheDragons",
    html_dir: "quests/Q00669_DesperateFightWithTheDragons",
    bosses: &[
        29240, // Lindvior (Altar of Sacrifice)
        29317, // Lindvior
        29068, // Antharas
        29028, // Valakas
    ],
    amity: 2,
    points: 200,
};

pub const Q00670: HunterGuildHunt = HunterGuildHunt {
    id: 670,
    name: "Q00670_DefeatingTheLordOfSeed",
    html_dir: "quests/Q00670_DefeatingTheLordOfSeed",
    bosses: &[
        29251, // Ekimus
        29163, // Tiat
        29236, // Tauti
        29196, // Istina
    ],
    amity: 2,
    points: 100,
};

pub const Q00671: HunterGuildHunt = HunterGuildHunt {
    id: 671,
    name: "Q00671_PathToFindingThePast",
    html_dir: "quests/Q00671_PathToFindingThePast",
    bosses: &[
        23689, // Freya (Mystic Tavern)
        23683, // Seal Archangel (Mystic Tavern)
        26124, // Kelbim (Mystic Tavern)
        24071, // Kain van Halter (Mystic Tavern)
        23653, // The Ashen Shadow unit commanders
        23654, 23655, 23656, 23657, 23658, 23659, 23660, 23661, 23662, 23663, 23664,
    ],
    amity: 3,
    points: 100,
};

pub const Q00672: HunterGuildHunt = HunterGuildHunt {
    id: 672,
    name: "Q00672_ArchenemyEmbryo",
    html_dir: "quests/Q00672_ArchenemyEmbryo",
    bosses: &[
        26124, // Kelbim
        26236, // Camille
    ],
    amity: 4,
    points: 150,
};

pub const Q00673: HunterGuildHunt = HunterGuildHunt {
    id: 673,
    name: "Q00673_BelethAmbition",
    html_dir: "quests/Q00673_BelethAmbition",
    bosses: &[
        29218, // Balok
        29250, // Beleth
        26249, // Darion
    ],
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
        (ctx.player_level() < MIN_LEVEL || ctx.faction_level(Faction::HuntersGuild) < self.amity)
            .then(|| "34267-00.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "30703-02.htm" | "30703-03.htm" | "34267-02.htm" | "34267-03.htm" => {}
            "30703-04.htm" | "34267-04.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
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
        if ctx.is_completed() {
            if !ctx.is_now_available() {
                return Some(ctx.already_completed_daily_html());
            }
            ctx.set_state(state::CREATED);
            if let Some(refusal) = self.start_condition_html(ctx) {
                return Some(refusal);
            }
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
        let range = ctx.world.cfg.character.alt_party_range;
        for player in ctx.players_for_each(true, false) {
            ctx.retarget(player);
            if ctx.is_cond(1) && ctx.in_range_of_npc(player, range, true) {
                ctx.set_cond(2, true);
            }
        }
    }
}

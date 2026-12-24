//! The Kartia Researcher's dailies (494–499) — port of
//! `Q00494_IncarnationOfGreedZellakaGroup`,
//! `Q00495_IncarnationOfJealousyPellineGroup`,
//! `Q00496_IncarnationOfGluttonyKaliosGroup`,
//! `Q00497_IncarnationOfGreedZellakaSolo`,
//! `Q00498_IncarnationOfJealousyPellineSolo` and
//! `Q00499_IncarnationOfGluttonyKaliosSolo` in
//! `dist/game/data/scripts/quests/`: the boss of one Kartia's Labyrinth.
//!
//! F176 on the start buttons. F214: the kill counted only when a player
//! struck the last blow, and in the labyrinth Adolph and the rest often do:
//! here it counts for who is in there, in a party's within the party range.
//! And a level gained on the way, which the labyrinth's own exp can bring,
//! cost the reward of who was then too high, though the page speaks of a
//! level too low.

use crate::game_loop::quests::{QuestCtx, QuestScript, QuestType};
use crate::model::quest::state;

const KARTIA_RESEARCHER: i32 = 33647;

pub struct Incarnation {
    id: i32,
    pub name: &'static str,
    html_dir: &'static str,
    boss: [i32; 1],
    levels: (i32, i32),
    /// The box for the kill.
    reward: i32,
    party: bool,
}

pub const Q00494: Incarnation = Incarnation {
    id: 494,
    name: "Q00494_IncarnationOfGreedZellakaGroup",
    html_dir: "quests/Q00494_IncarnationOfGreedZellakaGroup",
    boss: [25882],
    levels: (85, 89),
    reward: 34927,
    party: true,
};

pub const Q00495: Incarnation = Incarnation {
    id: 495,
    name: "Q00495_IncarnationOfJealousyPellineGroup",
    html_dir: "quests/Q00495_IncarnationOfJealousyPellineGroup",
    boss: [25883],
    levels: (90, 94),
    reward: 34928,
    party: true,
};

pub const Q00496: Incarnation = Incarnation {
    id: 496,
    name: "Q00496_IncarnationOfGluttonyKaliosGroup",
    html_dir: "quests/Q00496_IncarnationOfGluttonyKaliosGroup",
    boss: [25884],
    levels: (95, 99),
    reward: 34929,
    party: true,
};

pub const Q00497: Incarnation = Incarnation {
    id: 497,
    name: "Q00497_IncarnationOfGreedZellakaSolo",
    html_dir: "quests/Q00497_IncarnationOfGreedZellakaSolo",
    boss: [19253],
    levels: (85, 89),
    reward: 34930,
    party: false,
};

pub const Q00498: Incarnation = Incarnation {
    id: 498,
    name: "Q00498_IncarnationOfJealousyPellineSolo",
    html_dir: "quests/Q00498_IncarnationOfJealousyPellineSolo",
    boss: [19254],
    levels: (90, 94),
    reward: 34931,
    party: false,
};

pub const Q00499: Incarnation = Incarnation {
    id: 499,
    name: "Q00499_IncarnationOfGluttonyKaliosSolo",
    html_dir: "quests/Q00499_IncarnationOfGluttonyKaliosSolo",
    boss: [19255],
    levels: (95, 99),
    reward: 34932,
    party: false,
};

impl QuestScript for Incarnation {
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
        &[KARTIA_RESEARCHER]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[KARTIA_RESEARCHER]
    }
    fn creature_death_npcs(&self) -> &[i32] {
        &self.boss
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        let level = ctx.player_level();
        (level < self.levels.0 || level > self.levels.1).then(|| "33647-00.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "33647-02.htm" => {}
            "33647-03.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "33647-06.html" if ctx.is_cond(2) => {
                ctx.reward_items(self.reward, 1);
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
                return Some("33647-07.html".to_string());
            }
            ctx.set_state(state::CREATED);
            if let Some(refusal) = self.start_condition_html(ctx) {
                return Some(refusal);
            }
        }
        let page = match ctx.cond() {
            _ if ctx.is_created() => "33647-01.htm",
            1 => "33647-04.html",
            _ if ctx.player_level() < self.levels.0 => "33647-00a.html",
            _ => "33647-05.html",
        };
        Some(page.to_string())
    }

    fn on_creature_death(&self, ctx: &mut QuestCtx, _killer: i32) {
        let world = ctx.npc_instance();
        let range = ctx.world.cfg.character.alt_party_range;
        for player in ctx.instance_players(world) {
            if self.party && !ctx.in_range_of_npc(player, range, true) {
                continue;
            }
            ctx.retarget(player);
            if ctx.has_qs() && ctx.is_cond(1) {
                ctx.set_cond(2, true);
            }
        }
    }
}

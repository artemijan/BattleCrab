//! The logic of 10420 The Varka Silenos Supporters and 10425 The Ketra Orc
//! Supporters, which differ only in their data.
//!
//! The NPC has a non-Ertheia of one class group kill a hundred each of
//! Embryo's backup shooters and wizards. Each of the camp's monsters killed
//! calls one up to avenge it, a wizard for the casters and a shooter for
//! the rest, until that hundred is done.
//!
//! The pages are named `<npc id>-<page>`; the level and class refusal is a
//! field, as the two camps' pages for it do not match.

use super::quest_kinds::talk;
use super::quests::q10751_winds_of_fate_encounters::ERTHEIA;
use crate::game_loop::quests::{QuestCtx, QuestScript};
use network::server_packets::quest_sounds;

const MIN_LEVEL: i32 = 76;
const NEEDED: i32 = 100;
const YOU_DARE_INTERFERE_WITH_EMBRYO: i32 = 1802372;

/// Whether the player's level is outside 76 up to `max_level` (no cap when
/// `None`): the level gate of these two quests and of the commander
/// assassinations ([`super::commander_assassination`]).
pub(super) fn wrong_level(ctx: &QuestCtx, max_level: Option<i32>) -> bool {
    match max_level {
        Some(max) => ctx.cond_level(MIN_LEVEL, max, "").is_some(),
        None => ctx.player_level() < MIN_LEVEL,
    }
}

/// `onTalk` here and in [`super::commander_assassination`]: `<npc>-01.htm`
/// to offer, `<npc>-05.html` while cond 1, `<npc>-06.html` after.
pub(super) fn talk(ctx: &mut QuestCtx, npc: i32) -> Option<String> {
    talk::by_cond(
        ctx,
        &format!("{npc}-01.htm"),
        &format!("{npc}-05.html"),
        &format!("{npc}-06.html"),
    )
}

fn counter(embryo: i32) -> String {
    format!("KillCount_{embryo}")
}

/// What differs between the two quests.
pub(super) struct EmbryoSupporters {
    pub id: i32,
    pub name: &'static str,
    pub html_dir: &'static str,
    /// The start and talk NPC; its id also prefixes every page.
    pub npc: i32,
    /// Embryo's backup, the two kills the quest counts.
    pub embryo_shooter: i32,
    pub embryo_wizard: i32,
    /// The casters: each calls up a backup wizard.
    pub wizard_monsters: &'static [i32],
    /// Every kill the quest hears of: the rest call up a backup shooter.
    pub kill_npcs: &'static [i32],
    /// The category the player's class must be in.
    pub class_group: &'static str,
    /// The level cap of the start and of the exp; the Varka quest has none.
    pub max_level: Option<i32>,
    /// The page for a player of the wrong class group or level.
    pub refusal: &'static str,
}

impl EmbryoSupporters {
    fn page(&self, page: &str) -> String {
        format!("{}-{page}", self.npc)
    }

    fn wrong_level(&self, ctx: &QuestCtx) -> bool {
        wrong_level(ctx, self.max_level)
    }
}

impl QuestScript for EmbryoSupporters {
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
        std::slice::from_ref(&self.npc)
    }
    fn talk_npcs(&self) -> &[i32] {
        std::slice::from_ref(&self.npc)
    }
    fn kill_npcs(&self) -> &[i32] {
        self.kill_npcs
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.player_race() == ERTHEIA {
            return Some(self.page("09.html"));
        }
        let refused = !ctx.is_in_category(self.class_group) || self.wrong_level(ctx);
        refused.then(|| self.refusal.to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event.strip_prefix(&self.page(""))? {
            "02.htm" | "03.htm" => {}
            "04.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "07.html" if ctx.is_started() && ctx.is_cond(2) => {
                ctx.exit_quest(false, true);
                ctx.give_story_quest_reward();
                if !self.wrong_level(ctx) {
                    ctx.add_exp_and_sp(492760460, 5519);
                }
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        talk(ctx, self.npc)
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.has_qs() || !ctx.is_started() || !ctx.is_cond(1) {
            return;
        }
        let npc_id = ctx.npc_id;
        if npc_id == self.embryo_shooter || npc_id == self.embryo_wizard {
            let key = counter(npc_id);
            let killed = ctx.get_int(&key);
            if killed < NEEDED {
                ctx.set_var(&key, (killed + 1).to_string());
                ctx.play_sound(quest_sounds::ITEMGET);
            }
            if ctx.get_int(&counter(self.embryo_shooter)) >= NEEDED
                && ctx.get_int(&counter(self.embryo_wizard)) >= NEEDED
            {
                ctx.set_cond(2, true);
            }
            return;
        }
        let embryo = if self.wizard_monsters.contains(&npc_id) {
            self.embryo_wizard
        } else {
            self.embryo_shooter
        };
        if ctx.get_int(&counter(embryo)) >= NEEDED {
            return;
        }
        let Some(at) = ctx.npc_location(ctx.npc) else {
            return;
        };
        let player = ctx.player;
        if let Some(spawned) = ctx.add_spawn(embryo, at, false, 60_000, 0) {
            ctx.npc_attack_player_desire(spawned, player);
            ctx.npc_say_of(spawned, YOU_DARE_INTERFERE_WITH_EMBRYO);
        }
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        if !ctx.has_qs() || !ctx.is_started() || !ctx.is_cond(1) {
            return Vec::new();
        }
        [self.embryo_shooter, self.embryo_wizard]
            .iter()
            .map(|&e| (e, false, ctx.get_int(&counter(e))))
            .collect()
    }
}

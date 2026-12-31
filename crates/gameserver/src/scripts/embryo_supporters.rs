use super::quest_kinds::{kills, talk};
use super::quests::q10751_winds_of_fate_encounters::ERTHEIA;
use crate::game_loop::quests::{QuestCtx, QuestScript};

const MIN_LEVEL: i32 = 76;
const NEEDED: i32 = 100;
const YOU_DARE_INTERFERE_WITH_EMBRYO: i32 = 1_802_372;

/// Whether the player's level is outside 76 to `max_level`; `None` is no cap.
pub(super) fn wrong_level(ctx: &QuestCtx, max_level: Option<i32>) -> bool {
    match max_level {
        Some(max) => ctx.cond_level(MIN_LEVEL, max, "").is_some(),
        None => ctx.player_level() < MIN_LEVEL,
    }
}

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

pub(super) struct EmbryoSupporters {
    pub id: i32,
    pub name: &'static str,
    pub html_dir: &'static str,
    pub npc: i32,
    pub embryo_shooter: i32,
    pub embryo_wizard: i32,
    pub wizard_monsters: &'static [i32],
    /// Every monster the quest listens to; those not in `wizard_monsters` call
    /// up a backup shooter.
    pub kill_npcs: &'static [i32],
    pub class_group: &'static str,
    /// `None`: no level cap on the start or the exp.
    pub max_level: Option<i32>,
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
        let exp = (!self.wrong_level(ctx)).then_some((492_760_460, 5519));
        talk::press_story(ctx, self.npc, event, exp)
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
            kills::count_up_to(ctx, &counter(npc_id), NEEDED);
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
        let monsters = [self.embryo_shooter, self.embryo_wizard];
        kills::log_counted(ctx, 1, "KillCount_", &monsters)
    }
}

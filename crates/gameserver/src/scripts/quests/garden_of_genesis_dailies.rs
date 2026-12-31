use crate::game_loop::quests::{QuestCtx, QuestScript, QuestType};
use crate::scripts::quest_kinds::kills;

const CERTIFICATE_OF_LIFE: i32 = 30385;
const MIN_LEVEL: i32 = 90;

pub struct GardenDaily {
    id: i32,
    name: &'static str,
    html_dir: &'static str,
    npc: [i32; 1],
    monsters: &'static [i32],
    needed: i32,
    too_low: &'static str,
    done_today: &'static str,
    reminder: &'static str,
}

pub const Q00468: GardenDaily = GardenDaily {
    id: 468,
    name: "Q00468_BeLostInTheMysteriousScent",
    html_dir: "quests/Q00468_BeLostInTheMysteriousScent",
    npc: [33032],
    monsters: &[22958, 22959, 22962, 22960],
    needed: 10,
    // The datapack has no such page, so nothing shows while the quest still
    // lists red at the NPC.
    too_low: "32892-00a.html",
    done_today: "32892-00.html",
    reminder: "04.html",
};

pub const Q00469: GardenDaily = GardenDaily {
    id: 469,
    name: "Q00469_SuspiciousGardener",
    html_dir: "quests/Q00469_SuspiciousGardener",
    npc: [33031],
    monsters: &[22964],
    needed: 30,
    too_low: "no_level.html",
    done_today: "33031-04.html",
    reminder: "07.html",
};

impl QuestScript for GardenDaily {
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

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL).then(|| self.too_low.to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event.strip_prefix(&format!("{}-", self.npc[0]))? {
            "02.htm" => {}
            "03.htm" => {
                ctx.accept_quest()?;
            }
            "06.html" if ctx.is_cond(2) => {
                ctx.give_items(CERTIFICATE_OF_LIFE, 2);
                ctx.exit_quest_type(QuestType::Daily, true);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if let Some(answer) = ctx.done_today(self.done_today) {
            return Some(answer);
        }
        let page = if ctx.is_created() {
            "01.htm"
        } else if ctx.is_cond(1) {
            self.reminder
        } else {
            "05.html"
        };
        Some(format!("{}-{page}", self.npc[0]))
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        kills::advance_by_one_of(ctx, 1, (self.monsters, self.needed), true);
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        if !ctx.is_cond(1) {
            return Vec::new();
        }
        self.monsters
            .iter()
            .map(|&id| (id, false, ctx.get_int(&id.to_string())))
            .collect()
    }
}

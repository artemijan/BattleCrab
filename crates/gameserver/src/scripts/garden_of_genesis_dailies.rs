//! The Garden of Genesis' dailies from 90 (468, 469) — port of
//! `Q00468_BeLostInTheMysteriousScent` and `Q00469_SuspiciousGardener` in
//! `dist/game/data/scripts/quests/`: Selina's and Horpina's, for two
//! Certificates of Life each. F217.

use crate::game_loop::quests::{QuestCtx, QuestScript, QuestType};
use crate::model::quest::state;
use crate::network::server_packets::quest_sounds;

const CERTIFICATE_OF_LIFE: i32 = 30385;
const MIN_LEVEL: i32 = 90;

pub struct GardenDaily {
    id: i32,
    name: &'static str,
    html_dir: &'static str,
    npc: [i32; 1],
    monsters: &'static [i32],
    /// Of each monster.
    needed: i32,
    /// Below the level.
    too_low: &'static str,
    done_today: &'static str,
    /// Asked again at cond 1.
    reminder: &'static str,
}

pub const Q00468: GardenDaily = GardenDaily {
    id: 468,
    name: "Q00468_BeLostInTheMysteriousScent",
    html_dir: "quests/Q00468_BeLostInTheMysteriousScent",
    npc: [33032], // Selina
    // Moon Garden Manager, Garden Protector, Garden Commander, Moon Gardener
    monsters: &[22958, 22959, 22962, 22960],
    needed: 10,
    // Not in the datapack: as in Java, the missing page shows nothing (the
    // quest still lists red at the NPC).
    too_low: "32892-00a.html",
    done_today: "32892-00.html",
    reminder: "04.html",
};

pub const Q00469: GardenDaily = GardenDaily {
    id: 469,
    name: "Q00469_SuspiciousGardener",
    html_dir: "quests/Q00469_SuspiciousGardener",
    npc: [33031],       // Horpina
    monsters: &[22964], // Apherus Lookout, Bewildered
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
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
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
        if ctx.is_completed() {
            if !ctx.is_now_available() {
                return Some(self.done_today.to_string());
            }
            ctx.set_state(state::CREATED);
            if let Some(refusal) = self.start_condition_html(ctx) {
                return Some(refusal);
            }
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
        if !ctx.retarget_random_party_member(1, 3) {
            return;
        }
        let key = ctx.npc_id.to_string();
        let kills = ctx.get_int(&key);
        if kills < self.needed {
            ctx.set_var(&key, (kills + 1).to_string());
            ctx.play_sound(quest_sounds::ITEMGET);
        }
        ctx.send_npc_log_list();
        if self
            .monsters
            .iter()
            .all(|id| ctx.get_int(&id.to_string()) >= self.needed)
        {
            ctx.set_cond(2, true);
        }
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

use crate::game_loop::quests::{QuestCtx, QuestScript};
use network::server_packets::quest_sounds;

const MIN_LEVEL: i32 = 85;

pub(in crate::scripts) struct DragonJewel {
    pub id: i32,
    pub name: &'static str,
    pub html_dir: &'static str,
    pub npc: i32,
    pub dragon: i32,
    /// The crystal the NPC hands over, then the same filled with the
    /// dragon's energy.
    pub crystals: [i32; 2],
    pub jewel: i32,
    pub stone: i32,
}

impl DragonJewel {
    fn page(&self, page: &str) -> String {
        format!("{}-{page}", self.npc)
    }
}

impl QuestScript for DragonJewel {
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
        std::slice::from_ref(&self.dragon)
    }

    fn quest_items(&self) -> &[i32] {
        &self.crystals
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.player_level() < MIN_LEVEL {
            Some(self.page("02.html"))
        } else if ctx.quest_items_count(self.stone) <= 0 {
            Some(self.page("04.html"))
        } else {
            None
        }
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() || self.start_condition_html(ctx).is_some() {
            return None;
        }
        let [empty_crystal, _] = self.crystals;
        match event.strip_prefix(&self.page(""))? {
            "05.htm" | "06.htm" => {}
            "07.html" => {
                if ctx.is_created() {
                    ctx.start_quest();
                    ctx.give_items(empty_crystal, 1);
                }
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if ctx.is_completed() {
            return Some(self.page("03.html"));
        }
        let [empty_crystal, _] = self.crystals;
        let page = match (ctx.npc_id, ctx.cond()) {
            (_, _) if ctx.is_created() => "01.htm",
            (_, 1) if ctx.is_started() => {
                if ctx.quest_items_count(empty_crystal) > 0 {
                    "08.html"
                } else {
                    ctx.give_items(empty_crystal, 1);
                    "09.html"
                }
            }
            (_, 2) if ctx.is_started() => {
                ctx.give_items(self.jewel, 1);
                ctx.play_sound(quest_sounds::ITEMGET);
                ctx.exit_quest(false, true);
                "10.html"
            }
            _ => return Some(ctx.no_quest_html()),
        };
        Some(self.page(page))
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let [empty_crystal, filled_crystal] = self.crystals;
        let range = ctx.world.cfg.character.alt_party_range;
        for player in ctx.players_for_each(true, true) {
            if !ctx.check_if_in_range(player, range, false) {
                continue;
            }
            ctx.retarget(player);
            if ctx.is_cond(1) {
                ctx.take_items(empty_crystal, -1);
                ctx.give_items(filled_crystal, 1);
                ctx.play_sound(quest_sounds::ITEMGET);
                ctx.set_cond(2, true);
            }
        }
    }
}

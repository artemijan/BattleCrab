use crate::game_loop::quests::tables::{
    ALREADY_COMPLETED, ANY, TalkPage,
    When::{At, Completed, Created, Started},
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use network::server_packets::quest_sounds;

const RESED: i32 = 33974;
const MIN_LEVEL: i32 = 99;
const WARP_CRYSTAL: i32 = 39597;
const NEEDED: i32 = 100;

const TALK: &[TalkPage] = &[
    (ANY, Created, "33974-01.htm"),
    (ANY, At(1), "33974-05.html"),
    (ANY, Started, "33974-06.html"),
    (ANY, Completed, ALREADY_COMPLETED),
];

pub(in crate::scripts) struct DimensionalWarp {
    pub id: i32,
    pub name: &'static str,
    pub html_dir: &'static str,
    pub mob: i32,
    pub killed_var: &'static str,
    pub previous: Option<&'static str>,
    pub reward_exp: i64,
    pub reward_item: Option<i32>,
}

impl QuestScript for DimensionalWarp {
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
        &[RESED]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[RESED]
    }

    fn kill_npcs(&self) -> &[i32] {
        std::slice::from_ref(&self.mob)
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.player_level() < MIN_LEVEL {
            return Some("33974-00.htm".to_string());
        }
        if let Some(previous) = self.previous
            && !ctx.other_quest_completed(previous)
        {
            return Some(ctx.no_quest_html());
        }
        None
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "33974-02.htm" | "33974-03.htm" => {}
            "33974-04.htm" => {
                ctx.accept_quest()?;
            }
            "33974-07.html" if ctx.is_cond(2) => {
                if ctx.player_level() < MIN_LEVEL {
                    return Some(ctx.no_quest_level_reward_html());
                }
                ctx.add_exp_and_sp(self.reward_exp, 0);
                if let Some(item) = self.reward_item {
                    ctx.give_items(item, 1);
                }
                ctx.give_items(WARP_CRYSTAL, 300);
                ctx.exit_quest(false, true);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn talk_pages(&self) -> &[TalkPage] {
        TALK
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        // One draw per party member (one when solo): each credits a random
        // member at cond 1, this one weighted 3x, if the pick is in range.
        for member in ctx.players_for_each(true, false) {
            ctx.retarget(member);
            if !ctx.retarget_random_party_member(1, 3) {
                continue;
            }
            let killed = ctx.get_int(self.killed_var) + 1;
            ctx.set_var(self.killed_var, killed.to_string());
            ctx.play_sound(quest_sounds::ITEMGET);
            if killed >= NEEDED {
                ctx.set_cond(2, true);
            }
            ctx.send_npc_log_list();
        }
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        if !ctx.is_cond(1) {
            return Vec::new();
        }
        vec![(self.mob, false, ctx.get_int(self.killed_var))]
    }
}

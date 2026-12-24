//! Don't Know, Don't Care (456) — port of
//! `dist/game/data/scripts/quests/Q00456_DontKnowDontCare/`: the essences of
//! the three leaders of the Dragon Valley, for a Separated Soul, daily, from
//! 80; a command channel of eighteen has to bring each down, and all who
//! fought may take from the corpse. F176 on the start button.

use crate::game_loop::quests::{QuestCtx, QuestScript, QuestType};
use crate::model::quest::state;
use crate::network::server_packets::quest_sounds;

const SEPARATED_SOUL: [i32; 8] = [32864, 32865, 32866, 32867, 32868, 32869, 32870, 32891];
const DRAKE_LORD_CORPSE: i32 = 32884;
const BEHEMOTH_LEADER_CORPSE: i32 = 32885;
const DRAGON_BEAST_CORPSE: i32 = 32886;
const DRAKE_LORD_ESSENCE: i32 = 17251;
const BEHEMOTH_LEADER_ESSENCE: i32 = 17252;
const DRAGON_BEAST_ESSENCE: i32 = 17253;
const MIN_PLAYERS: i32 = 18;
const MIN_LEVEL: i32 = 80;
const WEAPONS: [i32; 14] = [
    15558, 15559, 15560, 15561, 15562, 15563, 15564, 15565, 15566, 15567, 15568, 15569, 15570,
    15571,
];
const ARMOR: [i32; 17] = [
    15743, 15746, 15749, 15752, 15755, 15758, 15744, 15747, 15750, 15753, 15756, 15745, 15748,
    15751, 15754, 15757, 15759,
];
const ACCESSORIES: [i32; 3] = [15763, 15764, 15765];
const ATTRIBUTE_CRYSTALS: [i32; 6] = [9552, 9553, 9554, 9555, 9556, 9557];
const BLESSED_SCROLL_ENCHANT_WEAPON_S: i32 = 6577;
const BLESSED_SCROLL_ENCHANT_ARMOR_S: i32 = 6578;
const SCROLL_ENCHANT_WEAPON_S: i32 = 959;
const GEMSTONE_S: i32 = 2134;
const S1_RECEIVED_A_S2_ITEM_AS_A_REWARD_FROM_THE_SEPARATED_SOUL: i32 = 45650;

/// The leaders' corpses, in the order of the leaders' ids, and what is in them.
const CORPSES: [i32; 3] = [
    DRAKE_LORD_CORPSE,
    BEHEMOTH_LEADER_CORPSE,
    DRAGON_BEAST_CORPSE,
];
const ESSENCES: [i32; 3] = [
    DRAKE_LORD_ESSENCE,
    BEHEMOTH_LEADER_ESSENCE,
    DRAGON_BEAST_ESSENCE,
];
const CORPSE_MS: u64 = 300_000;
fn held(ctx: &QuestCtx) -> usize {
    ESSENCES
        .iter()
        .filter(|&&essence| ctx.quest_items_count(essence) > 0)
        .count()
}
fn reward(ctx: &mut QuestCtx) {
    fn pick(ctx: &mut QuestCtx, items: &[i32]) -> i32 {
        items[ctx.roll(items.len() as i32) as usize]
    }
    let (item, count) = match ctx.roll(10_000) {
        ..170 => (pick(ctx, &ARMOR), 1),
        170..200 => (pick(ctx, &ACCESSORIES), 1),
        200..270 => (pick(ctx, &WEAPONS), 1),
        270..325 => (BLESSED_SCROLL_ENCHANT_WEAPON_S, 1),
        325..425 => (BLESSED_SCROLL_ENCHANT_ARMOR_S, 1),
        425..925 => (pick(ctx, &ATTRIBUTE_CRYSTALS), 1),
        925..1100 => (SCROLL_ENCHANT_WEAPON_S, 1),
        _ => (GEMSTONE_S, 3),
    };
    ctx.give_items(item, count);
    let (player, name) = (ctx.player_name(), ctx.item_name(item));
    ctx.npc_say_params(
        S1_RECEIVED_A_S2_ITEM_AS_A_REWARD_FROM_THE_SEPARATED_SOUL,
        &[&player, &name],
    );
}
pub struct Q00456DontKnowDontCare;

impl QuestScript for Q00456DontKnowDontCare {
    fn id(&self) -> i32 {
        456
    }

    fn name(&self) -> &'static str {
        "Q00456_DontKnowDontCare"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q00456_DontKnowDontCare"
    }

    fn start_npcs(&self) -> &[i32] {
        &SEPARATED_SOUL
    }

    fn talk_npcs(&self) -> &[i32] {
        &[
            32864,
            32865,
            32866,
            32867,
            32868,
            32869,
            32870,
            32891,
            DRAKE_LORD_CORPSE,
            BEHEMOTH_LEADER_CORPSE,
            DRAGON_BEAST_CORPSE,
        ]
    }

    fn kill_npcs(&self) -> &[i32] {
        &[25725, 25726, 25727]
    }

    fn first_talk_npcs(&self) -> &[i32] {
        &[
            DRAKE_LORD_CORPSE,
            BEHEMOTH_LEADER_CORPSE,
            DRAGON_BEAST_CORPSE,
        ]
    }

    fn quest_items(&self) -> &[i32] {
        &ESSENCES
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL).then(|| "32864-03.html".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "32864-04.htm" | "32864-05.htm" | "32864-06.htm" => {}
            "32864-07.htm" => {
                if !ctx.is_created() || self.start_condition_html(ctx).is_some() {
                    return None;
                }
                ctx.start_quest();
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if ctx.is_completed() {
            if !ctx.is_now_available() {
                return Some("32864-02.html".to_string());
            }
            ctx.set_state(state::CREATED);
            if let Some(refusal) = self.start_condition_html(ctx) {
                return Some(refusal);
            }
        }
        let page = match (ctx.npc_id, ctx.cond()) {
            (_, _) if ctx.is_created() => "32864-01.htm",
            (_, 1) if ctx.is_started() => {
                if held(ctx) > 0 {
                    "32864-09.html"
                } else {
                    "32864-08.html"
                }
            }
            (_, 2) if ctx.is_started() && held(ctx) == 3 => {
                reward(ctx);
                ctx.exit_quest_type(QuestType::Daily, true);
                "32864-10.html"
            }
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let channel = ctx.players_for_each(true, true);
        if channel.len() < MIN_PLAYERS as usize {
            return;
        }
        let range = ctx.world.cfg.character.alt_party_range;
        let fought: Vec<i32> = ctx
            .npc_attackers()
            .into_iter()
            .filter(|&player| {
                channel.contains(&player) && ctx.check_if_in_range(player, range, true)
            })
            .collect();
        let Some(spot) = ctx.npc_location(ctx.npc) else {
            return;
        };
        if fought.is_empty() {
            return;
        }
        let corpse = CORPSES[(ctx.npc_id - 25725) as usize];
        if let Some(corpse) = ctx.add_spawn(corpse, spot, true, CORPSE_MS, 0) {
            for player in fought {
                ctx.set_npc_var_int_of(corpse, &format!("may_{player}"), 1);
            }
        }
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        let id = ctx.npc_id;
        let place = CORPSES.iter().position(|&corpse| corpse == id)?;
        let may = ctx.npc_var_int(&format!("may_{}", ctx.player)) == 1;
        if !ctx.has_qs() || !ctx.is_cond(1) || !may {
            return Some(format!("{id}-02.html"));
        }
        if ctx.quest_items_count(ESSENCES[place]) > 0 {
            return Some(format!("{id}-03.html"));
        }
        ctx.give_items(ESSENCES[place], 1);
        if held(ctx) == 3 {
            ctx.set_cond(2, true);
        } else {
            ctx.play_sound(quest_sounds::ITEMGET);
        }
        Some(format!("{id}-01.html"))
    }
}

use crate::game_loop::quests::{QuestCtx, QuestScript};
use network::server_packets::quest_sounds;

const CRONOS: i32 = 30610;
const MIMYU: i32 = 30747;
// A flute's enchant level is its hatchling's level.
const DRAGONFLUTE_OF_WIND: i32 = 3500;
const DRAGONFLUTE_OF_STAR: i32 = 3501;
const DRAGONFLUTE_OF_TWILIGHT: i32 = 3502;
const FLUTES: [i32; 3] = [
    DRAGONFLUTE_OF_WIND,
    DRAGONFLUTE_OF_STAR,
    DRAGONFLUTE_OF_TWILIGHT,
];
const FAIRY_LEAF: i32 = 4325;
const TREE_OF_WIND: i32 = 27185;
const TREE_OF_STAR: i32 = 27186;
const TREE_OF_TWILIGHT: i32 = 27187;
const TREE_OF_ABYSS: i32 = 27188;
const SOUL_OF_TREE_GUARDIAN: i32 = 27189;

const CURSE_OF_MIMYU: i32 = 4167;
const VICIOUS_POISON: i32 = 4243;
/// Level 33, not 1: the level sets the root's strength.
const DRYAD_ROOT: i32 = 1201;
const DRYAD_ROOT_LEVEL: i32 = 33;
const TREES: [i32; 4] = [TREE_OF_WIND, TREE_OF_STAR, TREE_OF_TWILIGHT, TREE_OF_ABYSS];
const DRAGON_BUGLE_OF_WIND: i32 = 4422;
const DRAGON_BUGLE_OF_STAR: i32 = 4423;
const DRAGON_BUGLE_OF_TWILIGHT: i32 = 4424;
const MIN_PLAYER_LEVEL: i32 = 45;
const MIN_HATCHLING_LEVEL: i32 = 55;
const GUARDIAN_DESPAWN_MS: u64 = 300_000;

const NS_GIVE_ME_A_FAIRY_LEAF: i32 = 42111;
const NS_WHY_DO_YOU_BOTHER_ME_AGAIN: i32 = 42112;
const NS_LEAVE_NOW_BEFORE_THE_GUARDIAN_GHOST: i32 = 42114;

/// (modulus, bit value, hits needed, taunt): a tree's bit in `memoState` is
/// unset while `memoState % modulus < value`, and drinking adds `value`.
fn tree_data(npc_id: i32) -> Option<(i32, i32, i32, i32)> {
    match npc_id {
        TREE_OF_WIND => Some((2, 1, 270, 42113)),
        TREE_OF_STAR => Some((4, 2, 400, 42115)),
        TREE_OF_TWILIGHT => Some((8, 4, 150, 42116)),
        TREE_OF_ABYSS => Some((16, 8, 270, 42117)),
        _ => None,
    }
}

fn bugle_for_flute(flute_id: i32) -> i32 {
    match flute_id {
        DRAGONFLUTE_OF_WIND => DRAGON_BUGLE_OF_WIND,
        DRAGONFLUTE_OF_STAR => DRAGON_BUGLE_OF_STAR,
        _ => DRAGON_BUGLE_OF_TWILIGHT,
    }
}

pub struct Q00421LittleWingsBigAdventure;

impl Q00421LittleWingsBigAdventure {
    fn flute_count(ctx: &QuestCtx) -> i64 {
        FLUTES.iter().map(|&id| ctx.quest_items_count(id)).sum()
    }

    fn flute_item_id(ctx: &QuestCtx) -> Option<i32> {
        FLUTES.into_iter().find(|&id| ctx.quest_items_count(id) > 0)
    }

    fn pet_matches_flute(ctx: &QuestCtx) -> bool {
        ctx.pet_control_object_id() == Some(ctx.get_int("fluteObjectId"))
    }
}

impl QuestScript for Q00421LittleWingsBigAdventure {
    fn id(&self) -> i32 {
        421
    }
    fn name(&self) -> &'static str {
        "Q00421_LittleWingsBigAdventure"
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00421_LittleWingsBigAdventure"
    }
    fn start_npcs(&self) -> &[i32] {
        &[CRONOS]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[CRONOS, MIMYU]
    }
    fn kill_npcs(&self) -> &[i32] {
        &TREES
    }
    fn attack_npcs(&self) -> &[i32] {
        &TREES
    }
    fn quest_items(&self) -> &[i32] {
        &[FAIRY_LEAF]
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        match ctx.npc_id {
            CRONOS => {
                if ctx.is_completed() {
                    return Some(ctx.already_completed_html());
                }
                if ctx.is_started() {
                    return Some("30610-07.html".to_string());
                }
                let flute_count = Self::flute_count(ctx);
                if flute_count == 0 {
                    return Some(ctx.no_quest_html());
                }
                if ctx.player_level() < MIN_PLAYER_LEVEL {
                    Some("30610-01.htm".to_string())
                } else if flute_count > 1 {
                    Some("30610-02.htm".to_string())
                } else if ctx
                    .item_enchant_level(Self::flute_item_id(ctx)?)
                    .unwrap_or(0)
                    < MIN_HATCHLING_LEVEL
                {
                    Some("30610-03.html".to_string())
                } else {
                    Some("30610-04.htm".to_string())
                }
            }
            MIMYU => match ctx.memo_state() {
                100 => {
                    ctx.set_memo_state(200);
                    Some("30747-01.html".to_string())
                }
                200 => {
                    if ctx.pet_control_object_id().is_none() {
                        Some("30747-02.html".to_string())
                    } else if !Self::pet_matches_flute(ctx) {
                        Some("30747-03.html".to_string())
                    } else {
                        Some("30747-04.html".to_string())
                    }
                }
                0 => Some("30747-07.html".to_string()),
                1..=14 => {
                    if ctx.quest_items_count(FAIRY_LEAF) > 0 {
                        Some("30747-11.html".to_string())
                    } else {
                        Some(ctx.no_quest_html())
                    }
                }
                15 => {
                    if ctx.quest_items_count(FAIRY_LEAF) > 0 {
                        return Some(ctx.no_quest_html());
                    }
                    if ctx.pet_control_object_id().is_none() {
                        Some("30747-12.html".to_string())
                    } else if Self::pet_matches_flute(ctx) {
                        ctx.set_memo_state(16);
                        Some("30747-13.html".to_string())
                    } else {
                        Some("30747-14.html".to_string())
                    }
                }
                16 => {
                    if ctx.quest_items_count(FAIRY_LEAF) > 0 {
                        return Some(ctx.no_quest_html());
                    }
                    if ctx.has_summon() {
                        return Some("30747-15.html".to_string());
                    }
                    let flute_count = Self::flute_count(ctx);
                    if flute_count > 1 {
                        return Some("30747-17.html".to_string());
                    }
                    if flute_count != 1 {
                        return Some(ctx.no_quest_html());
                    }
                    let flute_id = Self::flute_item_id(ctx)?;
                    if ctx.item_object_id(flute_id) == Some(ctx.get_int("fluteObjectId")) {
                        ctx.take_items(flute_id, -1);
                        ctx.give_items(bugle_for_flute(flute_id), 1);
                        ctx.exit_quest(true, true);
                        Some("30747-16.html".to_string())
                    } else {
                        let (npc, player) = (ctx.npc, ctx.player);
                        ctx.npc_cast(npc, player, CURSE_OF_MIMYU, 1);
                        Some("30747-18.html".to_string())
                    }
                }
                _ => Some(ctx.no_quest_html()),
            },
            _ => Some(ctx.no_quest_html()),
        }
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "30610-05.htm" => {
                if !ctx.is_created() || ctx.player_level() < MIN_PLAYER_LEVEL {
                    return None;
                }
                if Self::flute_count(ctx) != 1 {
                    return Some("30610-06.html".to_string());
                }
                let flute_id = Self::flute_item_id(ctx)?;
                if ctx.item_enchant_level(flute_id).unwrap_or(0) < MIN_HATCHLING_LEVEL {
                    return Some("30610-06.html".to_string());
                }
                ctx.start_quest();
                ctx.set_memo_state(100);
                // The rite is bound to this flute's object id: another flute of
                // the same kind is another hatchling.
                let flute_object = ctx.item_object_id(flute_id).unwrap_or(0);
                ctx.set_var("fluteObjectId", flute_object.to_string());
                Some(event.to_string())
            }
            "30747-04.html" => {
                if ctx.pet_control_object_id().is_none() {
                    Some("30747-02.html".to_string())
                } else if !Self::pet_matches_flute(ctx) {
                    Some("30747-03.html".to_string())
                } else {
                    Some(event.to_string())
                }
            }
            "30747-05.html" => {
                if ctx.pet_control_object_id().is_none() || !Self::pet_matches_flute(ctx) {
                    Some("30747-06.html".to_string())
                } else {
                    ctx.give_items(FAIRY_LEAF, 4);
                    ctx.set_cond(2, true);
                    ctx.set_memo_state(0);
                    Some(event.to_string())
                }
            }
            "30747-07.html" | "30747-08.html" | "30747-09.html" | "30747-10.html" => {
                Some(event.to_string())
            }
            _ => None,
        }
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        // The ambush needs the killer within party range of the tree, so a kill
        // from afar does not raise it.
        if tree_data(ctx.npc_id).is_none() {
            return;
        }
        let range = f64::from(ctx.world.cfg.character.alt_party_range);
        if !crate::game_loop::space::distance::within_3d(ctx.world, ctx.npc, ctx.player, range) {
            return;
        }
        for i in 0..20 {
            if let Some(guardian) = ctx.spawn_attacker(SOUL_OF_TREE_GUARDIAN, true) {
                ctx.schedule_despawn(guardian, GUARDIAN_DESPAWN_MS);
            }
            if i == 0 {
                let (npc, player) = (ctx.npc, ctx.player);
                ctx.npc_cast(npc, player, VICIOUS_POISON, 1);
            }
        }
    }

    fn on_attack(&self, ctx: &mut QuestCtx) {
        if !ctx.has_qs() || ctx.cond() != 2 {
            // The HP test comes before the roll, so a healthy tree consumes no
            // random value: keep the order.
            if ctx.npc_hp_ratio() < 0.67 && ctx.roll(100) < 30 {
                let (npc, player) = (ctx.npc, ctx.player);
                ctx.npc_cast(npc, player, VICIOUS_POISON, 1);
            }
            return;
        }
        let Some((memo_mod, memo_value, min_hits, taunt)) = tree_data(ctx.npc_id) else {
            return;
        };
        if !ctx.attack_is_summon() {
            // No HP gate here: on the quest, even a full-health tree
            // retaliates.
            if ctx.roll(100) < 30 {
                let (npc, player) = (ctx.npc, ctx.player);
                ctx.npc_cast(npc, player, VICIOUS_POISON, 1);
            }
            return;
        }
        if (ctx.memo_state() % memo_mod) >= memo_value {
            match ctx.roll(3) {
                0 => ctx.npc_say(NS_WHY_DO_YOU_BOTHER_ME_AGAIN),
                1 => ctx.npc_say(taunt),
                _ => ctx.npc_say(NS_LEAVE_NOW_BEFORE_THE_GUARDIAN_GHOST),
            }
            return;
        }
        if !Self::pet_matches_flute(ctx) {
            return;
        }
        let hits = ctx.get_int("hits") + 1;
        ctx.set_var("hits", hits.to_string());
        if hits < min_hits {
            if ctx.npc_id == TREE_OF_ABYSS && ctx.roll(100) < 2 {
                let (npc, player) = (ctx.npc, ctx.player);
                ctx.npc_cast(npc, player, DRYAD_ROOT, DRYAD_ROOT_LEVEL);
            }
            return;
        }
        if ctx.roll(100) < 2 && ctx.quest_items_count(FAIRY_LEAF) > 0 {
            ctx.npc_say(NS_GIVE_ME_A_FAIRY_LEAF);
            ctx.take_items(FAIRY_LEAF, 1);
            ctx.set_memo_state(ctx.memo_state() + memo_value);
            ctx.unset("hits");
            ctx.play_sound(quest_sounds::MIDDLE);
            if ctx.memo_state() == 15 {
                ctx.set_cond(3, false);
            }
        }
    }
}

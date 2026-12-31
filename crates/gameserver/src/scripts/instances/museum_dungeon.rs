//! Museum Dungeon (instance template 182) — port of
//! `dist/game/data/scripts/instances/MuseumDungeon/`, the instance of
//! [`crate::scripts::quests::q10542_searching_for_new_power`].
//!
//! Shannon sends the player in. On the first entry one of the four desks
//! is given the Giants' book. Entering at cond 1 makes cond 2. At cond 3 the
//! right desk hands over *The War of Gods and Giants* (cond 4) and two thieves
//! jump the player while Toyron follows. A thief takes no damage from plain
//! attacks: a skill takes half its HP and sets Toyron on it, as does a Spoil
//! cast at it from close by. The last thief's death makes cond 5.
//!
//! Gaps against Java: a plain attack's `DamageReturn` terminate is a hit for
//! 0 here, and the Spoil check matches the skill id only.

use crate::game_loop::quests::{DamageReturn, QuestCtx, QuestScript};
use crate::scripts::quests::q10542_searching_for_new_power as q10542;

// NPCs
const SHANNON: i32 = 32974;
const TOYRON: i32 = 33004;
const DESK: i32 = 33126;
const THIEF: i32 = 23121;

/// Spoil.
const SPOIL: i32 = 254;

const TEMPLATE_ID: i32 = 182;
const DAMAGE_BY_SKILL: f64 = 0.5;
const TOP_CENTER: i32 = 2;
const BOOK_VAR: &str = "book";

// NpcStringIds
const YOU_LL_NEVER_LEAVE_WITH_THAT_BOOK: i32 = 1_032_323;
const FINALLY_I_THOUGHT_I_WAS_GOING_TO_DIE_WAITING: i32 = 1_032_324;
const THIEF_SHOUT: [i32; 2] = [
    YOU_LL_NEVER_LEAVE_WITH_THAT_BOOK,
    FINALLY_I_THOUGHT_I_WAS_GOING_TO_DIE_WAITING,
];
const WHEN_DID_THEY_GET_IN_HERE: i32 = 1_032_348;
const USE_YOUR_SKILL_ATTACKS_AGAINST_THEM: i32 = 1_032_327;
const YOUR_NORMAL_ATTACKS_AREN_T_WORKING: i32 = 1_032_325;
const LOOKS_LIKE_ONLY_SKILL_BASED_ATTACKS_DAMAGE_THEM: i32 = 1_032_326;
const ENOUGH_OF_THIS_COME_AT_ME: i32 = 1_032_328;
const WATCH_OUT_YOU_ARE_BEING_ATTACKED: i32 = 1_032_322;
const SPEAK_WITH_TOYRON_IN_ORDER_TO_RETURN_TO_SHANNON: i32 = 1_803_330;

pub struct MuseumDungeon;

impl MuseumDungeon {
    /// `isInInstance(instance)`: the in-context NPC's instance, when it is a
    /// museum.
    fn museum(ctx: &QuestCtx) -> Option<i32> {
        let world = ctx.npc_instance();
        (world != 0 && ctx.instance_template(world) == TEMPLATE_ID).then_some(world)
    }

    /// Toyron (a `FriendlyNpc`) turns on `thief`, which he nicks for 1 HP.
    fn toyron_strikes(ctx: &mut QuestCtx, world: i32, thief: i32) {
        if let Some(toyron) = ctx.instance_npc(world, TOYRON) {
            ctx.npc_add_damage_hate(toyron, thief, 0.0, 9999.0);
            ctx.npc_reduce_current_hp(thief, 1.0, toyron);
        }
        ctx.set_npc_script_value_of(thief, 1);
    }
}

impl QuestScript for MuseumDungeon {
    fn id(&self) -> i32 {
        // An `InstanceScript`, not a quest.
        -1
    }
    fn name(&self) -> &'static str {
        "MuseumDungeon"
    }
    fn html_dir(&self) -> &'static str {
        "instances/MuseumDungeon"
    }
    fn start_npcs(&self) -> &[i32] {
        &[SHANNON]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[SHANNON, TOYRON]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[DESK]
    }
    fn attack_npcs(&self) -> &[i32] {
        &[THIEF]
    }
    fn skill_see_npcs(&self) -> &[i32] {
        &[THIEF]
    }
    fn damage_received_npcs(&self) -> &[i32] {
        &[THIEF]
    }
    fn creature_death_npcs(&self) -> &[i32] {
        &[THIEF]
    }
    fn instance_templates(&self) -> &[i32] {
        &[TEMPLATE_ID]
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if event == "enter_instance" {
            ctx.enter_instance(TEMPLATE_ID);
        }
        None
    }

    fn on_instance_enter(&self, ctx: &mut QuestCtx, world: i32, first_enter: bool) {
        let player = ctx.player;
        let toyron = ctx.instance_npc(world, TOYRON);
        if first_enter {
            let desks = ctx.instance_alive_npcs(world, DESK);
            if !desks.is_empty() {
                let desk = desks[ctx.roll(desks.len() as i32) as usize];
                ctx.set_npc_var_int_of(desk, BOOK_VAR, 1);
            }
            // `setCanReturnToSpawnPoint(false)`: the FriendlyNpc AI never
            // walks home anyway.
            if let Some(t) = toyron {
                ctx.npc_set_running(t);
            }
        }
        let cond = ctx
            .with_other_quest(q10542::QUEST_NAME, |qs| qs.has_qs().then(|| qs.cond()))
            .flatten();
        match cond {
            Some(1) => {
                ctx.with_other_quest(q10542::QUEST_NAME, |qs| qs.set_cond(2, true));
            }
            Some(3) => ctx.send_screen_message_npc_string(
                q10542::AMONG_THE_4_BOOKSHELVES,
                TOP_CENTER,
                4500,
            ),
            Some(4) => {
                if let Some(t) = toyron {
                    ctx.add_timer("TOYRON_FOLLOW", 1500, t, player);
                    ctx.npc_say_of(t, WHEN_DID_THEY_GET_IN_HERE);
                }
                if ctx.instance_alive_npcs(world, THIEF).is_empty() {
                    for thief in ctx.spawn_instance_group(world, "thiefs") {
                        ctx.npc_set_running(thief);
                    }
                }
            }
            _ => {}
        }
    }

    fn on_attack(&self, ctx: &mut QuestCtx) {
        if ctx.attack_skill_id().is_none() {
            ctx.send_screen_message_npc_string(
                USE_YOUR_SKILL_ATTACKS_AGAINST_THEM,
                TOP_CENTER,
                2500,
            );
        }
    }

    fn on_skill_see(&self, ctx: &mut QuestCtx, skill_id: i32, _level: i32, _targets: &[i32]) {
        let npc = ctx.npc;
        if ctx.npc_script_value() != 0
            || skill_id != SPOIL
            || ctx.player_target() != Some(npc)
            || !ctx.in_range_of_npc(ctx.player, 200, false)
        {
            return;
        }
        if let Some(world) = Self::museum(ctx) {
            Self::toyron_strikes(ctx, world, npc);
        }
    }

    fn on_damage_received(
        &self,
        ctx: &mut QuestCtx,
        attacker: i32,
        _damage: f64,
        skill: bool,
    ) -> Option<DamageReturn> {
        let npc = ctx.npc;
        let world = Self::museum(ctx)?;
        if ctx.player == 0 {
            // `onCreatureAttacked`: Toyron's blows on a marked thief.
            if ctx.npc_script_value() == 1 && attacker != 0 {
                ctx.add_timer("THIEF_DIE", 500, npc, 0);
            }
            return None;
        }
        if ctx.player_instance() != world {
            return None;
        }
        let at_cond_4 = ctx
            .with_other_quest(q10542::QUEST_NAME, |qs| qs.has_qs() && qs.is_cond(4))
            .unwrap_or(false);
        if !at_cond_4 {
            return None;
        }
        if !skill {
            return Some(DamageReturn::Terminate);
        }
        Self::toyron_strikes(ctx, world, npc);
        Some(DamageReturn::Override(
            ctx.npc_max_hp(npc) * DAMAGE_BY_SKILL,
        ))
    }

    fn on_creature_death(&self, ctx: &mut QuestCtx, _killer: i32) {
        let Some(world) = Self::museum(ctx) else {
            return;
        };
        let Some(player) = ctx.instance_first_player(world) else {
            return;
        };
        let toyron = ctx.instance_npc(world, TOYRON).unwrap_or(0);
        let last = ctx.instance_alive_npcs(world, THIEF).is_empty();
        let at_cond_4 = ctx
            .with_player_quest(player, q10542::QUEST_NAME, |qs| {
                if !qs.has_qs() || !qs.is_cond(4) {
                    return false;
                }
                if last {
                    qs.set_cond(5, true);
                    qs.send_screen_message_npc_string(
                        SPEAK_WITH_TOYRON_IN_ORDER_TO_RETURN_TO_SHANNON,
                        TOP_CENTER,
                        4500,
                    );
                } else {
                    let kills = qs.memo_state_ex(q10542::KILL_COUNT_VAR) + 1;
                    qs.set_memo_state_ex(q10542::KILL_COUNT_VAR, kills);
                    qs.send_npc_log_list();
                }
                true
            })
            .unwrap_or(false);
        if !at_cond_4 {
            return;
        }
        if last {
            ctx.cancel_timer("TOYRON_MSG_1", toyron, player);
            ctx.cancel_timer("TOYRON_MSG_2", toyron, player);
        } else {
            ctx.add_timer("TOYRON_FOLLOW", 1500, toyron, player);
        }
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        let world = Self::museum(ctx)?;
        let npc = ctx.npc;
        let player = ctx.player;
        let cond = ctx
            .with_other_quest(q10542::QUEST_NAME, |qs| qs.has_qs().then(|| qs.cond()))
            .flatten();
        let html = match cond {
            None | Some(4 | 5) => "33126.html",
            Some(3) => {
                if ctx.npc_var_int(BOOK_VAR) == 1
                    && ctx.quest_items_count(q10542::THE_WAR_OF_GODS_AND_GIANTS) == 0
                {
                    ctx.with_other_quest(q10542::QUEST_NAME, |qs| {
                        qs.set_cond(4, true);
                        qs.give_items(q10542::THE_WAR_OF_GODS_AND_GIANTS, 1);
                    });
                    ctx.send_screen_message_npc_string_effect(
                        WATCH_OUT_YOU_ARE_BEING_ATTACKED,
                        TOP_CENTER,
                        4500,
                        true,
                    );
                    ctx.add_timer("SPAWN_THIEFS_STAGE_1", 1000, npc, player);
                    if let Some(t) = ctx.instance_npc(world, TOYRON) {
                        ctx.add_timer("TOYRON_FOLLOW", 1000, t, player);
                    }
                    "33126-01.html"
                } else {
                    "33126-02.html"
                }
            }
            _ => return None,
        };
        Some(html.to_string())
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        let Some(world) = Self::museum(ctx) else {
            return;
        };
        let (npc, player) = (ctx.npc, ctx.player);
        let Some(toyron) = ctx.instance_npc(world, TOYRON) else {
            return;
        };
        match event {
            "TOYRON_FOLLOW" => {
                ctx.npc_start_follow(toyron, player);
                ctx.npc_set_running(toyron);
            }
            "SPAWN_THIEFS_STAGE_1" => {
                for thief in ctx.spawn_instance_group(world, "thiefs") {
                    ctx.npc_set_running(thief);
                    ctx.npc_attack_player_desire(thief, player);
                    let shout = THIEF_SHOUT[ctx.roll(2) as usize];
                    ctx.npc_say_of(thief, shout);
                }
                ctx.npc_say_of(toyron, WHEN_DID_THEY_GET_IN_HERE);
                ctx.add_repeating_timer("TOYRON_MSG_1", 10000, toyron, player);
                ctx.add_repeating_timer("TOYRON_MSG_2", 12500, toyron, player);
            }
            "TOYRON_MSG_1" => ctx.npc_say_of(npc, YOUR_NORMAL_ATTACKS_AREN_T_WORKING),
            "TOYRON_MSG_2" => ctx.npc_say_of(npc, LOOKS_LIKE_ONLY_SKILL_BASED_ATTACKS_DAMAGE_THEM),
            "THIEF_DIE" => ctx.npc_say_of(toyron, ENOUGH_OF_THIS_COME_AT_ME),
            _ => {}
        }
    }
}

//! Pailaka - Devil's Legacy (instance 44) — port of
//! `dist/game/data/scripts/instances/PailakaDevilsLegacy/`: Devil's Isle in
//! quest 129. Powder kegs tear at whatever stands by, chests hold potions and
//! keys, and Lematan, half beaten, takes to his ship, where eight of his crew
//! feed him their strength.
//!
//! F245: Lematan never boarded: Java compared his place with the deck's by
//! reference, and he stood there with his mind off until he died. A keg that
//! killed one of the quest's three took the scroll or the step with it. Whoever
//! strayed into the sea once Lematan was gone stayed there. Entry asked for no
//! quest, and a quest given up and taken again in an instance still open never
//! got its second step. Everyone's tigress in sight went when one player left
//! the isle.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::instances::pailaka_song_of_ice_and_fire::{on_quest, send_back};

const TEMPLATE: i32 = 44;
const QUEST: &str = "Q00129_PailakaDevilsLegacy";

const LEMATAN: i32 = 18633;
const SURVIVOR: i32 = 32498;
const FOLLOWER: i32 = 18634;
const POWDER_KEG: i32 = 18622;
const TREASURE_BOX: i32 = 32495;
const ADVENTURER: i32 = 32511;

const ANTIDOTE: i32 = 13048;
const DIVINE_SOUL: i32 = 13049;
const KEY: i32 = 13150;
const SHIELD: i32 = 13032;
const DEFENCE_POTION: i32 = 13059;
const HEALING_POTION: i32 = 13033;

const ENERGY_DITCH: (i32, i32) = (5712, 1);
const BOOM_UP: (i32, i32) = (5714, 1);
const AV_TELEPORT: (i32, i32) = (4671, 1);

const ENTRANCE: (i32, i32, i32) = (76427, -219_045, -3780);
const GANGWAY: (i32, i32, i32) = (86116, -209_117, -3774);
const DECK: (i32, i32, i32) = (85000, -208_699, -3336);
const ADVENTURER_AT: (i32, i32, i32, i32) = (84983, -208_736, -3336, 49915);

const SEA: i32 = 20109;
const DEVILS_ISLE: i32 = 200_000;
const TIGRESSES: [i32; 2] = [14916, 14917];

const ON_SHIP: &str = "ON_SHIP";
/// Lematan keeps making for the gangway.
const TO_SHIP: &str = "TO_SHIP";

pub struct PailakaDevilsLegacy;

/// What stands by the keg burns, and turns on it. The blow that kills is the
/// shooter's.
fn blow_up(ctx: &mut QuestCtx) {
    let (keg, world) = (ctx.npc, ctx.npc_instance());
    let monsters = ctx.instance_alive_monsters(world);
    for monster in ctx.visible_npcs(keg, Some(600)) {
        if !monsters.contains(&monster) {
            continue;
        }
        ctx.npc_attack_player_desire(monster, keg);
        let damage = f64::from(500 + ctx.roll(201));
        let left = ctx.hp_fraction_of(monster) * ctx.npc_max_hp(monster);
        let by = if left <= damage { ctx.player } else { keg };
        // `monster.reduceCurrentHp(500 + getRandom(0, 200), npc, BOOM.getSkill())`.
        ctx.npc_reduce_current_hp_by_skill(monster, damage, by, BOOM_UP);
    }
    ctx.npc_do_cast(keg, keg, BOOM_UP);
}

fn open_box(ctx: &mut QuestCtx) {
    let (item, most) = match ctx.roll(7) {
        0 | 1 => (ANTIDOTE, 10),
        2 => (DIVINE_SOUL, 5),
        3 => (KEY, 2),
        4 => (DEFENCE_POTION, 7),
        5 => (SHIELD, 10),
        _ => (HEALING_POTION, 10),
    };
    let count = i64::from(1 + ctx.roll(most));
    ctx.drop_item_from_npc(item, count);
}

/// Aboard, with his crew.
fn board(ctx: &mut QuestCtx) {
    let lematan = ctx.npc;
    ctx.cancel_timer(TO_SHIP, lematan, 0);
    ctx.npc_clear_aggro(lematan);
    ctx.npc_enable_core_ai(lematan);
    ctx.npc_teleport(lematan, DECK);
    ctx.set_npc_var_int(ON_SHIP, 1);
    if let Some(n) = ctx
        .world
        .objects
        .get_component_mut::<data::model::npc::Npc>(&lematan)
    {
        n.spawn_loc = DECK;
    }
    let world = ctx.npc_instance();
    ctx.spawn_instance_group(world, "followers");
    ctx.add_timer("FOLLOWER_CAST", 4000, lematan, 0);
}

impl QuestScript for PailakaDevilsLegacy {
    fn id(&self) -> i32 {
        // An instance, not a quest.
        -1
    }
    fn name(&self) -> &'static str {
        "PailakaDevilsLegacy"
    }
    fn html_dir(&self) -> &'static str {
        "instances/PailakaDevilsLegacy"
    }
    fn instance_templates(&self) -> &[i32] {
        &[TEMPLATE]
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[SURVIVOR]
    }
    fn attack_npcs(&self) -> &[i32] {
        &[POWDER_KEG, TREASURE_BOX, LEMATAN]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[LEMATAN]
    }
    fn spawn_npcs(&self) -> &[i32] {
        &[FOLLOWER]
    }
    fn enter_zone_ids(&self) -> &[i32] {
        &[SEA]
    }
    fn exit_zone_ids(&self) -> &[i32] {
        &[DEVILS_ISLE]
    }
    fn move_finished_npcs(&self) -> &[i32] {
        &[LEMATAN]
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_instance_enter(&self, ctx: &mut QuestCtx, _world: i32, first_enter: bool) {
        let begins = ctx.with_other_quest(QUEST, |quest| {
            let first = quest.has_qs() && quest.is_started() && quest.is_cond(1);
            if first {
                quest.set_cond(2, true);
            }
            first
        });
        if begins == Some(true) {
            ctx.show_html_file("32498-01.htm");
        } else if first_enter {
            ctx.show_html_file("32498-02.htm");
        }
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if event == "enter" && ctx.npc_id == SURVIVOR && ctx.with_other_quest(QUEST, on_quest)? {
            ctx.enter_instance(TEMPLATE);
        }
        None
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        let npc = ctx.npc;
        match event {
            "TELEPORT" => {
                let world = ctx.player_instance();
                if ctx.instance_template(world) == TEMPLATE {
                    ctx.teleport_to(ENTRANCE.0, ENTRANCE.1, ENTRANCE.2);
                }
            }
            "DELETE" => ctx.delete_npc(),
            _ if ctx.is_oid_dead(npc) => {}
            TO_SHIP => ctx.npc_move_to(npc, GANGWAY),
            "LEMATAN_TELEPORT" => board(ctx),
            "FOLLOWER_CAST" => {
                let world = ctx.npc_instance();
                for follower in ctx.instance_alive_npcs(world, FOLLOWER) {
                    ctx.npc_do_cast(follower, npc, ENERGY_DITCH);
                }
                ctx.add_timer("FOLLOWER_CAST", 15_000, npc, 0);
            }
            _ => {}
        }
    }

    fn on_attack(&self, ctx: &mut QuestCtx) {
        let (npc, world) = (ctx.npc, ctx.npc_instance());
        if world == 0 || ctx.npc_script_value() != 0 {
            return;
        }
        match ctx.npc_id {
            POWDER_KEG if ctx.attack_damage() > 0.0 => {
                ctx.set_npc_script_value(1);
                blow_up(ctx);
                ctx.add_timer("DELETE", 2000, npc, 0);
            }
            LEMATAN if ctx.npc_hp_ratio() < 0.5 && !ctx.is_oid_dead(npc) => {
                ctx.set_npc_script_value(1);
                ctx.npc_disable_core_ai(npc);
                ctx.npc_set_running(npc);
                ctx.npc_move_to(npc, GANGWAY);
                ctx.add_repeating_timer(TO_SHIP, 2000, npc, 0);
            }
            TREASURE_BOX => {
                ctx.set_npc_script_value(1);
                open_box(ctx);
                ctx.add_timer("DELETE", 3000, npc, 0);
            }
            _ => {}
        }
    }

    fn on_move_finished(&self, ctx: &mut QuestCtx) {
        let npc = ctx.npc;
        if ctx.npc_script_value() != 1
            || ctx.npc_var_int(ON_SHIP) != 0
            || !ctx.npc_location(npc).is_some_and(|(x, y, ..)| {
                f64::from(x - GANGWAY.0).hypot(f64::from(y - GANGWAY.1)) < 100.0
            })
            || ctx.has_timer("LEMATAN_TELEPORT", npc, 0)
        {
            return;
        }
        ctx.cancel_timer(TO_SHIP, npc, 0);
        ctx.npc_do_cast(npc, npc, AV_TELEPORT);
        ctx.add_timer("LEMATAN_TELEPORT", 2000, npc, 0);
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let world = ctx.npc_instance();
        if world == 0 {
            return;
        }
        for follower in ctx.instance_alive_npcs(world, FOLLOWER) {
            ctx.delete_npc_of(follower);
        }
        ctx.spawn_in_instance(world, ADVENTURER, ADVENTURER_AT);
    }

    fn on_enter_zone(&self, ctx: &mut QuestCtx, creature: i32, _zone_id: i32) {
        send_back(ctx, creature, TEMPLATE);
    }

    fn on_exit_zone(&self, ctx: &mut QuestCtx, creature: i32, _zone_id: i32) {
        use crate::game_loop::servitor;
        let mut summons = servitor::servitors_of(ctx.world, creature);
        summons.extend(servitor::pet_of(ctx.world, creature));
        for summon in summons {
            let id = crate::game_loop::npc::npc_id_of(ctx.world, summon);
            if id.is_some_and(|id| TIGRESSES.contains(&id)) {
                servitor::unsummon(ctx.world, summon);
            }
        }
    }

    fn on_spawn(&self, ctx: &mut QuestCtx) {
        let npc = ctx.npc;
        ctx.npc_disable_core_ai(npc);
        ctx.npc_set_immobilized(npc, true);
    }
}

use crate::game_loop::helpers::is_dead;
use crate::game_loop::quests::{QuestCtx, QuestScript};
use commons::number::ToNumber;
use data::model::Player;

const ANAIS: i32 = 25701;
const FURNACE: i32 = 18915;
const WARD: i32 = 18929;
const DIVINE_NOVA: (i32, i32) = (6326, 1);
const MARKS: [f64; 4] = [1.0, 0.75, 0.50, 0.25];

const LIT: i32 = 1;
const OUT: i32 = 2;

const CHECK: &str = "CHECK";
const GUARD_ATTACK: &str = "GUARD_ATTACK";
const SUICIDE: &str = "SUICIDE";
const GONE: &str = "GONE";

const FURNACES: &str = "FURNACES";
const MINE: &str = "FURNACE";
const PREY: &str = "PREY";

pub struct Anais;

fn prey(ctx: &QuestCtx) -> Option<i32> {
    let player = |&oid: &i32| ctx.world.objects.has_component::<Player>(&oid);
    ctx.npc_target(ctx.npc)
        .filter(player)
        .or_else(|| ctx.npc_most_hated(ctx.npc).filter(player))
}

impl QuestScript for Anais {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "Anais"
    }
    fn html_dir(&self) -> &'static str {
        "ai/bosses/Anais"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[]
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }
    fn attack_npcs(&self) -> &[i32] {
        &[ANAIS]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[WARD]
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let ward = ctx.npc;
        let prey = ctx.npc_var_int(PREY);
        ctx.cancel_timer(GUARD_ATTACK, ward, prey);
        ctx.cancel_timer(SUICIDE, ward, prey);
        let furnace = ctx.npc_var_int(MINE);
        ctx.npc_set_display_effect(furnace, OUT);
    }

    fn on_attack(&self, ctx: &mut QuestCtx) {
        let (anais, lit) = (ctx.npc, ctx.npc_var_int(FURNACES).to_usize());
        let due = MARKS.get(lit).is_some_and(|&m| ctx.npc_hp_ratio() <= m);
        if !due || ctx.has_timer(CHECK, anais, 0) {
            return;
        }
        let Some(&furnace) = ctx.world.npcs_with_id(FURNACE).get(lit) else {
            return;
        };
        ctx.npc_set_display_effect(furnace, LIT);
        ctx.set_npc_var_int(FURNACES, lit.to_i32() + 1);
        ctx.set_npc_var_int(MINE, furnace);
        ctx.add_timer(CHECK, 3000, anais, 0);
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        let (npc, player) = (ctx.npc, ctx.player);
        let furnace = ctx.npc_var_int(MINE);
        match event {
            CHECK => {
                let at = ctx.npc_location(furnace);
                let prey = prey(ctx).filter(|_| !ctx.is_oid_dead(npc));
                let (Some((x, y, z, _)), Some(prey)) = (at, prey) else {
                    ctx.npc_set_display_effect(furnace, OUT);
                    // With only summons on him no ward can go out, so the
                    // furnace is not spent.
                    if at.is_some() && !ctx.is_oid_dead(npc) {
                        let lit = ctx.npc_var_int(FURNACES);
                        ctx.set_npc_var_int(FURNACES, (lit - 1).max(0));
                    }
                    return;
                };
                let Some(ward) = ctx.add_spawn(WARD, (x, y, z, 0), true, 0, 0) else {
                    return;
                };
                ctx.set_npc_var_int_of(ward, MINE, furnace);
                ctx.set_npc_var_int_of(ward, PREY, prey);
                ctx.npc_set_running(ward);
                ctx.npc_attack_player_desire(ward, prey);
                ctx.add_repeating_timer(GUARD_ATTACK, 1000, ward, prey);
                ctx.add_timer(SUICIDE, 20_000, ward, prey);
            }
            GUARD_ATTACK => {
                if is_dead(ctx.world, npc) {
                    ctx.cancel_timer(GUARD_ATTACK, npc, player);
                } else if ctx.in_range_of_npc(player, 100, false) {
                    ctx.npc_do_cast(npc, npc, DIVINE_NOVA);
                } else if !ctx.in_range_of_npc(player, 2000, false) {
                    ctx.cancel_timer(GUARD_ATTACK, npc, player);
                    ctx.cancel_timer(SUICIDE, npc, player);
                    ctx.npc_set_display_effect(furnace, OUT);
                    ctx.npc_do_die(npc, 0);
                }
            }
            SUICIDE => {
                ctx.cancel_timer(GUARD_ATTACK, npc, player);
                ctx.npc_stay_put(npc);
                ctx.npc_do_cast(npc, npc, DIVINE_NOVA);
                ctx.npc_set_display_effect(furnace, OUT);
                ctx.add_timer(GONE, 1000, npc, 0);
            }
            GONE => ctx.npc_do_die(npc, 0),
            _ => {}
        }
    }
}

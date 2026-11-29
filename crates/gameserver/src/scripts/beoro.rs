//! `ai/areas/BeeHive/Beoro`: Beoro (25948), the Bee Hive's raid boss, meant
//! to be fought by pets only.
//!
//! As Java writes it:
//! - A hit on Beoro or Hermit Beoro by anything but a pet petrifies the
//!   player (Opal and Mystic Immunity removed, Beoro's Roar 48469 applied,
//!   their hate dropped) and heals the damage back.
//! - Below 50% Beoro shouts once and, half the time, turns into Hermit
//!   Beoro (25949).
//! - Each hit on either calls a Royda (25950) for ten minutes, once per HP
//!   band, at most eight; a Royda under 70% calls a pet (a Sin Eater 25951
//!   at 25%, else one of `Atingo.PETS`) for ten minutes.
//! - A skill cast at Beoro, Hermit Beoro or a Royda by a player petrifies
//!   the caster.
//!
//! Java quirks kept:
//! - **Beoro cannot be hurt.** `onAttack` receives the *player* (a pet's
//!   hit reports its owner), and `Player.isPet()` is always false, so every
//!   hit on Beoro or Hermit Beoro, a pet's included, petrifies the owner and
//!   is healed back. Nothing past that check runs: no shout, no Hermit
//!   Beoro, no Royda.
//! - The Royda bands are tried in `HashMap` order (80, 17, 36, 70, 7, 25,
//!   60, 47) and the test is `band <= hp%`, so the bands fire while HP is
//!   *above* them.
//! - The band flags and the "tried to turn" flag are script-wide, reset
//!   when a Beoro spawns.
//! - Petrifying drops the player's hate to zero; with nobody else hated the
//!   boss stands down for its calm window.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::world::World;

const BEORO: i32 = 25948;
const HERMIT_BEORO: i32 = 25949;
const ROYDA: i32 = 25950;
const SIN_EATER: i32 = 25951;
const BEORO_ROAR: (i32, i32) = (48469, 1);
const OPAL: i32 = 50196;
const MYSTIC_IMMUNITY: i32 = 1411;
const ROYDA_LIFETIME_MS: u64 = 600_000;
const HATE: f64 = 5000.0;
/// `ExShowScreenMessage.BOTTOM_RIGHT`.
const BOTTOM_RIGHT: i32 = 8;
const ANNOUNCEMENTS_50_HP: [i32; 4] = [1_804_391, 1_804_392, 1_804_393, 1_804_394];
/// `ROYDA_SPAWN_HP_PERCENTAGES` in Java's `HashMap` iteration order.
const ROYDA_BANDS: [i32; 8] = [80, 17, 36, 70, 7, 25, 60, 47];

/// The script's fields.
#[derive(Default)]
pub struct BeoroState {
    /// `_beoroTransformAttempted`.
    pub transform_attempted: bool,
    /// `ROYDA_SPAWN_HP_PERCENTAGES`' values, by [`ROYDA_BANDS`] index.
    pub royda_called: [bool; 8],
}

pub struct Beoro;

/// `petrify`.
fn petrify(ctx: &mut QuestCtx, npc: i32, playable: i32) {
    use crate::game_loop::skills::effects::handle_buff_expire;
    handle_buff_expire(ctx.world, playable, OPAL);
    handle_buff_expire(ctx.world, playable, MYSTIC_IMMUNITY);
    ctx.apply_skill_effects(BEORO_ROAR.0, BEORO_ROAR.1, npc, playable);
    // `reduceHate(playable, -hate)`: the entry falls to zero; with no one
    // left hated, the calm-window tail.
    let calm = match ctx
        .world
        .objects
        .get_component_mut::<crate::model::npc::AggroList>(&npc)
    {
        Some(aggro) => match aggro.0.get_mut(&playable) {
            Some(info) => {
                info.hate = 0.0;
                aggro.0.values().all(|i| i.hate <= 0.0)
            }
            None => false,
        },
        None => false,
    };
    if calm {
        crate::game_loop::npc::ai::go_calm(ctx.world, npc);
    }
}

/// `npc.setCurrentHp(hp)`, with the HP status broadcast.
fn set_current_hp(world: &mut World, npc: i32, hp: f64) {
    use crate::network::server_packets as sp;
    let Some(v) = world
        .objects
        .get_component_mut::<crate::model::components::stats::Vitals>(&npc)
    else {
        return;
    };
    v.cur_hp = hp.clamp(0.0, f64::from(v.max_hp));
    let pkt = sp::status_update(
        npc,
        &[
            (sp::status_update_type::MAX_HP, v.max_hp),
            (sp::status_update_type::CUR_HP, v.cur_hp as i32),
        ],
    );
    crate::game_loop::net::broadcast::broadcast_from(world, npc, &pkt);
}

/// `addSpawn(id, npc, true, 10 min).addDamageHate(attacker, 1, 5000)`.
fn call_helper(ctx: &mut QuestCtx, npc_id: i32, at: i32, attacker: i32) {
    let Some(loc) = ctx.npc_location(at) else {
        return;
    };
    if let Some(helper) = ctx.add_spawn(npc_id, loc, true, ROYDA_LIFETIME_MS, 0) {
        crate::game_loop::npc::minions::add_hate(ctx.world, helper, attacker, HATE);
    }
}

impl QuestScript for Beoro {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "Beoro"
    }
    fn html_dir(&self) -> &'static str {
        "ai/areas/BeeHive"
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
    fn spawn_npcs(&self) -> &[i32] {
        &[BEORO]
    }
    fn attack_npcs(&self) -> &[i32] {
        &[BEORO, HERMIT_BEORO, ROYDA]
    }
    fn skill_see_npcs(&self) -> &[i32] {
        &[BEORO, HERMIT_BEORO, ROYDA]
    }
    fn on_spawn(&self, ctx: &mut QuestCtx) {
        ctx.world.beoro = BeoroState::default();
    }
    fn on_attack(&self, ctx: &mut QuestCtx) {
        let (npc, npc_id, attacker) = (ctx.npc, ctx.npc_id, ctx.player);
        // `attacker.isPet()`: the attacker Java hands over is the player.
        let attacker_is_pet = false;
        if npc_id != ROYDA && !attacker_is_pet {
            petrify(ctx, npc, attacker);
            let hp = ctx
                .world
                .objects
                .get_component::<crate::model::components::stats::Vitals>(&npc)
                .map_or(0.0, |v| v.cur_hp);
            let damage = f64::from(ctx.world.quest_attack_damage);
            set_current_hp(ctx.world, npc, hp + damage);
            return;
        }
        if npc_id == BEORO
            && !ctx.world.beoro.transform_attempted
            && ctx.current_hp_percent(npc) < 50
        {
            ctx.world.beoro.transform_attempted = true;
            let message = ANNOUNCEMENTS_50_HP[ctx.roll(4) as usize];
            let pkt = crate::network::server_packets::ex_show_screen_message_npc_string(
                message,
                BOTTOM_RIGHT,
                5000,
                &[],
            );
            crate::game_loop::net::broadcast::broadcast_from(ctx.world, npc, &pkt);
            if ctx.roll(100) < 50 {
                if let Some(loc) = ctx.npc_location(npc)
                    && let Some(hermit) = ctx.add_spawn(HERMIT_BEORO, loc, false, 0, 0)
                {
                    crate::game_loop::npc::minions::add_hate(ctx.world, hermit, attacker, HATE);
                }
                ctx.delete_npc_of(npc);
            }
        }
        if npc_id == BEORO || npc_id == HERMIT_BEORO {
            let hp_percent = ctx.current_hp_percent(npc);
            let band = (0..ROYDA_BANDS.len())
                .find(|&i| ROYDA_BANDS[i] <= hp_percent && !ctx.world.beoro.royda_called[i]);
            if let Some(i) = band {
                ctx.world.beoro.royda_called[i] = true;
                call_helper(ctx, ROYDA, npc, attacker);
            }
        }
        if npc_id == ROYDA && ctx.npc_script_value() == 0 && ctx.current_hp_percent(npc) < 70 {
            ctx.set_npc_script_value(1);
            let pet_id = if ctx.roll(100) < 25 {
                SIN_EATER
            } else {
                crate::scripts::atingo::PETS[ctx.roll(6) as usize]
            };
            call_helper(ctx, pet_id, npc, attacker);
        }
    }
    fn on_skill_see(&self, ctx: &mut QuestCtx, _skill_id: i32) {
        // `isSummon`: only a player's own casts reach here.
        let (npc, caster) = (ctx.npc, ctx.player);
        if ctx.world.quest_skill_see_targets.contains(&npc) {
            petrify(ctx, npc, caster);
        }
    }
}

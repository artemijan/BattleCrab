use crate::game_loop::helpers::is_playable;
use crate::game_loop::npc::{npc_id_of, npc_template};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use commons::number::ToNumber;
use data::instance_data::TemplateParam;

pub const NAME: &str = "KartiaHelpers";
pub const START: &str = "start";

/// Indexed by the labyrinth's level: 85, 90, 95.
const ADOLPH: [i32; 3] = [33609, 33620, 33631];
const ELIYAH: [i32; 3] = [33615, 33626, 33637];
const HELPERS: [i32; 18] = [
    33609, 33611, 33613, 33615, 33617, 33618, 33620, 33622, 33624, 33626, 33628, 33629, 33631,
    33633, 33635, 33637, 33639, 33640,
];
const MIRRORS: [i32; 3] = [33798, 33799, 33800];

const PREY: &str = "prey";
const GUARDIANS: &str = "GUARDIANS";

const FOR_THE_GODDESS: i32 = 1_801_273;
const YOU_WILL_DIE: i32 = 1_801_275;
const YOU_WILL_BE_DESTROYED: i32 = 1_801_276;
const I_WILL_SHOW_YOU_THE_JUSTICE_OF_ADEN: i32 = 1_801_302;
const IT_S_NOT_OVER: i32 = 1_801_303;
const DIE_3: i32 = 1_801_306;
const POWER_OF_LIGHT_PROTECT_US: i32 = 1_801_314;
const VANGUARD_OF_ADEN_WE_HAVE_RETURNED: i32 = 1_801_321;
const DEFEAT_ALL_THE_MONSTERS: i32 = 1_801_322;
const ELECTRIFYING_RECHARGE: i32 = 36701;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Role {
    Adolph,
    Barton,
    Hayuk,
    Eliyah,
    Elise,
    Guardian,
}

impl Role {
    fn of(npc_id: i32) -> Option<Role> {
        if !HELPERS.contains(&npc_id) {
            return None;
        }
        Some(match (npc_id - ADOLPH[0]) % 11 {
            0 => Role::Adolph,
            2 => Role::Barton,
            4 => Role::Hayuk,
            6 => Role::Eliyah,
            8 => Role::Elise,
            _ => Role::Guardian,
        })
    }

    /// The first skill is twice as likely as the others.
    fn skills(self) -> &'static [(&'static str, i32)] {
        match self {
            Role::Adolph => &[
                ("adolphHate", I_WILL_SHOW_YOU_THE_JUSTICE_OF_ADEN),
                ("adolphPunish", DIE_3),
                ("adolphShield", FOR_THE_GODDESS),
                ("adolphAggression", YOU_WILL_BE_DESTROYED),
                ("adolphChainHydra", YOU_WILL_DIE),
            ],
            Role::Barton => &[
                ("bartonInfinity", I_WILL_SHOW_YOU_THE_JUSTICE_OF_ADEN),
                ("bartonBerserker", DIE_3),
                ("bartonHurricane", FOR_THE_GODDESS),
                ("bartonPowerBomber", YOU_WILL_BE_DESTROYED),
                ("bartonSonicStar", YOU_WILL_DIE),
            ],
            Role::Hayuk => &[
                ("hayukPinpointShot", I_WILL_SHOW_YOU_THE_JUSTICE_OF_ADEN),
                ("hayukRecoilShot", DIE_3),
                ("hayukMultipleArrow", FOR_THE_GODDESS),
            ],
            Role::Guardian => &[("guardianSpiritsBlow", 0), ("guardianSpiritsWrath", 0)],
            Role::Eliyah | Role::Elise => &[],
        }
    }
}

pub struct KartiaHelpers;

fn alive(ctx: &QuestCtx, world: i32, ids: &[i32]) -> Option<i32> {
    ids.iter()
        .find_map(|&id| ctx.instance_alive_npcs(world, id).first().copied())
}

fn is_prey(ctx: &QuestCtx, npc: i32, target: i32) -> bool {
    npc_template(ctx.world, target).is_some_and(data::npc_data::NpcTemplate::is_monster)
        && !npc_id_of(ctx.world, target).is_some_and(|id| MIRRORS.contains(&id))
        && !ctx.is_oid_dead(target)
        && ctx.is_targetable(target)
        && ctx.can_see(npc, target)
}

fn random_prey(ctx: &QuestCtx, npc: i32, range: Option<i32>) -> Option<i32> {
    let prey: Vec<i32> = ctx
        .visible_npcs(npc, range)
        .into_iter()
        .filter(|&m| is_prey(ctx, npc, m))
        .collect();
    (!prey.is_empty()).then(|| *ctx.pick(&prey))
}

/// Back to the leader when more than 300 away, by teleport past 600.
/// `false` when it is near enough.
fn keep_up(ctx: &mut QuestCtx, npc: i32, leader: i32, spread: i32) -> bool {
    let (Some((x, y, _, _)), Some((lx, ly, lz, _))) =
        (ctx.npc_location(npc), ctx.npc_location(leader))
    else {
        return false;
    };
    let distance = f64::from(x - lx).hypot(f64::from(y - ly));
    if distance <= 300.0 {
        return false;
    }
    if distance > 600.0 {
        ctx.npc_teleport(npc, (lx, ly, lz + 50));
    } else {
        ctx.npc_set_running(npc);
    }
    let dx = ctx.roll(spread * 2 + 1) - spread;
    let dy = ctx.roll(spread * 2 + 1) - spread;
    ctx.npc_move_to(npc, (lx + dx, ly + dy, lz + 50));
    true
}

fn check_action(ctx: &mut QuestCtx, world: i32, role: Role) {
    let npc = ctx.npc;
    let adolph = alive(ctx, world, &ADOLPH);
    match role {
        Role::Adolph => {
            let Some(player) = ctx.instance_first_player(world) else {
                return;
            };
            if !keep_up(ctx, npc, player, 100)
                && ctx.npc_prey(npc).is_none()
                && let Some(prey) = random_prey(ctx, npc, Some(500))
            {
                ctx.npc_attack_desire(npc, prey);
            }
        }
        Role::Barton | Role::Hayuk | Role::Eliyah => {
            let Some(adolph) = adolph else { return };
            if keep_up(ctx, npc, adolph, 100) || ctx.npc_prey(npc).is_some() {
                return;
            }
            let Some(prey) = ctx.npc_prey(adolph) else {
                return;
            };
            if role == Role::Eliyah {
                ctx.set_npc_var_int_of(npc, PREY, prey);
            } else {
                ctx.npc_attack_desire(npc, prey);
            }
        }
        Role::Guardian => {
            let Some(eliyah) = alive(ctx, world, &ELIYAH) else {
                return;
            };
            if keep_up(ctx, npc, eliyah, 50) || ctx.npc_prey(npc).is_some() {
                return;
            }
            let prey = ctx.npc_var_int_of(eliyah, PREY);
            if prey != 0 && !ctx.is_oid_dead(prey) {
                ctx.npc_attack_desire(npc, prey);
            }
        }
        Role::Elise => {
            heal(ctx, world);
            if let Some(adolph) = adolph {
                keep_up(ctx, npc, adolph, 100);
            }
        }
    }
}

/// The group heal is applied by hand, a fifth of max HP to each; the skill is
/// only for show.
fn heal(ctx: &mut QuestCtx, world: i32) {
    let npc = ctx.npc;
    let player = ctx.instance_first_player(world);
    let hurt: Vec<i32> = ctx
        .instance_all_alive_npcs(world)
        .into_iter()
        .filter(|&o| npc_id_of(ctx.world, o).is_some_and(|id| HELPERS.contains(&id)))
        .chain(player)
        // A friend at 1% HP or less is not healed.
        .filter(|&o| {
            let percent = (ctx.hp_fraction_of(o) * 100.0).to_i32();
            !ctx.is_oid_dead(o) && percent < 80 && percent > 1
        })
        .collect();
    let cast = |ctx: &mut QuestCtx, key: &str, target: i32, line: i32| {
        let Some(&TemplateParam::Skill(id, level)) = ctx.instance_template_param(world, key) else {
            return false;
        };
        let cast = ctx.npc_do_cast(npc, target, (id, level));
        if cast {
            ctx.npc_say(line);
        }
        cast
    };
    match hurt[..] {
        [] => {
            if let Some(player) = player
                && !ctx.is_oid_dead(player)
                && ctx.mp_fraction_of(player) < 0.5
            {
                cast(ctx, "eliseRecharge", player, ELECTRIFYING_RECHARGE);
            }
        }
        [one] => {
            cast(ctx, "eliseRadiantHeal", one, POWER_OF_LIGHT_PROTECT_US);
        }
        _ => {
            if cast(ctx, "eliseProgressiveHeal", npc, POWER_OF_LIGHT_PROTECT_US) {
                for friend in hurt {
                    ctx.restore_hp_fraction(friend, 0.2);
                }
            }
        }
    }
}

fn use_skill(ctx: &mut QuestCtx, world: i32, role: Role) {
    let npc = ctx.npc;
    let Some(prey) = ctx.npc_prey(npc) else {
        return;
    };
    if ctx.mp_fraction_of(npc) <= 0.25 {
        return;
    }
    if role == Role::Adolph && ctx.hp_fraction_of(npc) < 0.5 {
        if let Some(&TemplateParam::Skill(id, level)) =
            ctx.instance_template_param(world, "adolphUltimate")
            && !ctx.is_affected_by_skill(npc, id)
            && ctx.npc_do_cast(npc, npc, (id, level))
        {
            ctx.npc_say(IT_S_NOT_OVER);
        }
        return;
    }
    let skills = role.skills();
    if skills.is_empty() {
        return;
    }
    let pick = (ctx.roll(skills.len().to_i32() + 1) - 1).to_usize();
    let (key, line) = skills[pick];
    let Some(&TemplateParam::Skill(id, level)) = ctx.instance_template_param(world, key) else {
        return;
    };
    if !ctx.npc_do_cast(npc, prey, (id, level)) {
        return;
    }
    if line != 0 {
        ctx.npc_say(line);
    }
    if role == Role::Adolph && pick == 0 {
        for monster in ctx.visible_npcs(npc, Some(300)) {
            if is_prey(ctx, npc, monster) {
                ctx.npc_add_damage_hate(monster, npc, 100.0, 10000.0);
            }
        }
    }
}

const SUPPORT_TROOPS: [i32; 3] = [33642, 33644, 33646];

impl QuestScript for KartiaHelpers {
    fn id(&self) -> i32 {
        // -1: an AI, not a quest.
        -1
    }
    fn name(&self) -> &'static str {
        NAME
    }
    fn html_dir(&self) -> &'static str {
        "instances/KartiasLabyrinth"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[]
    }
    fn creature_death_npcs(&self) -> &[i32] {
        &HELPERS
    }
    fn damage_received_npcs(&self) -> &[i32] {
        &HELPERS
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        // Only a script may start a helper: a player's bypass carries a player.
        if event != START || ctx.player != 0 {
            return None;
        }
        let npc = ctx.npc;
        if SUPPORT_TROOPS.contains(&ctx.npc_id) {
            ctx.npc_say(VANGUARD_OF_ADEN_WE_HAVE_RETURNED);
            ctx.add_repeating_timer("NPC_SAY", 20_000, npc, 0);
            ctx.add_repeating_timer("CHECK_TARGET", 1000, npc, 0);
            return None;
        }
        let role = Role::of(ctx.npc_id)?;
        ctx.add_repeating_timer("CHECK_ACTION", 3000, npc, 0);
        if !role.skills().is_empty() {
            ctx.add_repeating_timer("USE_SKILL", 6000, npc, 0);
        }
        if role == Role::Eliyah {
            let world = ctx.npc_instance();
            for spirit in ctx.spawn_instance_group(world, GUARDIANS) {
                ctx.notify_script_event(NAME, START, spirit);
            }
        }
        None
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        let (world, npc) = (ctx.npc_instance(), ctx.npc);
        if world == 0 || ctx.is_oid_dead(npc) {
            return;
        }
        match (event, Role::of(ctx.npc_id)) {
            ("CHECK_ACTION", Some(role)) => check_action(ctx, world, role),
            ("USE_SKILL", Some(role)) => use_skill(ctx, world, role),
            ("NPC_SAY", None) => ctx.npc_say(DEFEAT_ALL_THE_MONSTERS),
            ("CHECK_TARGET", None) if ctx.npc_prey(npc).is_none() => {
                if let Some(prey) = random_prey(ctx, npc, None) {
                    ctx.npc_attack_desire(npc, prey);
                }
            }
            _ => {}
        }
    }

    fn on_damage_received(
        &self,
        ctx: &mut QuestCtx,
        attacker: i32,
        _damage: f64,
        _skill: bool,
    ) -> Option<crate::game_loop::quests::DamageReturn> {
        let (world, npc) = (ctx.npc_instance(), ctx.npc);
        let role = Role::of(ctx.npc_id)?;
        if world == 0 || is_playable(ctx.world, attacker) || ctx.npc_is_friendly(attacker) {
            return None;
        }
        match role {
            Role::Elise => {}
            Role::Eliyah => ctx.set_npc_var_int_of(npc, PREY, attacker),
            _ if ctx.npc_prey(npc).is_some() => {}
            _ => {
                ctx.npc_attack_desire(npc, attacker);
                if role == Role::Adolph
                    && let Some(&TemplateParam::Skill(id, level)) =
                        ctx.instance_template_param(world, "adolphHate")
                {
                    ctx.npc_do_cast(npc, attacker, (id, level));
                }
            }
        }
        None
    }

    fn on_creature_death(&self, ctx: &mut QuestCtx, _killer: i32) {
        let world = ctx.npc_instance();
        if world == 0 {
            return;
        }
        match Role::of(ctx.npc_id) {
            Some(Role::Adolph) => ctx.destroy_instance(world),
            Some(Role::Eliyah) => ctx.despawn_instance_group(world, GUARDIANS),
            _ => {}
        }
    }
}

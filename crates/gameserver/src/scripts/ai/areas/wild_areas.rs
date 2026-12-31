//! Monsters of the Stakato Nest, the Silent Valley, the Plains of the
//! Lizardmen, Mimir's Forest, the Orbis Temple and the Cemetery — port of
//! `ai/areas/StakatoNest/StakatoNest`, `SilentValley`, `PlainsOfLizardman`,
//! `IsleOfSouls/HillsOfGold`, `OrbisTemple/OrbisTempleStatues` and
//! `Aden/CemeteryMonsters`.
//!
//! F256: the Stakato leader's feast healed whoever fought it. A cocoon went to
//! every member of the party, wherever in the world they were. Of the gifts of
//! a lizardman only the first was given. The spiculas were told to attack the golems without hating them, and
//! stood still. The experience for a quartermaster was drawn between fifteen
//! million and two.

use crate::game_loop::npc::minions::live_pack;
use crate::game_loop::npc::npc_template;
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::game_loop::skills::{cast, skill_by_id};
use commons::unsigned::ToUnsigned;
use data::model::components::combat::Immobilized;
use data::model::components::stats::Vitals;
use network::server_packets::ex_show_screen_message_npc_string;

// The Stakato Nest
const COCOONS: [i32; 6] = [18793, 18794, 18795, 18796, 18797, 18798];
const STAKATO_LEADER: i32 = 22625;
const NURSE: i32 = 22630;
const ANGRY_NURSE: i32 = 22631;
const BABY: i32 = 22632;
const CAPTAIN: i32 = 22629;
const FEMALE: i32 = 22620;
const MALE: i32 = 22621;
const ANGRY_MALE: i32 = 22622;
const GUARD: i32 = 22619;
const STAKATO_CHIEF: i32 = 25667;
const GROWTH_ACCELERATOR: i32 = 2905;
const SMALL_COCOON: i32 = 14833;
const LARGE_COCOON: i32 = 14834;
const DEVOUR: i32 = 4484;
const CALLS: i32 = 2046;

// The Silent Valley
const BETRAYAL: (i32, i32) = (6033, 1);
const BLAZE: (i32, i32) = (4157, 10);
const TREASURE_SACK: i32 = 13799;
const CHEST: i32 = 18693;
const CHEST_GUARD: i32 = 18694;
const CHEST_GUARD_CAPTAIN: i32 = 18695;
const YOU_WILL_BE_CURSED: i32 = 1_800_218;

// The Plains of the Lizardmen
const GIVER: i32 = 18919;
const TANTA_GUARD: i32 = 18862;
const FANTASY_MUSHROOM: i32 = 18864;
const STICKY_MUSHROOM: i32 = 18865;
const RAINBOW_FROG: i32 = 18866;
const ENERGY_PLANT: i32 = 18868;
const TANTA_SCOUT: i32 = 22768;
const TANTA_MAGICIAN: i32 = 22773;
const TANTA_SUMMONER: i32 = 22774;
const DEMOTIVATION_HEX: (i32, i32) = (6425, 1);
const MUSHROOM_SPORES: (i32, i32) = (6427, 1);
const STUN: i32 = 6622;
/// Energy of Life, its Power and its Highest Power, and the same of Mana.
const LIFE: [i32; 3] = [6625, 6626, 6627];
const MANA: [i32; 3] = [6628, 6629, 6630];
const POWER: i32 = 6631;
const ATTACK_SPEED: i32 = 6633;
const CRITICAL_RATE: i32 = 6635;
const MOVING_SPEED: i32 = 6636;
const AURA_OF_MYSTERY: i32 = 6638;
const BANE_OF_AURAS: i32 = 6639;
const ENERGIZING_AURA: i32 = 6640;
const RANGE: i32 = 6674;

// Mimir's Forest
const SPICULAS: [i32; 2] = [23246, 23247];
const YIN_FRAGMENT: i32 = 19308;
const SPICULA_ELITE_GUARD: i32 = 23303;
const WORKING_GOLEMS: [i32; 3] = [19309, 19310, 19312];

// The Orbis Temple
const ORBIS_HERO: i32 = 22925;
const ORBIS_THROWERS: [i32; 3] = [22917, 22918, 22919];
const ORBIS_SWORD: i32 = 15280;
const ORBIS_SPEAR: i32 = 17372;
const ORBIS_SPAWN: i32 = 14277;
const ORBIS_DESPAWN: i32 = 14278;

// The Cemetery
const QUARTERMASTERS: [i32; 2] = [23296, 23298];
const PERSONAL_MAGICIAN: i32 = 23291;
const ADEN_RAIDER: i32 = 19455;
const BOTTOM_CENTER: i32 = 7;
const BONUS_XP_FOR_A_RARE_SOLDIER: i32 = 1_802_273;
const CEMETERY_LINES: [i32; 34] = [
    1_802_221, 1_802_218, 1_802_226, 1_802_206, 1_802_216, 1_802_236, 1_802_208, 1_802_207,
    1_802_200, 1_802_214, 1_802_213, 1_802_240, 1_802_239, 1_802_225, 1_802_233, 1_802_211,
    1_802_230, 1_802_244, 1_802_195, 1_802_223, 1_802_211, 1_802_227, 1_802_203, 1_802_242,
    1_802_217, 1_802_238, 1_802_201, 1_802_234, 1_802_204, 1_802_215, 1_802_243, 1_802_229,
    1_802_210, 1_802_198,
];

const DONE: &str = "done";
/// How far a member of the party may be and still have their share.
const PARTY_RANGE: i32 = 1500;

/// A spell that takes effect at once, whatever else the caster is at.
fn bestow(ctx: &mut QuestCtx, from: i32, to: i32, skill: i32) {
    if let Some(skill) = skill_by_id(ctx.world, skill, 1) {
        cast::trigger_cast(ctx.world, from, to, skill);
    }
}

/// `count` of `npc` around `place` who fall upon whoever is acting.
/// `count` of `npc` on `around`'s spot, facing as `around` does unless
/// `heading` says otherwise, each set on the player.
fn ambush(
    ctx: &mut QuestCtx,
    npc: i32,
    count: usize,
    around: i32,
    stays_ms: u64,
    heading: Option<i32>,
) {
    let Some(mut place) = ctx.npc_location(around) else {
        return;
    };
    if let Some(heading) = heading {
        place.3 = heading;
    }
    for _ in 0..count {
        if let Some(npc) = ctx.add_spawn(npc, place, true, stays_ms, 0) {
            ctx.npc_attack_player_desire(npc, ctx.player);
        }
    }
}

/// The wounded leader eats one of its own.
fn devour(ctx: &mut QuestCtx) {
    let npc = ctx.npc;
    let Some(&prey) = live_pack(ctx.world, npc).first() else {
        return;
    };
    let hp = match ctx.world.objects.get_component::<Vitals>(&prey) {
        Some(v) if v.cur_hp > f64::from(v.max_hp) * 0.3 => v.cur_hp,
        _ => return,
    };
    ctx.npc_abort_attack(npc);
    ctx.npc_abort_cast(npc);
    ctx.cast_visual_at(npc, prey, DEVOUR, 1, 100, 0);
    if let Some(v) = ctx.world.objects.get_component_mut::<Vitals>(&npc) {
        v.cur_hp = (v.cur_hp + hp).min(f64::from(v.max_hp));
    }
    ctx.npc_do_die(prey, prey);
    ctx.delete_npc_of(prey);
}

/// What a lizardman leaves to whoever killed it.
fn lizardmans_gifts(ctx: &mut QuestCtx) {
    let Some(place) = ctx.npc_location(ctx.npc) else {
        return;
    };
    let Some(giver) = ctx.add_spawn(GIVER, place, false, 6000, 0) else {
        return;
    };
    let one_of = |ctx: &mut QuestCtx, best: i32, good: i32, gifts: [i32; 3]| match ctx.roll(100) {
        n if n <= best => gifts[2],
        n if n <= good => gifts[1],
        _ => gifts[0],
    };
    let luck = ctx.roll(100);
    let mut gifts = Vec::new();
    if luck <= 42 {
        gifts.push(one_of(ctx, 7, 45, LIFE));
    }
    if luck <= 11 {
        gifts.push(one_of(ctx, 8, 60, MANA));
        let auras = [MOVING_SPEED, AURA_OF_MYSTERY, ENERGIZING_AURA];
        gifts.push(one_of(ctx, 3, 6, auras));
    }
    if luck <= 25 {
        let one = [POWER, ATTACK_SPEED, CRITICAL_RATE, BANE_OF_AURAS, RANGE];
        gifts.push(*ctx.pick(&one));
    }
    if luck <= 10 {
        gifts.push(RANGE);
    }
    if luck <= 1 {
        match ctx.roll(100) {
            0..=34 => gifts.extend([POWER, ATTACK_SPEED, CRITICAL_RATE]),
            35..=66 => gifts.push(RANGE),
            _ => gifts.extend([LIFE[2], MANA[2]]),
        }
    }
    for gift in gifts {
        bestow(ctx, giver, ctx.player, gift);
    }
}

/// One of the plants bursts, and leaves its spell on whoever struck it.
fn bursts(ctx: &mut QuestCtx, spell: i32) {
    let Some(place) = ctx.npc_location(ctx.npc) else {
        return;
    };
    ctx.npc_do_die(ctx.npc, ctx.player);
    if let Some(giver) = ctx.add_spawn(GIVER, place, false, 6000, 0) {
        bestow(ctx, giver, ctx.player, spell);
    }
}

#[rustfmt::skip]
const CREATURE_SEE_NPCS: &[i32] = &[
    20965, 20966, 20967, 20968, 20969, 20970, 20971, 20972, 20973,
    CHEST_GUARD, CHEST_GUARD_CAPTAIN,
];

#[rustfmt::skip]
const MOVE_FINISHED_NPCS: &[i32] = &[
    22911, 22912, 22913, 22914, 22915, 22916, 22917, 22918, 22919, 22923, 22925, 22927,
];

#[rustfmt::skip]
const SPAWN_NPCS: &[i32] = &[
    CHEST, CHEST_GUARD_CAPTAIN,
    23246, 23247, 23255, 23257, 23259, 23261, 23263, 23264, 23266, 23267,
    22911, 22912, 22913, 22914, 22915, 22916, 22917, 22918, 22919, 22923, 22925, 22927,
];

pub struct WildAreas;

impl QuestScript for WildAreas {
    fn id(&self) -> i32 {
        -1
    }

    fn name(&self) -> &'static str {
        "WildAreas"
    }

    fn html_dir(&self) -> &'static str {
        "ai/areas"
    }

    fn start_npcs(&self) -> &[i32] {
        &[]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[]
    }

    #[rustfmt::skip]
    fn attack_npcs(&self) -> &[i32] {
        &[
            STAKATO_LEADER,
            20965, 20966, 20967, 20968, 20969, 20970, 20971, 20972, 20973,
            CHEST, CHEST_GUARD, CHEST_GUARD_CAPTAIN,
            FANTASY_MUSHROOM, RAINBOW_FROG, STICKY_MUSHROOM, ENERGY_PLANT, TANTA_SUMMONER,
            YIN_FRAGMENT,
            22911, 22912, 22913, 22914, 22915, 22916, 22917, 22918, 22919, 22923,
            23290, 23291, 23292, 23293, 23294, 23295, 23296, 23297, 23298, 23299, 23300,
        ]
    }

    #[rustfmt::skip]
    fn kill_npcs(&self) -> &[i32] {
        &[
            NURSE, BABY, MALE, FEMALE, STAKATO_CHIEF,
            20965, 20966, 20967, 20968, 20969, 20970, 20971, 20972, 20973,
            22768, 22769, 22770, 22771, 22772, 22773, 22774,
            22911, 22912, 22913, 22914, 22915, 22916, 22917, 22918, 22919, 22923, 22925, 22927,
            23291, 23296, 23298,
        ]
    }

    fn spawn_npcs(&self) -> &[i32] {
        SPAWN_NPCS
    }

    fn creature_see_npcs(&self) -> &[i32] {
        CREATURE_SEE_NPCS
    }

    fn move_finished_npcs(&self) -> &[i32] {
        MOVE_FINISHED_NPCS
    }

    fn skill_see_npcs(&self) -> &[i32] {
        &COCOONS
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_spawn(&self, ctx: &mut QuestCtx) {
        let npc = ctx.npc;
        match ctx.npc_id {
            CHEST => {
                ctx.npc_set_invul(npc, true);
                ctx.add_timer("CHEST_GONE", 300_000, npc, 0);
            }
            CHEST_GUARD_CAPTAIN => ctx.add_timer("CHEST", 10_000, npc, 0),
            id if SPICULAS.contains(&id) => ctx.add_timer("SPICULA", 5000, npc, 0),
            id if id >= 23255 => ctx.npc_set_display_effect(npc, 1),
            id => {
                ctx.npc_set_random_walking(npc, false);
                if id < ORBIS_HERO {
                    ctx.npc_set_immobilized(npc, true);
                }
                bestow(ctx, npc, npc, ORBIS_SPAWN);
            }
        }
    }

    fn on_attack(&self, ctx: &mut QuestCtx) {
        let (npc, player) = (ctx.npc, ctx.player);
        if ctx.is_oid_dead(npc) {
            return;
        }
        match ctx.npc_id {
            STAKATO_LEADER => {
                if ctx.roll(100) < 10 && ctx.npc_hp_ratio() < 0.3 {
                    devour(ctx);
                }
            }
            CHEST => {
                let by_summon = ctx.attack_is_summon();
                if !by_summon && ctx.npc_var_int(DONE) == 0 {
                    ctx.set_npc_var_int(DONE, 1);
                    ctx.npc_say(YOU_WILL_BE_CURSED);
                    ctx.npc_do_cast(npc, player, BETRAYAL);
                } else if by_summon || ctx.roll(100) < 5 {
                    ctx.drop_item_from_npc(TREASURE_SACK, 1);
                    for id in [CHEST_GUARD, CHEST_GUARD_CAPTAIN] {
                        for guard in ctx.npcs_near(id, 2000) {
                            ctx.add_timer("FALLS", 60_000, guard, 0);
                        }
                    }
                    ctx.npc_do_die(npc, 0);
                }
            }
            CHEST_GUARD | CHEST_GUARD_CAPTAIN => {
                ctx.npc_do_cast(npc, player, BLAZE);
                ctx.npc_attack_player_desire(npc, player);
            }
            TANTA_SUMMONER => {
                if !ctx.is_affected_by_skill(npc, DEMOTIVATION_HEX.0) {
                    ctx.npc_do_cast(npc, npc, DEMOTIVATION_HEX);
                }
            }
            RAINBOW_FROG => bursts(ctx, 6429),
            ENERGY_PLANT => bursts(ctx, 6430),
            STICKY_MUSHROOM => bursts(ctx, 6428),
            FANTASY_MUSHROOM => {
                if ctx.npc_var_int(DONE) == 1 {
                    return;
                }
                ctx.set_npc_var_int(DONE, 1);
                ctx.npc_set_invul(npc, true);
                if let Some((x, y, z, _)) = ctx.npc_location(npc) {
                    for id in [TANTA_MAGICIAN, TANTA_SCOUT] {
                        for lizardman in ctx.npcs_near(id, 1000) {
                            ctx.npc_set_running(lizardman);
                            ctx.npc_move_to(lizardman, (x, y, z));
                        }
                    }
                }
                ctx.add_timer("MUSHROOM", 4000, npc, player);
            }
            YIN_FRAGMENT => {
                let stays = ctx
                    .world
                    .objects
                    .get_component::<data::model::npc::Npc>(&npc)
                    .map_or(0, |n| n.respawn_secs.to_u64() * 1000);
                // `attacker.getHeading() + 32500`, unwrapped as Java sends it.
                let heading = ctx.npc_location(player).map(|(.., h)| h + 32_500);
                ambush(ctx, SPICULA_ELITE_GUARD, 4, npc, stays, heading);
                ctx.delete_npc();
            }
            20965..=20973 => {
                if ctx.attack_is_summon() {
                    ctx.npc_attack_player_desire(npc, player);
                }
            }
            23290..=23300 => {
                if ctx.roll(25) < 5 {
                    let line = *ctx.pick(&CEMETERY_LINES);
                    let npc = ctx.npc;
                    ctx.npc_say_known_of(npc, line);
                }
            }
            // The statues of the Orbis Temple wake.
            id => {
                if ctx.world.objects.has_component::<Immobilized>(&npc) {
                    ctx.npc_set_immobilized(npc, false);
                    let weapon = if ORBIS_THROWERS.contains(&id) {
                        ORBIS_SPEAR
                    } else {
                        ORBIS_SWORD
                    };
                    ctx.npc_set_rhand(npc, weapon);
                }
            }
        }
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let (npc, player) = (ctx.npc, ctx.player);
        match ctx.npc_id {
            id @ (NURSE | MALE) => {
                if let Some(&minion) = live_pack(ctx.world, npc).first() {
                    ctx.cast_visual_at(npc, npc, CALLS, 1, 1000, 0);
                    let avenger = if id == NURSE { CAPTAIN } else { GUARD };
                    ambush(ctx, avenger, 3, minion, 0, None);
                }
            }
            BABY | FEMALE => {
                if let Some(leader) = ctx
                    .world
                    .objects
                    .get_component::<crate::game_loop::npc::minions::MinionOf>(&npc)
                    .map(|m| m.0)
                    && !ctx.is_oid_dead(leader)
                {
                    ctx.add_timer("CHANGES", 5000, leader, player);
                }
            }
            STAKATO_CHIEF => {
                let party = ctx.party_members();
                let mut sharers = ctx.visible_players(player, PARTY_RANGE);
                sharers.retain(|p| party.contains(p));
                sharers.push(player);
                for sharer in sharers {
                    let cocoon = match ctx.roll(100) {
                        81.. => LARGE_COCOON,
                        _ => SMALL_COCOON,
                    };
                    ctx.retarget(sharer);
                    ctx.give_items(cocoon, 1);
                }
                ctx.retarget(player);
            }
            20965..=20973 => {
                if ctx.roll(1000) < 2
                    && let Some((x, y, z, _)) = ctx.npc_location(npc)
                {
                    for (guard, dx, dy) in [
                        (CHEST_GUARD_CAPTAIN, 100, 0),
                        (CHEST_GUARD, -100, 0),
                        (CHEST_GUARD, 0, 100),
                        (CHEST_GUARD, 0, -100),
                    ] {
                        ctx.add_spawn(guard, (x + dx, y + dy, z + 100, 0), false, 0, 0);
                    }
                }
            }
            22768..=22774 => {
                // `addSpawn(TANTA_GUARD, npc)`: on the very spot.
                if ctx.roll(1000) == 0
                    && let Some(place) = ctx.npc_location(npc)
                    && let Some(guard) = ctx.add_spawn(TANTA_GUARD, place, false, 0, 0)
                {
                    ctx.npc_attack_player_desire(guard, player);
                }
                lizardmans_gifts(ctx);
            }
            PERSONAL_MAGICIAN => {
                if ctx.roll(100) < 5 {
                    ambush(ctx, ADEN_RAIDER, 6, player, 180_000, None);
                }
            }
            id if QUARTERMASTERS.contains(&id) => {
                if ctx.roll(100) < 5 {
                    let exp = 15_000_000 + ctx.roll(5_000_001);
                    ctx.add_plain_exp_and_sp(i64::from(exp), 0);
                    let name = ctx.player_name();
                    let words = ex_show_screen_message_npc_string(
                        BONUS_XP_FOR_A_RARE_SOLDIER,
                        BOTTOM_CENTER,
                        10_000,
                        &[&name],
                    );
                    crate::game_loop::net::broadcast::broadcast_from(ctx.world, npc, &words);
                }
            }
            _ => bestow(ctx, player, npc, ORBIS_DESPAWN),
        }
    }

    /// `creature.isPlayable()`: a summon seen counts for its owner, and the
    /// curse is looked for on the one seen.
    fn on_creature_see(&self, ctx: &mut QuestCtx, creature: i32) {
        let npc = ctx.npc;
        let player = match ctx.player {
            0 => match crate::game_loop::servitor::owner_of(ctx.world, creature) {
                Some(owner) => owner,
                None => return,
            },
            player => player,
        };
        if [CHEST_GUARD, CHEST_GUARD_CAPTAIN].contains(&ctx.npc_id) {
            ctx.npc_do_cast(npc, player, BLAZE);
            ctx.npc_attack_player_desire(npc, player);
        } else if ctx.is_affected_by_skill(creature, BETRAYAL.0) {
            ctx.npc_attack_player_desire(npc, player);
        }
    }

    /// A statue that has woken puts its weapon down when it is home.
    fn on_move_finished(&self, ctx: &mut QuestCtx) {
        let npc = ctx.npc;
        let unarmed = npc_template(ctx.world, npc).is_some_and(|t| t.rhand == 0);
        if unarmed && ctx.npc_target(npc).is_none() && !ctx.npc_is_attacking(npc) {
            ctx.npc_set_rhand(npc, 0);
        }
    }

    fn on_skill_see(&self, ctx: &mut QuestCtx, skill_id: i32, _level: i32, targets: &[i32]) {
        let npc = ctx.npc;
        if skill_id != GROWTH_ACCELERATOR || !targets.contains(&npc) || ctx.is_oid_dead(npc) {
            return;
        }
        let Some((x, y, z, _)) = ctx.npc_location(npc) else {
            return;
        };
        // `calculateHeadingFrom(npc, caster)`: the chief faces the caster.
        let heading = ctx.npc_location(ctx.player).map_or(0, |(px, py, ..)| {
            data::model::movement::calculate_heading(f64::from(px - x), f64::from(py - y))
        });
        ctx.npc_do_die(npc, ctx.player);
        if let Some(chief) = ctx.add_spawn(STAKATO_CHIEF, (x, y, z, heading), false, 0, 0) {
            ctx.npc_attack_player_desire(chief, ctx.player);
        }
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        let (npc, player) = (ctx.npc, ctx.player);
        if ctx.is_oid_dead(npc) {
            return;
        }
        let Some(place) = ctx.npc_location(npc) else {
            return;
        };
        match event {
            "CHANGES" => {
                let angry = match ctx.npc_id {
                    NURSE => ANGRY_NURSE,
                    MALE => ANGRY_MALE,
                    _ => return,
                };
                ctx.delete_npc();
                if let Some(angry) = ctx.add_spawn(angry, place, false, 0, 0) {
                    ctx.npc_attack_player_desire(angry, player);
                }
            }
            "FALLS" => ctx.npc_do_die(npc, 0),
            "CHEST" => {
                let (x, y, z, _) = place;
                ctx.add_spawn(CHEST, (x - 100, y, z - 100, 0), false, 0, 0);
            }
            "CHEST_GONE" => {
                for id in [CHEST_GUARD, CHEST_GUARD_CAPTAIN] {
                    for guard in ctx.npcs_near(id, 2000) {
                        ctx.npc_do_die(guard, 0);
                    }
                }
                ctx.npc_do_die(npc, 0);
            }
            "MUSHROOM" => {
                ctx.npc_do_cast(npc, npc, MUSHROOM_SPORES);
                let mut near = ctx.visible_npcs(npc, Some(200));
                near.retain(|&oid| {
                    npc_template(ctx.world, oid)
                        .is_some_and(data::npc_data::NpcTemplate::is_monster)
                        && !ctx.is_oid_dead(oid)
                });
                // One stun takes everybody around the mushroom.
                if let Some(&monster) = near.first() {
                    bestow(ctx, npc, monster, STUN);
                }
                for monster in near {
                    ctx.npc_attack_player_desire(monster, player);
                }
                ctx.npc_do_die(npc, player);
            }
            "SPICULA" => {
                if !ctx.npc_is_attacking(npc) {
                    let range = npc_template(ctx.world, npc).map_or(0, |t| t.aggro_range);
                    let golem = WORKING_GOLEMS
                        .iter()
                        .find_map(|&id| ctx.npcs_near(id, range).first().copied());
                    if let Some(golem) = golem {
                        ctx.npc_set_running(npc);
                        ctx.npc_add_damage_hate(npc, golem, 0.0, 999.0);
                        ctx.seed_npc_attack(npc, golem);
                    }
                }
                ctx.add_timer("SPICULA", 10_000, npc, 0);
            }
            _ => {}
        }
    }
}

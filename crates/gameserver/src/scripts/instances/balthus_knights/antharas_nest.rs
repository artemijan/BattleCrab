//! Antharas' Nest (instance template 271) — port of
//! `dist/game/data/scripts/instances/BalthusKnights/AntharasNest.java`,
//! `ai/others/BalthusKnights/Monsters/BalthusAntharas/` and the helpers of
//! `ai/others/BalthusKnights/Helper/` but Tarti (`scripts/ai/others/balthus_knights/helper/tarti_friend.rs`): the
//! charge of the Balthus Knights at Antharas (10555). Five gem dragons, then
//! the dragon with ten who fight beside the player, his young in two waves,
//! and his other shape, which only the breath of his own weapon wounds.
//!
//! F253: the helpers are folk, whom the order to attack does not move, so all
//! but the casters stood by; they go up to the dragon and strike now. The bombers
//! he calls when the breath hits him never came, and would never have blown
//! up. He who killed the other shape without the breath was left in the nest
//! for good. The bombers were sent at their targets in a way that broke the
//! script. The gem dragons hated Stig and never went for him.
//! A weapon taken out of the nest was kept.
//!
//! Round 20: the knights hold back the young dragons by them, Tariah's Steel
//! Mind is on herself, Stig's and Herphah's second spell comes twice as often
//! as the first, Elena heals while she follows, the melee friends strike from
//! their third second, and the call to arms waits for the quest.

use crate::game_loop::npc::{npc_id_of, npc_template};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::game_loop::space::distance::distance_2d;
use data::model::components::combat::DistrustTarget;
use network::server_packets::play_npc_voice;

pub const TEMPLATE_ID: i32 = 271;
const QUEST: &str = "Q10555_ChargeAtAntharas";
pub const BALTHUS_PHASE: &str = "BALTHUS_PHASE";

pub const ANTHARAS: i32 = 24087;
pub const ANTHARAS_TRANSFORM: i32 = 24088;
const HATCHLING: i32 = 24090;
const GEM_DRAGON: i32 = 24091;
const BOMBER: i32 = 24098;
const CYCLONE: i32 = 24099;
const INVISIBLE_NPC: i32 = 18918;
const TARTI: i32 = 34365;
const STIG: i32 = 34366;
const HERPHAH: i32 = 34367;
const FELLOW: i32 = 34368;
const ATELD: i32 = 34369;
const PAULIA: i32 = 34370;
const RASH: i32 = 34371;
const KNIGHT: i32 = 34372;
const ELENA: i32 = 34379;
const TAKHUN: i32 = 34376;
const BOMBER_TARGETS: [i32; 7] = [TARTI, STIG, HERPHAH, FELLOW, ATELD, PAULIA, RASH];

/// One of the ten: the class they call, the step that call sets, the words of
/// the call, their voice, the first of their four lines, their page, the
/// spells (one picked as often as it stands there), the time between two
/// blows and before the first, and whether they only cast.
struct Friend {
    npc: i32,
    class: i32,
    step: i32,
    call: i32,
    voice: &'static str,
    lines: i32,
    page: &'static str,
    spells: &'static [i32],
    every: u64,
    first: u64,
    caster: bool,
    /// Nobody can pick them out while they fight.
    hidden: bool,
}

#[rustfmt::skip]
const FRIENDS: [Friend; 10] = [
    Friend { npc: 34373, class: 139, step: 4, call: 1_717_991, voice: "roien", lines: 1_717_924, page: "SigelPhoenixKnightRoien/balthus_sigel001.htm", spells: &[32137, 32138], every: 3000, first: 3000, caster: false, hidden: false },
    Friend { npc: 34374, class: 140, step: 5, call: 1_717_992, voice: "brome", lines: 1_717_929, page: "TyrrDoombringerBrome/balthus_tir001.htm", spells: &[32139, 32140], every: 3000, first: 3000, caster: false, hidden: false },
    Friend { npc: 34375, class: 141, step: 6, call: 1_717_993, voice: "mion", lines: 1_717_934, page: "OthellFortuneSeekerMion/balthus_othel001.htm", spells: &[32141, 32142], every: 3000, first: 3000, caster: false, hidden: false },
    Friend { npc: 34382, class: 142, step: 7, call: 1_717_994, voice: "cairin2", lines: 1_717_939, page: "YulGhostSentinelKayleen/balthus_yr001.htm", spells: &[32143, 32144], every: 3000, first: 14000, caster: false, hidden: true },
    Friend { npc: 34378, class: 145, step: 8, call: 1_718_000, voice: "elias", lines: 1_717_944, page: "WynnArcanaLordElias/balthus_wynn001.htm", spells: &[32145, 32146, 32147], every: 3000, first: 14000, caster: false, hidden: true },
    Friend { npc: TAKHUN, class: 144, step: 9, call: 1_717_995, voice: "takun", lines: 1_717_949, page: "IssDoomcryerTakhun/balthus_is001.htm", spells: &[], every: 3000, first: 7000, caster: false, hidden: false },
    Friend { npc: ELENA, class: 146, step: 10, call: 1_717_996, voice: "elena", lines: 1_717_954, page: "AeoreEvasSaintElena/balthus_eolh001.htm", spells: &[], every: 1000, first: 1000, caster: true, hidden: false },
    Friend { npc: 34380, class: 143, step: 11, call: 1_717_997, voice: "oltrian", lines: 1_717_959, page: "FeohStormScreamerUltrian/balthus_feoh001.htm", spells: &[32152, 32153, 32154], every: 4000, first: 7000, caster: true, hidden: true },
    Friend { npc: 34377, class: 190, step: 12, call: 1_717_998, voice: "taria", lines: 1_717_964, page: "EvisceratorTariah/balthus_lenker001.htm", spells: &[GRAVITY_HIT, GRAVITY_HIT, STEEL_MIND], every: 3000, first: 3000, caster: false, hidden: false },
    Friend { npc: 34381, class: 191, step: 13, call: 1_717_999, voice: "narita", lines: 1_717_969, page: "SayhasSeerNarita/balthus_seer001.htm", spells: &[32157], every: 4000, first: 7000, caster: true, hidden: false },
];

/// Whose first move is a blow, their checks a period after it.
const OPEN_WITH_A_BLOW: [i32; 4] = [34382, 34378, 34380, 34381];

const GRAVITY_HIT: i32 = 32155;
/// Tariah's, on herself.
const STEEL_MIND: i32 = 32156;
/// Chain Hydra one time in three, Gust Blade the other two.
const STIG_SPELLS: [i32; 3] = [32135, 32136, 32136];
/// Power Bomber one time in three, Hurricane Storm the other two.
const HERPHAH_SPELLS: [i32; 3] = [32133, 32134, 32134];
const ELEMENTAL_SPIKE: i32 = 32152;
const ENSEMBLE_MELODY: i32 = 32149;
const BRILLIANT_HEAL: i32 = 32150;
const BRILLIANT_RECHARGE: i32 = 32151;
const SALVATION: i32 = 32181;
const ANTHARAS_BREATH: i32 = 32160;
const POWER_BOMBER: i32 = 32166;

type At = (i32, i32, i32, i32);
const GEM_DRAGONS_AT: [At; 2] = [(171_654, 191_155, -11536, 0), (171_562, 190_791, -11536, 0)];
const WAVE_AT: [At; 9] = [
    (171_614, 189_834, -11532, 25544),
    (171_846, 190_102, -11532, 0),
    (171_891, 190_441, -11532, -11464),
    (172_003, 191_171, -11532, 0),
    (172_145, 190_735, -11532, 20240),
    (172_277, 189_867, -11532, -11928),
    (172_544, 190_569, -11532, 11272),
    (172_602, 190_208, -11532, 0),
    (172_660, 189_542, -11532, -10056),
];
/// The bombers come there too.
const BOMBERS_AT: [At; 5] = [
    (171_850, 190_812, -11532, 0),
    (172_035, 189_435, -11532, 13000),
    (172_276, 190_370, -11532, 0),
    (172_406, 191_116, -11532, 0),
    (172_640, 190_889, -11532, -9664),
];
const ANTHARAS_AT: At = (173_773, 190_240, -11501, 32480);
const TRANSFORM_AT: At = (172_504, 190_240, -11536, 32480);
const WOUNDED_AT: At = (171_771, 190_975, -11536, 25797);

const SC_ANTARAS_TRANS: i32 = 139;
const TOP_CENTER: i32 = 2;

const TALK_TO_STIG: i32 = 1_803_444;
const ANTHARAS_HAS_APPEARED: i32 = 1_803_451;
const SUMMONS_YOUNG_DRAGONS: i32 = 1_803_469;
const REINFORCEMENTS: i32 = 1_718_012;
const POLYMORPHED: i32 = 1_718_013;
const HERPHAH_ARRIVED: i32 = 1_803_455;
const HP_HAS_DECREASED: i32 = 1_803_447;
const CRITICAL_INJURIES: i32 = 1_803_448;
const HAS_DISAPPEARED: i32 = 1_803_434;
const DON_T_TAKE_US_LIGHTLY: i32 = 1_717_904;
const WHAT_ARE_YOU_DOING: i32 = 1_717_852;
const AT_LAST: i32 = 1_803_452;
const WON_T_LET_A_GEM_DRAGON: i32 = 1_803_456;
/// Wave 3's talk: who, the line, the voice, and the time to the next one. The
/// last goes back to the fourth.
const WAVE_3: [(i32, i32, &str, u64); 6] = [
    (STIG, 1_717_905, "stig_ep50_battle_3", 5000),
    (HERPHAH, 1_717_914, "herphah_ep50_battle_6", 12000),
    (HERPHAH, 1_717_912, "herphah_ep50_battle_4", 12000),
    (HERPHAH, 1_717_913, "herphah_ep50_battle_5", 15000),
    (HERPHAH, 1_717_910, "herphah_ep50_battle_2", 15000),
    (HERPHAH, 1_717_911, "herphah_ep50_battle_3", 15000),
];
const WAVE_3_AGAIN: usize = 3;
const WEAPONS: std::ops::RangeInclusive<i32> = 48194..=48201;

/// What Tarti is about: 0 at the player's side, then one of these.
pub const TARTI_PART: &str = "tarti";
pub const TARTI_WAITS: i64 = 1;
pub const TARTI_FIGHTS: i64 = 2;
/// Stig has a word for the next dragon who strikes him, and so has Tarti.
const STIG_SPEAKS: &str = "stigSpeaks";
pub const TARTI_SPEAKS: &str = "tartiSpeaks";
const ENDS: &str = "ends";

fn banner(ctx: &mut QuestCtx, world: i32, words: i32, ms: i32) {
    ctx.instance_screen_message_npc_string(world, words, TOP_CENTER, ms, false, &[]);
}

fn later(ctx: &mut QuestCtx, event: &str, world: i32, ms: u64) {
    ctx.add_timer(&format!("{event} {world}"), ms, 0, 0);
}

/// `PlaySound(3, "Npcdialog1.<voice>")` to the whole instance.
pub fn voice(ctx: &mut QuestCtx, world: i32, voice: &str) {
    let pkt = play_npc_voice(&format!("Npcdialog1.{voice}"));
    crate::game_loop::space::instances::broadcast_to_instance(ctx.world, world, &pkt);
}

fn spawn_all(ctx: &mut QuestCtx, npc: i32, places: &[At], world: i32) {
    for &at in places {
        ctx.add_spawn(npc, at, false, 0, world);
    }
}

fn delete_all(ctx: &mut QuestCtx, world: i32, npc: i32) {
    for oid in ctx.instance_alive_npcs(world, npc) {
        ctx.delete_npc_of(oid);
    }
}

/// `npc` where each of `who` stands, `off` to the side.
fn beside(ctx: &mut QuestCtx, world: i32, who: i32, npc: i32, off: i32) {
    for oid in ctx.instance_alive_npcs(world, who) {
        if let Some((x, y, z, _)) = ctx.npc_location(oid) {
            let new = ctx.add_spawn(npc, (x + off, y + off, z, 0), false, 0, world);
            if let Some(new) = new.filter(|_| npc == KNIGHT) {
                ctx.npc_set_invul(new, true);
                ctx.add_timer("KNIGHT", 2000, new, 0);
            }
        }
    }
}

fn blow_up(ctx: &mut QuestCtx, world: i32) {
    for bomber in ctx.instance_alive_npcs(world, BOMBER) {
        ctx.npc_stop_move(bomber);
        ctx.npc_do_cast(bomber, bomber, (POWER_BOMBER, 1));
        ctx.delete_npc_of(bomber);
    }
}

/// The dragon in either shape.
pub fn dragon(ctx: &QuestCtx, world: i32) -> Option<i32> {
    [ANTHARAS, ANTHARAS_TRANSFORM]
        .iter()
        .find_map(|&id| ctx.instance_alive_npcs(world, id).into_iter().next())
}

fn radius(ctx: &QuestCtx, npc: i32) -> f64 {
    npc_template(ctx.world, npc).map_or(0.0, |t| t.collision_radius)
}

/// Whether `npc` has come within `range` of `target`; if not, it runs there.
fn reaches(ctx: &mut QuestCtx, npc: i32, target: i32, range: i32) -> bool {
    let Some(far) = distance_2d(ctx.world, npc, target) else {
        return false;
    };
    if far <= f64::from(range) + radius(ctx, npc) + radius(ctx, target) {
        ctx.npc_stop_move(npc);
        return true;
    }
    if let Some((x, y, z, _)) = ctx.npc_location(target) {
        ctx.npc_set_running(npc);
        ctx.npc_move_to(npc, (x, y, z));
    }
    false
}

/// One spell at the target, from where its range lets the caster stand.
pub fn cast_at(ctx: &mut QuestCtx, npc: i32, target: i32, spell: i32) {
    let range = ctx
        .world
        .data
        .skill_data
        .get(spell, 1)
        .map_or(0, |s| s.cast_range);
    if reaches(ctx, npc, target, range.max(100)) {
        ctx.npc_do_cast(npc, target, (spell, 1));
    }
}

/// One time in three a spell, else a blow.
fn fight(ctx: &mut QuestCtx, npc: i32, target: i32, spells: &[i32]) {
    if !spells.is_empty() && ctx.roll(1000) <= 333 {
        let spell = spells[ctx.roll(spells.len() as i32) as usize];
        if spell == STEEL_MIND {
            ctx.npc_do_cast(npc, npc, (spell, 1));
        } else {
            cast_at(ctx, npc, target, spell);
        }
    } else if reaches(ctx, npc, target, 60) {
        ctx.npc_do_auto_attack(npc, target);
    }
}

/// Ateld keeps from 200 to 300 off the dragon.
fn keep_off(ctx: &mut QuestCtx, npc: i32, target: i32) {
    let Some(far) = distance_2d(ctx.world, npc, target) else {
        return;
    };
    if (200.0..=300.0).contains(&far) {
        ctx.npc_do_cast(npc, target, (ELEMENTAL_SPIKE, 1));
        return;
    }
    let (Some((x, y, z, _)), Some((tx, ty, ..))) =
        (ctx.npc_location(npc), ctx.npc_location(target))
    else {
        return;
    };
    let share = 250.0 / far.max(1.0);
    let along = |from: i32, to: i32| to + (f64::from(from - to) * share) as i32;
    ctx.npc_set_running(npc);
    ctx.npc_move_to(npc, (along(x, tx), along(y, ty), z));
}

/// Whom a knight holds back.
const PREY: &str = "prey";

/// A knight goes for a young dragon by them — 200 about while the gem dragons
/// come, 60 once the dragon is here — and keeps at it while it lives; then
/// they stand.
///
/// J, fixed: `BalthusKnights` gave the order through `asAttackable()`, which a
/// knight, being folk, is not, so the order never came and they stood by.
fn hold_back(ctx: &mut QuestCtx, knight: i32, world: i32) {
    let prey = ctx.npc_var_int_of(knight, PREY);
    let prey = if prey != 0 {
        if ctx.is_oid_dead(prey) {
            return;
        }
        prey
    } else {
        let range = match ctx.instance_status(world) {
            0 => 200,
            3 => 60,
            _ => return,
        };
        let Some(prey) = ctx
            .visible_npcs(knight, Some(range))
            .into_iter()
            .find(|&n| {
                matches!(npc_id_of(ctx.world, n), Some(HATCHLING | GEM_DRAGON))
                    && !ctx.is_oid_dead(n)
            })
        else {
            return;
        };
        ctx.set_npc_var_int_of(knight, PREY, prey);
        prey
    };
    ctx.add_timer("KNIGHT", 3000, knight, 0);
    if reaches(ctx, knight, prey, 60) {
        ctx.npc_do_auto_attack(knight, prey);
    }
}

/// Elena heals the player when they need it; her following them is another
/// clock's, and does not keep her from it.
fn tend(ctx: &mut QuestCtx, elena: i32, player: i32) {
    if ctx.is_oid_dead(player) {
        return;
    }
    let spell = if ctx.hp_fraction_of(player) < 0.8 {
        BRILLIANT_HEAL
    } else if ctx.mp_fraction_of(player) < 0.4 {
        BRILLIANT_RECHARGE
    } else {
        return;
    };
    ctx.npc_do_cast(elena, player, (spell, 1));
}

/// Further than `walk` from the player the NPC goes after them, further than
/// `jump` it is there at once. Whether it had to.
pub fn stay_near(
    ctx: &mut QuestCtx,
    npc: i32,
    player: i32,
    walk: f64,
    jump: f64,
    x_off: (i32, i32),
) -> bool {
    let (Some(far), Some((x, y, z, _))) = (
        distance_2d(ctx.world, npc, player),
        ctx.npc_location(player),
    ) else {
        return false;
    };
    if far <= walk {
        return false;
    }
    if far > jump {
        ctx.npc_teleport(npc, (x, y, z + 50));
    } else {
        ctx.npc_set_running(npc);
    }
    let dx = x_off.0 + ctx.roll(x_off.1 - x_off.0 + 1);
    let dy = ctx.roll(201) - 100;
    ctx.npc_move_to(npc, (x + dx, y + dy, z + 50));
    true
}

fn set_step(ctx: &mut QuestCtx, world: i32, step: i32) {
    if let Some(player) = ctx.instance_first_player(world) {
        ctx.with_player_quest(player, QUEST, |q| {
            if q.is_started() {
                q.set_cond(step, false);
            }
        });
    }
}

fn first_class(ctx: &mut QuestCtx, world: i32) -> i32 {
    match ctx.instance_first_player(world) {
        Some(player) => {
            ctx.retarget(player);
            ctx.player_class_id()
        }
        None => -1,
    }
}

fn send_gem_dragon(ctx: &mut QuestCtx, world: i32) {
    let Some(stig) = ctx.instance_npc(world, STIG) else {
        return;
    };
    let at = GEM_DRAGONS_AT[ctx.roll(2) as usize];
    if let Some(dragon) = ctx.add_spawn(GEM_DRAGON, at, false, 0, world) {
        ctx.npc_set_running(dragon);
        ctx.npc_add_damage_hate(dragon, stig, 1.0, 99999.0);
        // Folk is no prey of a monster's, however it hates them.
        ctx.world
            .objects
            .add_components(&dragon, DistrustTarget(stig));
        ctx.seed_npc_attack(dragon, stig);
    }
}

/// The fifth gem dragon is dead: the young ones burst, and Antharas comes.
fn start_antharas(ctx: &mut QuestCtx, world: i32) {
    let Some(stig) = ctx.instance_npc(world, STIG) else {
        return;
    };
    ctx.set_instance_status(world, 2);
    for young in [HATCHLING, GEM_DRAGON] {
        beside(ctx, world, young, BOMBER, 0);
        beside(ctx, world, young, CYCLONE, 0);
        delete_all(ctx, world, young);
    }
    ctx.npc_say_of(stig, DON_T_TAKE_US_LIGHTLY);
    later(ctx, "YOUNG_BURST", world, 3000);
}

fn friends_arrive(ctx: &mut QuestCtx, world: i32) {
    let class = first_class(ctx, world);
    for npc in ctx.spawn_instance_group(world, "balthus_anta_2523_02m3") {
        let Some(friend) = friend_of(ctx, npc) else {
            continue;
        };
        ctx.npc_set_invul(npc, true);
        ctx.npc_stay_put(npc);
        // Kayleen, Elias, Ultrian and Narita open with a blow at `first` and
        // start their check (`CheckTask`) only a period later.
        let opening = if OPEN_WITH_A_BLOW.contains(&friend.npc) {
            "OPENING"
        } else {
            "FIGHT"
        };
        ctx.add_timer(opening, friend.first, npc, 0);
        if friend.class == class {
            ctx.add_timer("TALK", 15000, npc, 0);
        }
        if [TAKHUN, ELENA].contains(&friend.npc) {
            ctx.add_timer("BLESS", 2000, npc, 0);
        }
        if friend.npc == ELENA {
            ctx.add_timer("HEAL", 5000, npc, 0);
        }
    }
}

fn friend_of(ctx: &QuestCtx, npc: i32) -> Option<&'static Friend> {
    let id = npc_id_of(ctx.world, npc)?;
    FRIENDS.iter().find(|f| f.npc == id)
}

/// The dragon changes his shape: the friend of the player's class sits down
/// wounded, the others draw back.
fn transform(ctx: &mut QuestCtx, world: i32) {
    if let Some(player) = ctx.instance_first_player(world) {
        ctx.npc_abort_cast(player);
        ctx.retarget(player);
        ctx.clear_player_target();
    }
    delete_all(ctx, world, ANTHARAS);
    ctx.add_spawn(INVISIBLE_NPC, ANTHARAS_AT, false, 0, world);
    let class = first_class(ctx, world);
    for friend in &FRIENDS {
        if friend.class != class {
            continue;
        }
        if let Some(npc) = ctx.instance_npc(world, friend.npc) {
            let (x, y, z, heading) = WOUNDED_AT;
            ctx.npc_abort_cast(npc);
            ctx.npc_stop_move(npc);
            ctx.npc_set_targetable(npc, true);
            crate::game_loop::npc::relocate_npc(ctx.world, npc, x, y, z, heading);
        }
    }
    later(ctx, "FRIENDS_LEAVE", world, 5000);
    for player in ctx.instance_players(world) {
        ctx.play_movie(player, SC_ANTARAS_TRANS);
    }
    ctx.set_instance_status(world, 4);
    ctx.set_instance_param(world, TARTI_PART, TARTI_WAITS);
    later(ctx, "POLYMORPHED", world, 8000);
}

fn call_to_arms(ctx: &mut QuestCtx, world: i32) {
    let Some(player) = ctx.instance_first_player(world) else {
        return;
    };
    if ctx.with_player_quest(player, QUEST, |q| q.is_started()) != Some(true) {
        return;
    }
    let class = first_class(ctx, world);
    let Some(friend) = FRIENDS.iter().find(|f| f.class == class) else {
        return;
    };
    let name = ctx.player_name();
    ctx.instance_screen_message_npc_string(world, friend.call, TOP_CENTER, 60000, false, &[&name]);
    set_step(ctx, world, friend.step);
}

/// The dragon is beaten, if not dead.
fn beaten(ctx: &mut QuestCtx, world: i32, ms: u64) {
    if ctx.instance_param(world, ENDS) == 0 {
        ctx.set_instance_param(world, ENDS, 1);
        for n in 0..WAVE_3.len() {
            ctx.cancel_timer(&format!("WAVE_3_{n} {world}"), 0, 0);
        }
        later(ctx, "END", world, ms);
    }
}

fn take_weapons(ctx: &mut QuestCtx) {
    for weapon in WEAPONS {
        let count = ctx.quest_items_count(weapon);
        if count > 0 {
            ctx.take_items(weapon, count);
        }
    }
}

fn scene(ctx: &mut QuestCtx, event: &str, world: i32) {
    if let Some(n) = event.strip_prefix("WAVE_3_") {
        let n: usize = n.parse().unwrap_or(0);
        let (who, line, sound, next) = WAVE_3[n];
        if let Some(npc) = ctx.instance_npc(world, who) {
            ctx.npc_say_of(npc, line);
            voice(ctx, world, sound);
        }
        let n = if n + 1 == WAVE_3.len() {
            WAVE_3_AGAIN
        } else {
            n + 1
        };
        return later(ctx, &format!("WAVE_3_{n}"), world, next);
    }
    // The two waves differ in the young who come alone.
    let (wave, young, off) = if event.starts_with("2_") {
        ("2_", GEM_DRAGON, 35)
    } else {
        ("1_", HATCHLING, 20)
    };
    match event.strip_prefix(wave).unwrap_or(event) {
        "CONTINUE" if ctx.instance_status(world) == 1 => send_gem_dragon(ctx, world),
        "YOUNG_BURST" => {
            if let Some(stig) = ctx.instance_npc(world, STIG) {
                ctx.npc_say_of(stig, WHAT_ARE_YOU_DOING);
            }
            blow_up(ctx, world);
            delete_all(ctx, world, KNIGHT);
            later(ctx, "CYCLONES_GO", world, 1000);
        }
        "CYCLONES_GO" => {
            delete_all(ctx, world, CYCLONE);
            later(ctx, "ANTHARAS", world, 7000);
        }
        "ANTHARAS" => {
            for npc in ctx.spawn_instance_group(world, "balthus_anta_2523_01m1") {
                ctx.npc_stay_put(npc);
            }
            banner(ctx, world, ANTHARAS_HAS_APPEARED, 10000);
            ctx.set_instance_param(world, TARTI_PART, TARTI_WAITS);
            later(ctx, "ANTHARAS_MOVES", world, 4000);
            later(ctx, "FRIENDS", world, 11000);
            later(ctx, "TARTI_FIGHTS", world, 18000);
            later(ctx, "1_CYCLONES", world, 60000);
            if let Some(stig) = ctx.instance_npc(world, STIG) {
                ctx.npc_stay_put(stig);
                ctx.add_timer("FIGHT", 18000, stig, 0);
            }
        }
        "ANTHARAS_MOVES" => {
            let to = ctx.instance_template_location(world, "middlePointRoom");
            if let (Some(npc), Some((x, y, z, _))) = (dragon(ctx, world), to) {
                ctx.npc_set_running(npc);
                ctx.npc_move_to(npc, (x, y, z));
            }
        }
        "FRIENDS" => {
            ctx.set_instance_status(world, 3);
            friends_arrive(ctx, world);
            later(ctx, "AT_LAST", world, 1000);
        }
        "AT_LAST" => {
            if let Some(stig) = ctx.instance_npc(world, STIG) {
                ctx.npc_say_of(stig, AT_LAST);
            }
        }
        "TARTI_FIGHTS" => ctx.set_instance_param(world, TARTI_PART, TARTI_FIGHTS),
        "CYCLONES" => {
            banner(ctx, world, SUMMONS_YOUNG_DRAGONS, 5000);
            spawn_all(ctx, CYCLONE, &WAVE_AT, world);
            later(ctx, &format!("{wave}YOUNG"), world, 4000);
        }
        "YOUNG" => {
            beside(ctx, world, CYCLONE, young, 0);
            later(ctx, &format!("{wave}KNIGHTS"), world, 4000);
        }
        "KNIGHTS" => {
            beside(ctx, world, young, KNIGHT, off);
            delete_all(ctx, world, CYCLONE);
            banner(ctx, world, REINFORCEMENTS, 5000);
            later(ctx, &format!("{wave}BOMBERS"), world, 30000);
        }
        "BOMBERS" => {
            beside(ctx, world, young, BOMBER, 0);
            delete_all(ctx, world, young);
            later(ctx, &format!("{wave}BURST"), world, 2000);
        }
        "BURST" => {
            blow_up(ctx, world);
            delete_all(ctx, world, KNIGHT);
            if wave == "1_" {
                later(ctx, "2_CYCLONES", world, 10000);
            } else {
                later(ctx, "TRANSFORM", world, 2000);
            }
        }
        "TRANSFORM" => transform(ctx, world),
        "FRIENDS_LEAVE" => {
            let class = first_class(ctx, world);
            for friend in FRIENDS.iter().filter(|f| f.class != class) {
                delete_all(ctx, world, friend.npc);
            }
        }
        "POLYMORPHED" => {
            banner(ctx, world, POLYMORPHED, 5000);
            later(ctx, "OTHER_SHAPE", world, 5000);
        }
        "OTHER_SHAPE" => {
            ctx.add_spawn(ANTHARAS_TRANSFORM, TRANSFORM_AT, false, 0, world);
            later(ctx, "HERPHAH", world, 1000);
            later(ctx, "WAVE_3_0", world, 2000);
            later(ctx, "TARTI_FIGHTS", world, 13000);
        }
        "HERPHAH" => {
            banner(ctx, world, HERPHAH_ARRIVED, 5000);
            for npc in ctx.spawn_instance_group(world, "balthus_anta_2523_02m4") {
                ctx.npc_set_invul(npc, true);
                ctx.npc_stay_put(npc);
                let first = match npc_id_of(ctx.world, npc) {
                    Some(ATELD) => {
                        ctx.npc_set_targetable(npc, false);
                        15000
                    }
                    Some(PAULIA) => 15000,
                    _ => 1000,
                };
                ctx.add_timer("FIGHT", first, npc, 0);
            }
            later(ctx, "CALL_TO_ARMS", world, 2000);
        }
        "CALL_TO_ARMS" => call_to_arms(ctx, world),
        "BOMBERS_COME" => {
            spawn_all(ctx, BOMBER, &WAVE_AT, world);
            spawn_all(ctx, BOMBER, &BOMBERS_AT, world);
            later(ctx, "BOMBERS_RUN", world, 1000);
        }
        "BOMBERS_RUN" => {
            let mut targets = ctx.instance_players(world);
            for id in BOMBER_TARGETS {
                targets.extend(ctx.instance_alive_npcs(world, id));
            }
            for bomber in ctx.instance_alive_npcs(world, BOMBER) {
                if targets.is_empty() {
                    break;
                }
                let target = targets[ctx.roll(targets.len() as i32) as usize];
                if let Some((x, y, z, _)) = ctx.npc_location(target) {
                    ctx.npc_set_running(bomber);
                    ctx.npc_move_to(bomber, (x, y, z));
                }
            }
            later(ctx, "BOMBERS_BURST", world, 14000);
        }
        "BOMBERS_BURST" => blow_up(ctx, world),
        "END" => {
            delete_all(ctx, world, ANTHARAS_TRANSFORM);
            banner(ctx, world, HAS_DISAPPEARED, 5000);
            later(ctx, "PART", world, 1000);
        }
        "PART" => {
            for npc in [TARTI, STIG, FELLOW, ATELD, PAULIA, RASH] {
                delete_all(ctx, world, npc);
            }
            ctx.set_instance_status(world, 5);
            if let Some(herphah) = ctx.instance_npc(world, HERPHAH) {
                ctx.npc_abort_cast(herphah);
                ctx.npc_stop_move(herphah);
                set_step(ctx, world, 15);
            }
        }
        "LEAVE" => {
            for player in ctx.instance_players(world) {
                ctx.retarget(player);
                take_weapons(ctx);
            }
            ctx.finish_instance(world, 0);
        }
        _ => {}
    }
}

/// What a helper does on their own clock.
fn helper(ctx: &mut QuestCtx, event: &str, npc: i32, world: i32) {
    let friend = friend_of(ctx, npc);
    let ends = if friend.is_some() { 4 } else { 5 };
    if ctx.instance_status(world) >= ends {
        return;
    }
    let player = ctx.instance_first_player(world);
    match (event, friend) {
        ("BLESS", Some(friend)) => {
            if let Some(player) = player {
                let spell = if friend.npc == ELENA {
                    SALVATION
                } else {
                    ENSEMBLE_MELODY
                };
                ctx.npc_stop_move(npc);
                ctx.npc_do_cast(npc, player, (spell, 1));
            }
        }
        ("TALK", Some(friend)) => {
            ctx.add_timer("TALK", 15000, npc, 0);
            let n = ctx.roll(4);
            ctx.npc_say_of(npc, friend.lines + n);
            voice(
                ctx,
                world,
                &format!("{}_ep50_battle_{}", friend.voice, n + 1),
            );
        }
        ("FIGHT", Some(friend)) if friend.npc == ELENA => {
            ctx.add_timer("FIGHT", friend.every, npc, 0);
            if let Some(player) = player {
                stay_near(ctx, npc, player, 300.0, 600.0, (-100, 100));
            }
        }
        ("HEAL", Some(_)) => {
            ctx.add_timer("HEAL", 1000, npc, 0);
            if let Some(player) = player {
                tend(ctx, npc, player);
            }
        }
        ("OPENING", Some(friend)) => {
            ctx.add_timer("FIGHT", friend.every, npc, 0);
            if friend.hidden && ctx.is_targetable(npc) {
                ctx.npc_set_targetable(npc, false);
            }
            if let Some(dragon) = dragon(ctx, world) {
                fight(ctx, npc, dragon, &[]);
            }
        }
        ("FIGHT", Some(friend)) => {
            ctx.add_timer("FIGHT", friend.every, npc, 0);
            if friend.hidden && ctx.is_targetable(npc) {
                ctx.npc_set_targetable(npc, false);
            }
            let Some(dragon) = dragon(ctx, world) else {
                return;
            };
            if friend.caster {
                // Six in ten the first spell, and again the second.
                let mut pick = 0;
                while pick + 1 < friend.spells.len() && ctx.roll(100) > 60 {
                    pick += 1;
                }
                cast_at(ctx, npc, dragon, friend.spells[pick]);
            } else {
                fight(ctx, npc, dragon, friend.spells);
            }
        }
        ("KNIGHT", None) => hold_back(ctx, npc, world),
        ("FIGHT", None) => {
            ctx.add_timer("FIGHT", 3000, npc, 0);
            let Some(dragon) = dragon(ctx, world) else {
                return;
            };
            match npc_id_of(ctx.world, npc) {
                Some(ATELD) => keep_off(ctx, npc, dragon),
                Some(STIG) => fight(ctx, npc, dragon, &STIG_SPELLS),
                Some(HERPHAH) => fight(ctx, npc, dragon, &HERPHAH_SPELLS),
                _ => fight(ctx, npc, dragon, &[]),
            }
        }
        _ => {}
    }
}

const FIRST_TALK_NPCS: &[i32] = &[
    STIG, HERPHAH, 34373, 34374, 34375, TAKHUN, 34377, 34378, ELENA, 34380, 34381, 34382,
];

pub struct AntharasNest;

impl QuestScript for AntharasNest {
    fn id(&self) -> i32 {
        -1
    }

    fn name(&self) -> &'static str {
        "AntharasNest"
    }

    fn html_dir(&self) -> &'static str {
        "ai/others/BalthusKnights/Helper"
    }

    fn start_npcs(&self) -> &[i32] {
        &[]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[]
    }

    fn first_talk_npcs(&self) -> &[i32] {
        FIRST_TALK_NPCS
    }

    fn kill_npcs(&self) -> &[i32] {
        &[GEM_DRAGON]
    }

    fn creature_death_npcs(&self) -> &[i32] {
        &[ANTHARAS_TRANSFORM]
    }

    fn damage_received_npcs(&self) -> &[i32] {
        &[STIG]
    }

    fn skill_see_npcs(&self) -> &[i32] {
        &[ANTHARAS_TRANSFORM]
    }

    fn instance_templates(&self) -> &[i32] {
        &[TEMPLATE_ID]
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        let world = ctx.player_instance();
        let inside = ctx.instance_template(world) == TEMPLATE_ID;
        match event {
            "enterInstance" => {
                let goes = ctx.with_other_quest(QUEST, |q| {
                    let goes = q.is_started();
                    if goes {
                        q.set_cond(1, true);
                        q.set_var(&GEM_DRAGON.to_string(), "0".to_string());
                    }
                    goes
                });
                if goes == Some(true) {
                    ctx.set_player_var_int(BALTHUS_PHASE, 2);
                    ctx.enter_instance(TEMPLATE_ID);
                }
            }
            "startGemDragonsAttack" if inside && ctx.instance_status(world) == 0 => {
                ctx.set_instance_status(world, 1);
                send_gem_dragon(ctx, world);
            }
            "startAntharasProgress" if inside && ctx.instance_status(world) == 1 => {
                start_antharas(ctx, world);
            }
            _ => {}
        }
        None
    }

    fn on_instance_enter(&self, ctx: &mut QuestCtx, instance_id: i32, first_enter: bool) {
        ctx.send_screen_message_npc_string(TALK_TO_STIG, TOP_CENTER, 10000);
        if !first_enter {
            return;
        }
        ctx.set_instance_param(instance_id, STIG_SPEAKS, 1);
        ctx.set_instance_param(instance_id, TARTI_SPEAKS, 1);
        if let Some(stig) = ctx.instance_npc(instance_id, STIG) {
            ctx.npc_set_invul(stig, true);
        }
        for knight in ctx.instance_alive_npcs(instance_id, KNIGHT) {
            ctx.npc_set_invul(knight, true);
            let young = if ctx.roll(2) == 1 {
                GEM_DRAGON
            } else {
                HATCHLING
            };
            if let Some(at) = ctx.npc_location(knight) {
                ctx.add_spawn(young, (at.0, at.1, at.2, 0), true, 0, instance_id);
            }
            ctx.add_timer("KNIGHT", 2000, knight, 0);
        }
    }

    fn on_instance_leave(&self, ctx: &mut QuestCtx, _instance_id: i32) {
        take_weapons(ctx);
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        let world = ctx.npc_instance();
        let status = ctx.instance_status(world);
        match ctx.npc_id {
            STIG => Some(
                if ctx.player_var_int(BALTHUS_PHASE, 1) == 2 {
                    "StigMachFriend/stig_friend001.htm"
                } else {
                    "StigMachFriend/stig_friend002.htm"
                }
                .to_string(),
            ),
            HERPHAH if status == 5 => {
                let player = ctx.player;
                let started = ctx.with_player_quest(player, QUEST, |q| {
                    let started = q.is_started();
                    if started {
                        q.set_cond(16, false);
                    }
                    started
                });
                if started == Some(true) {
                    later(ctx, "LEAVE", world, 5000);
                }
                Some("Herphah/herphah_friend001.htm".to_string())
            }
            id if status >= 4 => {
                let class = ctx.player_class_id();
                FRIENDS
                    .iter()
                    .find(|f| f.npc == id && f.class == class)
                    .map(|f| f.page.to_string())
            }
            _ => None,
        }
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let world = ctx.npc_instance();
        if ctx.instance_template(world) == TEMPLATE_ID && ctx.instance_status(world) == 1 {
            ctx.set_instance_param(world, STIG_SPEAKS, 1);
            ctx.set_instance_param(world, TARTI_SPEAKS, 1);
            later(ctx, "CONTINUE", world, 4000);
        }
    }

    fn on_creature_death(&self, ctx: &mut QuestCtx, _killer: i32) {
        let world = ctx.npc_instance();
        if ctx.instance_template(world) == TEMPLATE_ID {
            beaten(ctx, world, 1000);
        }
    }

    fn on_damage_received(
        &self,
        ctx: &mut QuestCtx,
        attacker: i32,
        _damage: f64,
        _skill: bool,
    ) -> Option<crate::game_loop::quests::DamageReturn> {
        let world = ctx.npc_instance();
        if ctx.instance_template(world) != TEMPLATE_ID || ctx.instance_status(world) != 1 {
            return None;
        }
        // `onCreatureAttacked` in status 1: `setTarget(attacker)` and
        // `addAttackDesire` — Stig fights back.
        let stig = ctx.npc;
        ctx.npc_attack_desire(stig, attacker);
        if ctx.instance_param(world, STIG_SPEAKS) == 1 {
            ctx.set_instance_param(world, STIG_SPEAKS, 0);
            ctx.npc_say(WON_T_LET_A_GEM_DRAGON);
            let n = 1 + ctx.roll(2);
            voice(ctx, world, &format!("stig_ep50_battle_{n}"));
        }
        None
    }

    fn on_skill_see(&self, ctx: &mut QuestCtx, skill_id: i32, _level: i32, _targets: &[i32]) {
        let (npc, world) = (ctx.npc, ctx.npc_instance());
        if skill_id != ANTHARAS_BREATH
            || ctx.instance_template(world) != TEMPLATE_ID
            || ctx.is_oid_dead(npc)
            || ctx.instance_param(world, ENDS) != 0
        {
            return;
        }
        let wound = ctx.npc_max_hp(npc) / 5.0;
        ctx.npc_reduce_current_hp(npc, wound, npc);
        if ctx.hp_fraction_of(npc) <= 0.5 {
            banner(ctx, world, CRITICAL_INJURIES, 5000);
            beaten(ctx, world, 5000);
        } else {
            banner(ctx, world, HP_HAS_DECREASED, 5000);
            later(ctx, "BOMBERS_COME", world, 5000);
        }
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        if ctx.npc != 0 {
            let (npc, world) = (ctx.npc, ctx.npc_instance());
            if ctx.instance_template(world) == TEMPLATE_ID {
                helper(ctx, event, npc, world);
            }
        } else if let Some((event, world)) = event.split_once(' ') {
            let world = world.parse().unwrap_or(0);
            if ctx.instance_template(world) == TEMPLATE_ID {
                scene(ctx, event, world);
            }
        }
    }
}

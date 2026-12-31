//! `handlers/items/FatedSupportBox` and `PaulinasSupportBox`: boxes that
//! open into a class-appropriate box or gear set. The choice is a table on
//! race and class category, so each handler reduces to "pick the rewards,
//! then swap the box for them".

use crate::game_loop::character::inventory;
use crate::game_loop::helpers;
use crate::game_loop::world::World;
use network::server_packets::{SmParam, sm_ids, system_message_with};

// `Race` ordinals.
const HUMAN: i32 = 0;
const ELF: i32 = 1;
const DARK_ELF: i32 = 2;
const ORC: i32 = 3;
const DWARF: i32 = 4;
const KAMAEL: i32 = 5;
const ERTHEIA: i32 = 6;

// `PlayerClass` ids the tables single out.
const GLADIATOR: i32 = 2;
const WARLORD: i32 = 3;
const DUELIST: i32 = 88;
const DREADNOUGHT: i32 = 89;
const TYRR_DUELIST: i32 = 152;
const TYRR_DREADNOUGHT: i32 = 153;
const TYRR_TITAN: i32 = 154;
const TYRR_GRAND_KHAVATARI: i32 = 155;

/// What the tables read about the opener.
struct Opener {
    race: i32,
    class_id: i32,
    level: i32,
    mage: bool,
}

impl Opener {
    fn of(world: &World, player: i32) -> Option<Self> {
        let p = world
            .objects
            .get_component::<data::model::Player>(&player)?;
        let class_id = p.class_id;
        Some(Self {
            race: p.race,
            class_id,
            level: p.level,
            mage: data::model::class_names::is_mage(class_id),
        })
    }

    fn cat(&self, world: &World, category: &str) -> bool {
        world.data.categories.contains(category, self.class_id)
    }
}

/// How both handlers begin: who opens the box and the box's item id. `None`
/// without them, or with a bag too full, which is said.
fn opening(
    world: &World,
    client_id: u32,
    player: i32,
    item_object_id: i32,
) -> Option<(Opener, i32)> {
    let opener = Opener::of(world, player)?;
    let item_id = inventory::item_id_of(world, player, item_object_id)?;
    (!inventory_full(world, client_id, player)).then_some((opener, item_id))
}

/// The shared tail of both handlers: `isInventoryUnder80(false)`, then the
/// box is destroyed and each reward added with its "You have earned" line.
fn swap_box(
    world: &mut World,
    client_id: u32,
    player: i32,
    item_object_id: i32,
    rewards: &[(i32, i64)],
) {
    super::etc_item::destroy_used_item(world, player, item_object_id);
    for &(item_id, count) in rewards {
        inventory::give_item_with_earned_message(world, client_id, player, item_id, count);
    }
}

fn inventory_full(world: &World, client_id: u32, player: i32) -> bool {
    if crate::game_loop::stats::weight::is_inventory_under_80(world, player) {
        return false;
    }
    helpers::send_to_client(
        world,
        client_id,
        system_message_with(
            sm_ids::YOU_VE_EXCEEDED_THE_LIMIT_AND_CANNOT_RETRIEVE_THE_ITEM_PLEASE_CHECK_YOUR_LIMIT_IN_THE_INVENTORY,
            &[],
        ),
    );
    true
}

fn unsuitable(world: &World, client_id: u32, item_id: i32) {
    helpers::send_to_client(
        world,
        client_id,
        system_message_with(
            sm_ids::S1_CANNOT_BE_USED_DUE_TO_UNSUITABLE_TERMS,
            &[SmParam::ItemName(item_id)],
        ),
    );
}

/// `FatedSupportBox.onItemUse` (item 37314).
pub(super) fn use_fated_box(
    world: &mut World,
    client_id: u32,
    player: i32,
    item_object_id: i32,
) -> bool {
    const BOX_ERTHEIA_WIZARD: i32 = 26229;
    const BOX_ERTHEIA_FIGHTER: i32 = 26230;
    const BOX_FIGHTER: i32 = 37315;
    const BOX_WIZARD: i32 = 37316;
    const BOX_WARRIOR: i32 = 37317;
    const BOX_ROGUE: i32 = 37318;
    const BOX_KAMAEL: i32 = 37319;
    const BOX_ORC_FIGHTER: i32 = 37320;
    const BOX_ORC_WIZARD: i32 = 37321;

    let Some((o, item_id)) = opening(world, client_id, player, item_object_id) else {
        return false;
    };
    // "Characters that have gone through their 2nd class transfer/1st
    // liberation will be able to open the Fated Support Box at level 40."
    if o.level < 40
        || o.cat(world, "FIRST_CLASS_GROUP")
        || (o.race != ERTHEIA && o.cat(world, "SECOND_CLASS_GROUP"))
    {
        unsuitable(world, client_id, item_id);
        return false;
    }
    // Past level 84 the box goes and nothing comes out; Java's own text.
    if o.level > 84 {
        super::etc_item::destroy_used_item(world, player, item_object_id);
        helpers::send_message(
            world,
            client_id,
            "Fated Support Box was removed because your level has exceeded the maximum requirement.",
        );
        return true;
    }
    let reward = match o.race {
        HUMAN | ELF | DARK_ELF | DWARF => {
            if o.mage {
                BOX_WIZARD
            } else if o.cat(world, "SUB_GROUP_ROGUE") {
                BOX_ROGUE
            } else if o.cat(world, "SUB_GROUP_KNIGHT") {
                BOX_FIGHTER
            } else {
                BOX_WARRIOR
            }
        }
        ORC if o.mage => BOX_ORC_WIZARD,
        ORC => BOX_ORC_FIGHTER,
        KAMAEL => BOX_KAMAEL,
        ERTHEIA if o.mage => BOX_ERTHEIA_WIZARD,
        ERTHEIA => BOX_ERTHEIA_FIGHTER,
        _ => {
            unsuitable(world, client_id, item_id);
            return false;
        }
    };
    swap_box(world, client_id, player, item_object_id, &[(reward, 1)]);
    true
}

/// The five `PaulinasSupportBox` boxes, D to R.
const BOX_D_GRADE: i32 = 46849;
const BOX_C_GRADE: i32 = 46850;
const BOX_A_GRADE: i32 = 46851;
const BOX_S_GRADE: i32 = 46852;
const BOX_R_GRADE: i32 = 46919;

/// One grade's reward ids, in Java's constant names.
struct Grade {
    heavy: i32,
    light: i32,
    robe: i32,
    sword: i32,
    gsword: i32,
    blunt: i32,
    fist: i32,
    spear: i32,
    bow: i32,
    arrows: (i32, i64),
    dagger: i32,
    staff: i32,
    dualsword: i32,
    ancient: i32,
    rapier: i32,
    crossbow: i32,
    bolts: (i32, i64),
}

const D: Grade = Grade {
    heavy: 46837,
    light: 46838,
    robe: 46839,
    sword: 46791,
    gsword: 46792,
    blunt: 46793,
    fist: 46794,
    spear: 0,
    bow: 46795,
    arrows: (0, 0),
    dagger: 46796,
    staff: 46797,
    dualsword: 0,
    ancient: 46798,
    rapier: 46799,
    crossbow: 46800,
    bolts: (9633, 2000),
};

const C: Grade = Grade {
    heavy: 46840,
    light: 46841,
    robe: 46842,
    sword: 46801,
    gsword: 46802,
    blunt: 46803,
    fist: 46804,
    spear: 46805,
    bow: 46806,
    arrows: (1342, 3000),
    dagger: 46807,
    staff: 46808,
    dualsword: 46809,
    ancient: 46810,
    rapier: 46811,
    crossbow: 46812,
    bolts: (9634, 3000),
};

const A: Grade = Grade {
    heavy: 46843,
    light: 46844,
    robe: 46845,
    sword: 46813,
    gsword: 46814,
    blunt: 46815,
    fist: 46816,
    spear: 46817,
    bow: 46818,
    arrows: (1344, 3000),
    dagger: 46819,
    staff: 46820,
    dualsword: 46821,
    ancient: 46822,
    rapier: 46823,
    crossbow: 46824,
    bolts: (9636, 3000),
};

const S: Grade = Grade {
    heavy: 46846,
    light: 46847,
    robe: 46848,
    sword: 46825,
    gsword: 46826,
    blunt: 46827,
    fist: 46828,
    spear: 46829,
    bow: 46830,
    arrows: (1345, 5000),
    dagger: 46831,
    staff: 46832,
    dualsword: 46833,
    ancient: 46834,
    rapier: 46835,
    crossbow: 46836,
    bolts: (9637, 5000),
};

/// The D-grade table: Java's own branches, by the `RECOM_*` categories.
fn d_grade_rewards(world: &World, o: &Opener) -> Vec<(i32, i64)> {
    let g = &D;
    match o.race {
        HUMAN | ELF | DARK_ELF => {
            if o.cat(world, "RECOM_MAGIC_GROUP") {
                vec![(g.robe, 1), (g.staff, 1)]
            } else if o.cat(world, "RECOM_ROGUE_GROUP") {
                vec![(g.light, 1), (g.dagger, 1)]
            } else if o.cat(world, "RECOM_WARRIOR_GROUP") {
                vec![(g.heavy, 1), (g.sword, 1)]
            } else if o.cat(world, "RECOM_KNIGHT_GROUP") {
                vec![(g.heavy, 1), (g.gsword, 1)]
            } else {
                Vec::new()
            }
        }
        DWARF if o.cat(world, "DWARF_BOUNTY_CLASS") => vec![(g.light, 1), (g.dagger, 1)],
        DWARF => vec![(g.heavy, 1), (g.blunt, 1)],
        ORC => orc_rewards(world, o, g),
        KAMAEL if o.cat(world, "KAMAEL_FEMALE_MAIN_OCCUPATION") => {
            vec![(g.light, 1), (g.crossbow, 1), g.bolts]
        }
        KAMAEL => vec![(g.light, 1), (g.ancient, 1)],
        ERTHEIA => ertheia_rewards(o, g),
        _ => Vec::new(),
    }
}

/// The C, A and S tables share one shape; only the two "named class" checks
/// move (Gladiator/Warlord for C and A, Duelist/Dreadnought for S).
fn mid_grade_rewards(
    world: &World,
    o: &Opener,
    g: &Grade,
    dual_class: i32,
    spear_class: i32,
) -> Vec<(i32, i64)> {
    match o.race {
        HUMAN | ELF | DARK_ELF => {
            if o.cat(world, "DIVISION_WIZARD") || o.cat(world, "DIVISION_HEAL") {
                vec![(g.robe, 1), (g.staff, 1)]
            } else if o.cat(world, "SUBJOB_GROUP_BOW") {
                vec![(g.light, 1), (g.bow, 1), g.arrows]
            } else if o.cat(world, "SUBJOB_GROUP_DAGGER") {
                vec![(g.light, 1), (g.dagger, 1)]
            } else if o.cat(world, "SUBJOB_GROUP_DANCE") || o.class_id == dual_class {
                vec![(g.heavy, 1), (g.dualsword, 1)]
            } else if o.class_id == spear_class {
                vec![(g.heavy, 1), (g.spear, 1)]
            } else if o.cat(world, "RECOM_WARRIOR_GROUP") {
                vec![(g.heavy, 1), (g.sword, 1)]
            } else {
                vec![(g.heavy, 1), (g.gsword, 1)]
            }
        }
        DWARF if o.cat(world, "DWARF_BOUNTY_CLASS") => vec![(g.light, 1), (g.dagger, 1)],
        DWARF => vec![(g.heavy, 1), (g.blunt, 1)],
        ORC => orc_rewards(world, o, g),
        KAMAEL => {
            let weapon = if o.cat(world, "DIVISION_WIZARD") {
                vec![(g.rapier, 1)]
            } else if o.cat(world, "DIVISION_ARCHER") {
                vec![(g.crossbow, 1), g.bolts]
            } else {
                vec![(g.ancient, 1)]
            };
            std::iter::once((g.light, 1)).chain(weapon).collect()
        }
        ERTHEIA => ertheia_rewards(o, g),
        _ => Vec::new(),
    }
}

/// Orcs, D to S. **F156:** Java's C-grade branch hands an Orc mystic the
/// *light* armor box with the staff; D, A and S all give the robe, so C does
/// here too.
fn orc_rewards(world: &World, o: &Opener, g: &Grade) -> Vec<(i32, i64)> {
    if o.cat(world, "RECOM_ORCM_GROUP") {
        vec![(g.robe, 1), (g.staff, 1)]
    } else if o.cat(world, "LIGHT_ARMOR_CLASS") {
        vec![(g.light, 1), (g.fist, 1)]
    } else {
        vec![(g.heavy, 1), (g.gsword, 1)]
    }
}

fn ertheia_rewards(o: &Opener, g: &Grade) -> Vec<(i32, i64)> {
    if o.mage {
        vec![(g.robe, 1), (g.staff, 1)]
    } else {
        vec![(g.light, 1), (g.fist, 1)]
    }
}

/// The R-grade table: sorted by the sixth-class (awakened) groups.
fn r_grade_rewards(world: &World, o: &Opener) -> Vec<(i32, i64)> {
    const HEAVY: i32 = 46924;
    const LIGHT: i32 = 46925;
    const ROBE: i32 = 46926;
    const SWORD: i32 = 47008;
    const SHIELD: i32 = 47026;
    const GSWORD: i32 = 47009;
    const BLUNT: i32 = 47010;
    const FIST: i32 = 47011;
    const SPEAR: i32 = 47012;
    const BOW: i32 = 47013;
    const ARROWS: (i32, i64) = (18550, 5000);
    const DUALDAGGER: i32 = 47019;
    const CASTER: i32 = 47016;
    const SIGIL: i32 = 47037;
    const STAFF: i32 = 47017;
    const DUALSWORD: i32 = 47018;
    const CROSSBOW: i32 = 47014;
    const BOLTS: (i32, i64) = (19443, 5000);
    match o.race {
        HUMAN | ELF | DARK_ELF => {
            if o.cat(world, "SIXTH_FEOH_GROUP") || o.cat(world, "SIXTH_WYNN_GROUP") {
                vec![(ROBE, 1), (STAFF, 1)]
            } else if o.cat(world, "SIXTH_EOLH_GROUP") {
                vec![(ROBE, 1), (CASTER, 1), (SIGIL, 1)]
            } else if o.cat(world, "SIXTH_OTHEL_GROUP") {
                vec![(LIGHT, 1), (DUALDAGGER, 1)]
            } else if o.cat(world, "SIXTH_YR_GROUP") {
                vec![(LIGHT, 1), ARROWS, (BOW, 1)]
            } else if o.cat(world, "SIXTH_IS_GROUP") || o.class_id == TYRR_DUELIST {
                vec![(HEAVY, 1), (DUALSWORD, 1)]
            } else if o.class_id == TYRR_DREADNOUGHT {
                vec![(HEAVY, 1), (SPEAR, 1)]
            } else if o.cat(world, "SIXTH_SIGEL_GROUP") {
                vec![(HEAVY, 1), (SWORD, 1), (SHIELD, 1)]
            } else {
                vec![(HEAVY, 1), (SWORD, 1), (GSWORD, 1)]
            }
        }
        DWARF if o.cat(world, "SIXTH_OTHEL_GROUP") => vec![(LIGHT, 1), (DUALDAGGER, 1)],
        DWARF => vec![(HEAVY, 1), (BLUNT, 1), (SHIELD, 1)],
        ORC => {
            if o.cat(world, "SIXTH_IS_GROUP") {
                vec![(LIGHT, 1), (DUALSWORD, 1)]
            } else if o.class_id == TYRR_GRAND_KHAVATARI {
                vec![(LIGHT, 1), (FIST, 1)]
            } else if o.class_id == TYRR_TITAN {
                vec![(HEAVY, 1), (GSWORD, 1)]
            } else {
                Vec::new()
            }
        }
        KAMAEL => {
            if o.cat(world, "SIXTH_FEOH_GROUP") {
                vec![(ROBE, 1), (STAFF, 1)]
            } else if o.cat(world, "SIXTH_YR_GROUP") {
                vec![(LIGHT, 1), BOLTS, (CROSSBOW, 1)]
            } else {
                vec![(LIGHT, 1), (GSWORD, 1)]
            }
        }
        ERTHEIA if o.mage => vec![(ROBE, 1), (STAFF, 1)],
        ERTHEIA => vec![(LIGHT, 1), (FIST, 1)],
        _ => Vec::new(),
    }
}

/// `PaulinasSupportBox.onItemUse`.
///
/// **F155:** Java destroys the box before it looks at the class, so a class
/// no branch names (the D box's six base classes, an un-awakened Orc with
/// the R box) loses the box and gets nothing. Here the rewards are picked
/// first and an empty pick refuses the use, box kept.
pub(super) fn use_paulinas_box(
    world: &mut World,
    client_id: u32,
    player: i32,
    item_object_id: i32,
) -> bool {
    let Some((o, item_id)) = opening(world, client_id, player, item_object_id) else {
        return false;
    };
    let rewards = match item_id {
        BOX_D_GRADE => d_grade_rewards(world, &o),
        BOX_C_GRADE => mid_grade_rewards(world, &o, &C, GLADIATOR, WARLORD),
        BOX_A_GRADE => mid_grade_rewards(world, &o, &A, GLADIATOR, WARLORD),
        BOX_S_GRADE => mid_grade_rewards(world, &o, &S, DUELIST, DREADNOUGHT),
        BOX_R_GRADE => r_grade_rewards(world, &o),
        _ => Vec::new(),
    };
    if rewards.is_empty() {
        unsuitable(world, client_id, item_id);
        return false;
    }
    swap_box(world, client_id, player, item_object_id, &rewards);
    true
}

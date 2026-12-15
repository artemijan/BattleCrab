//! `features/SkillTransfer`: the three healer classes that can pass skills on
//! (Cardinal, Eva's Saint, Shillien Saint) get seven Holy Pomanders on
//! reaching the class, one per transfer skill. The pomanders go away when the
//! class is cancelled, and the login check tops them up or flags a player
//! holding more transfer skills than the seven allow.

use crate::game_loop::character::inventory;
use crate::game_loop::helpers;
use crate::model::Player;
use crate::model::components::skills::SkillBook;
use crate::world::World;

const HOLY_POMANDER: &str = "HOLY_POMANDER_";
/// `PORMANDERS`, by class: (class id, pomander item id). Seven each.
const POMANDERS: [(i32, i32); 3] = [(97, 15307), (105, 15308), (112, 15309)];
const POMANDER_COUNT: i64 = 7;
const SHILLIEN_SAINT: i32 = 112;
/// Holy Weapon, allowed to a Shillien Saint in an Inquisitor stance.
const HOLY_WEAPON: i32 = 1043;

fn pomander_of(class_id: i32) -> Option<i32> {
    POMANDERS
        .iter()
        .find(|(c, _)| *c == class_id)
        .map(|&(_, item)| item)
}

fn class_of(world: &World, player: i32) -> Option<i32> {
    world
        .objects
        .get_component::<Player>(&player)
        .map(|p| p.class_id)
}

/// `onProfessionChange`: the first time a character becomes a transfer
/// class, its pomanders.
pub(crate) fn on_profession_change(world: &mut World, player: i32) {
    let Some(class_id) = class_of(world, player) else {
        return;
    };
    let Some(pomander) = pomander_of(class_id) else {
        return;
    };
    let name = format!("{HOLY_POMANDER}{class_id}");
    if helpers::player_var(world, player, &name) == Some("true") {
        return;
    }
    helpers::set_player_var(world, player, &name, "true");
    let client_id = helpers::client_for_player(world, player).unwrap_or(0);
    inventory::give_item_with_earned_message(world, client_id, player, pomander, POMANDER_COUNT);
}

/// `onProfessionCancel`: the cancelled class's unused pomanders and its flag.
///
/// **F157:** Java picks the pomander by the player's *current* class, which
/// on a subclass change is the class being kept, so a Cardinal replacing a
/// subclass lost their own pomanders, and a cancelled Cardinal subclass kept
/// its pomanders. Here it is the cancelled class's.
pub(crate) fn on_profession_cancel(world: &mut World, player: i32, cancelled_class: i32) {
    let Some(pomander) = pomander_of(cancelled_class) else {
        return;
    };
    let held = world
        .objects
        .get_component::<crate::model::inventory::Inventory>(&player)
        .map_or(0, |i| i.count_of(pomander));
    if held > 0 {
        let changes = crate::game_loop::items::destroy_item_by_id(world, player, pomander, held);
        inventory::send_inventory_update(world, player, changes);
    }
    helpers::unset_player_var(world, player, &format!("{HOLY_POMANDER}{cancelled_class}"));
}

/// `onEnterWorld`, registered only with `SkillCheckEnable`: pomanders plus
/// learned transfer skills must come to seven. Short, the difference is given
/// back; over, each surplus skill is reported (and removed with
/// `SkillCheckRemove`).
pub(crate) fn on_enter_world(world: &mut World, player: i32) {
    let check = world.data.skill_check;
    if !check.enable {
        return;
    }
    let Some(p) = world.objects.get_component::<Player>(&player) else {
        return;
    };
    if p.is_gm(&world.data) && !check.gm {
        return;
    }
    let (class_id, transform_id) = (p.class_id, p.transform_id);
    let Some(pomander) = pomander_of(class_id) else {
        return;
    };
    let in_stance = transform_id != 0
        && world
            .data
            .transforms
            .get(transform_id)
            .is_some_and(|t| t.kind.is_stance());
    let held = world
        .objects
        .get_component::<crate::model::inventory::Inventory>(&player)
        .map_or(0, |i| i.count_of(pomander));
    let mut count = POMANDER_COUNT - held;

    let tree: Vec<i32> = world
        .data
        .skill_trees
        .transfer_tree(class_id)
        .iter()
        .map(|s| s.skill_id)
        .collect();
    let mut known: Vec<(i32, i32)> = world
        .objects
        .get_component::<SkillBook>(&player)
        .map(|b| b.0.iter().map(|(&id, &lvl)| (id, lvl)).collect())
        .unwrap_or_default();
    known.sort_unstable();
    for (skill_id, level) in known {
        // Java counts once per matching tree entry.
        for _ in tree.iter().filter(|&&id| id == skill_id) {
            if skill_id == HOLY_WEAPON && class_id == SHILLIEN_SAINT && in_stance {
                continue;
            }
            count -= 1;
            if count < 0 {
                let name = helpers::player_name_or_empty(world, player);
                let class_name =
                    crate::model::class_names::class_name(class_id).unwrap_or_default();
                crate::game_loop::moderation::punishment::handle_illegal_player_action(
                    world,
                    player,
                    &format!(
                        "{name} has too many transfered skills or items, skill:{skill_id} ({skill_id}/{level}), class:{class_name}"
                    ),
                    crate::model::punishment::IllegalActionPunishment::Broadcast,
                );
                if check.remove {
                    crate::game_loop::skills::remove_player_skill(world, player, skill_id);
                }
            }
        }
    }
    if count > 0
        && let Some(changes) = inventory::add_inventory_item_changes(world, player, pomander, count)
    {
        inventory::send_inventory_update(world, player, changes);
    }
}

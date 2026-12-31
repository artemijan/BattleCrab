use crate::game_loop::clans;
use crate::game_loop::helpers::{instance_of, level_of, player_race, send_sm_to_player};
use crate::game_loop::npc::npc_id_of;
use crate::game_loop::space::position;
use crate::game_loop::world::World;
use data::item_cond::{Cond, CondMessage};
use data::item_data::template::ItemTemplate;
use data::model::Player;
use data::model::boat::InVehicle;
use data::model::castle::CastleSide;
use network::server_packets::{SmParam, sm_ids};

/// `object_id` is the creature using or wearing the item: a player, or a
/// pet/servitor acting through its own inventory.
pub(crate) fn check_condition(
    world: &World,
    object_id: i32,
    template: &ItemTemplate,
    send_message: bool,
) -> bool {
    let effector = Effector::of(world, object_id);

    if !world.cfg.general.gm_item_restriction
        && world
            .objects
            .get_component::<Player>(&object_id)
            .is_some_and(|p| p.is_gm(&world.data))
    {
        return true;
    }

    // Neither the Olympiad nor the hero gate applies to a pet using an item.
    if (is_oly_restricted(world, template) || template.is_hero_item())
        && effector.is_player()
        && in_olympiad_mode(world, object_id)
    {
        send_sm(
            world,
            object_id,
            if template.is_equipable() {
                sm_ids::YOU_CANNOT_EQUIP_THAT_ITEM_IN_A_OLYMPIAD_MATCH
            } else {
                sm_ids::YOU_CANNOT_USE_THAT_ITEM_IN_A_OLYMPIAD_MATCH
            },
            &[],
        );
        return false;
    }

    if template.is_event_restricted
        && effector.is_player()
        && crate::game_loop::events::tvt::is_on_event(world, object_id)
    {
        send_sm(
            world,
            object_id,
            sm_ids::S1_2,
            &[SmParam::Text(
                "You cannot use this item in the event.".into(),
            )],
        );
        return false;
    }

    for condition in &template.pre_conditions {
        if eval(world, &effector, &condition.node) {
            continue;
        }
        // A summon gets its own line even when `send_message` is false: the pet
        // windows would otherwise refuse silently.
        if effector.is_summon {
            send_sm(world, object_id, sm_ids::THIS_PET_CANNOT_USE_THIS_ITEM, &[]);
            return false;
        }
        if send_message {
            send_refusal(world, object_id, template.item_id, &condition.message);
        }
        return false;
    }
    true
}

/// An equippable item with no `<cond>` is not pet gear.
pub(crate) fn is_condition_attached(template: &ItemTemplate) -> bool {
    !template.pre_conditions.is_empty()
}

/// The item row's "available" byte (0 draws it red). Unlike [`check_condition`]
/// there is no GM pass, Olympiad or event gate, or message; a pet bag's rows
/// are always available.
pub(crate) fn is_available(world: &World, player: i32, template: &ItemTemplate) -> bool {
    if !is_condition_attached(template) {
        return true;
    }
    let effector = Effector::of(world, player);
    template
        .pre_conditions
        .iter()
        .all(|c| eval(world, &effector, &c.node))
}

pub(crate) fn unavailable_items<'a>(
    world: &World,
    player: i32,
    items: impl IntoIterator<Item = &'a data::model::inventory::ItemInstance>,
) -> Vec<i32> {
    items
        .into_iter()
        .filter(|item| {
            world
                .data
                .item_data
                .get(item.item_id)
                .is_some_and(|t| !is_available(world, player, t))
        })
        .map(|item| item.object_id)
        .collect()
}

pub(crate) fn unavailable_in_bag(world: &World, player: i32) -> Vec<i32> {
    world
        .objects
        .get_component::<data::model::inventory::Inventory>(&player)
        .map_or_default(|inv| unavailable_items(world, player, inv.items()))
}

/// Re-sends rows whose "available" byte differs from `before`: armor that opens
/// the cloak slot changes the cloaks in the bag.
pub(crate) fn resend_availability(world: &World, player: i32, before: &[i32]) {
    let after = unavailable_in_bag(world, player);
    let mut turned: Vec<i32> = after
        .iter()
        .filter(|&oid| !before.contains(oid))
        .copied()
        .collect();
    turned.extend(before.iter().filter(|&oid| !after.contains(oid)));
    let changes = crate::game_loop::character::inventory::modified_changes(world, player, &turned);
    if !changes.is_empty() {
        crate::game_loop::character::inventory::send_inventory_update(world, player, &changes);
    }
}

pub(crate) fn owner_rows<'a>(
    world: &World,
    player: i32,
    items: impl IntoIterator<Item = &'a data::model::inventory::ItemInstance> + Clone,
) -> network::enter_world::OwnerRows {
    network::enter_world::OwnerRows {
        unavailable: unavailable_items(world, player, items.clone()),
        hidden_visuals: hidden_visuals(world, player, items),
    }
}

/// Every row of a pet's bag is available, and its look follows the owner's
/// race.
pub(crate) fn pet_owner_rows<'a>(
    world: &World,
    owner: i32,
    items: impl IntoIterator<Item = &'a data::model::inventory::ItemInstance>,
) -> network::enter_world::OwnerRows {
    network::enter_world::OwnerRows {
        unavailable: Vec::new(),
        hidden_visuals: hidden_visuals(world, owner, items),
    }
}

/// `item` with the look its holder sees: none when the FIXED stone that set it
/// excludes the owner's race.
pub(crate) fn with_owner_visual(
    world: &World,
    owner: i32,
    mut item: data::model::inventory::ItemInstance,
) -> data::model::inventory::ItemInstance {
    if !hidden_visuals(world, owner, [&item]).is_empty() {
        item.appearance.visual_id = 0;
    }
    item
}

fn hidden_visuals<'a>(
    world: &World,
    player: i32,
    items: impl IntoIterator<Item = &'a data::model::inventory::ItemInstance>,
) -> Vec<i32> {
    let Some(race) = world
        .objects
        .get_component::<Player>(&player)
        .map(|p| p.race)
    else {
        return Vec::new();
    };
    items
        .into_iter()
        .filter(|item| {
            item.appearance.visual_id > 0
                && world.data.appearance.visual_id(&item.appearance, race) == 0
        })
        .map(|item| item.object_id)
        .collect()
}

/// `EnterWorld` sends the item lists before the player is in the world, so
/// every row goes out available with its stored look; the ones that differ are
/// re-sent after spawn.
pub(crate) fn on_enter_world(world: &World, player: i32) {
    let rows = world
        .objects
        .get_component::<data::model::inventory::Inventory>(&player)
        .map_or_default(|inv| owner_rows(world, player, inv.items()));
    let mut resend = rows.unavailable;
    for oid in rows.hidden_visuals {
        if !resend.contains(&oid) {
            resend.push(oid);
        }
    }
    if resend.is_empty() {
        return;
    }
    let changes = crate::game_loop::character::inventory::modified_changes(world, player, &resend);
    crate::game_loop::character::inventory::send_inventory_update(world, player, &changes);
}

struct Effector {
    object_id: i32,
    /// The player, or a summon's owner.
    player: Option<i32>,
    is_summon: bool,
}

impl Effector {
    fn of(world: &World, object_id: i32) -> Self {
        let owner = crate::game_loop::servitor::owner_of(world, object_id);
        let is_player = world.objects.get_component::<Player>(&object_id).is_some();
        Self {
            object_id,
            player: if is_player { Some(object_id) } else { owner },
            is_summon: !is_player && owner.is_some(),
        }
    }

    fn is_player(&self) -> bool {
        !self.is_summon && self.player.is_some()
    }
}

fn eval(world: &World, who: &Effector, node: &Cond) -> bool {
    match node {
        Cond::And(cs) => cs.iter().all(|c| eval(world, who, c)),
        Cond::Or(cs) => cs.iter().any(|c| eval(world, who, c)),
        Cond::Not(c) => !eval(world, who, c),

        Cond::Race(races) => {
            who.is_player() && player_race(world, who.object_id).is_some_and(|r| races.contains(&r))
        }
        Cond::Level(min) => level_of(world, who.object_id).is_some_and(|l| l >= *min),
        Cond::LevelRange(lo, hi) | Cond::TargetLevelRange(lo, hi) => {
            level_of(world, who.object_id).is_some_and(|l| l >= *lo && l <= *hi)
        }
        Cond::Chaotic(required) => match who.with_player(world, |p| p.reputation < 0) {
            Some(chaotic) => chaotic == *required,
            None => !*required,
        },
        Cond::IsHero(required) => who.with_player(world, |p| p.is_hero) == Some(*required),
        // An inclusive maximum, despite the name.
        Cond::PkCount(max) => who
            .with_player(world, |p| p.pk_kills <= *max)
            .unwrap_or(false),
        Cond::SiegeZone { value, .. } => siege_zone(world, who, *value),
        Cond::IsClanLeader(required) => {
            who.player.map(|p| clans::is_clan_leader(world, p)) == Some(*required)
        }
        Cond::PledgeClass(min) => pledge_class(world, who, *min),
        // A pet fails the residence conditions: it never reads its owner's clan
        // here.
        Cond::HasClanHall(_) | Cond::HasFort(_) | Cond::HasCastle(_) if !who.is_player() => false,
        Cond::HasClanHall(halls) => match acting_clan_of(world, who) {
            None => halls.len() == 1 && halls[0] == 0,
            Some(clan_id) => {
                let hideout = clans::hideout_of(world, clan_id);
                if halls.len() == 1 && halls[0] == -1 {
                    hideout > 0
                } else {
                    halls.contains(&hideout)
                }
            }
        },
        Cond::HasFort(fort) => match acting_clan_of(world, who) {
            None => *fort == 0,
            Some(clan_id) => {
                let owned = crate::game_loop::fort::fort_of(world, clan_id);
                if *fort == -1 {
                    owned > 0
                } else {
                    owned == *fort
                }
            }
        },
        Cond::HasCastle(castle) => match acting_clan_of(world, who) {
            None => *castle == 0,
            Some(clan_id) => {
                let owned = castle_of(world, clan_id);
                if *castle == -1 {
                    owned > 0
                } else {
                    owned == *castle
                }
            }
        },
        Cond::Sex(sex) => who.with_player(world, |p| i32::from(p.is_female) == *sex) == Some(true),
        // A pet passes, and only a flying transform counts: a wyvern rider is
        // not fly-mounted.
        Cond::FlyMounted(required) => {
            !who.is_player()
                || who
                    .with_player(world, |p| p.transform_flying == *required)
                    .unwrap_or(true)
        }
        Cond::VehicleMounted(required) => match who.player {
            None => true,
            Some(p) => in_vehicle(world, p) == *required,
        },
        Cond::ClassIdRestriction(class_ids) => {
            who.is_player()
                && who
                    .with_player(world, |p| class_ids.contains(&p.class_id))
                    .unwrap_or(false)
        }
        Cond::Subclass(required) => who
            .with_player(world, |p| (p.class_index != 0) == *required)
            .unwrap_or(true),
        Cond::InstanceId(template_ids) => match who.player {
            None => false,
            Some(p) => world
                .instances
                .get(instance_of(world, p))
                .is_some_and(|i| template_ids.contains(&i.template_id)),
        },
        Cond::CloakStatus(required) => {
            who.player == Some(who.object_id)
                && crate::game_loop::skills::effects::can_equip_cloak(world, who.object_id)
                    == *required
        }
        // Needs an acting player, but reads the position of the effector (the
        // pet itself).
        Cond::InsideZoneId(zone_ids) => {
            who.player.is_some() && in_any_zone(world, who.object_id, zone_ids)
        }
        // A player is matched by class id, a summon by npc id.
        Cond::CategoryType(names) => match category_id(world, who) {
            None => false,
            Some(id) => names
                .iter()
                .any(|name| world.data.categories.contains(name, id)),
        },
        Cond::IsOnSide(side) => who.is_player() && side_of(world, who) == *side,
        Cond::MinimumVitalityPoints(min) => who
            .with_player(world, |p| p.vitality_points >= *min)
            .unwrap_or(false),
        Cond::MaximumVitalityPoints(max) => who
            .with_player(world, |p| p.vitality_points < *max)
            .unwrap_or(false),
    }
}

impl Effector {
    fn with_player<T>(&self, world: &World, f: impl FnOnce(&Player) -> T) -> Option<T> {
        self.player
            .and_then(|oid| world.objects.get_component::<Player>(&oid))
            .map(f)
    }
}

fn siege_zone(world: &World, who: &Effector, value: i32) -> bool {
    const COND_NOT_ZONE: i32 = 0x0001;
    const COND_CAST_ATTACK: i32 = 0x0002;
    const COND_CAST_DEFEND: i32 = 0x0004;
    const COND_CAST_NEUTRAL: i32 = 0x0008;

    let Some(player_oid) = who.player.filter(|_| who.is_player()) else {
        return crate::game_loop::combat::pvp::active_siege_residence(world, who.object_id)
            .is_none()
            && (value & COND_NOT_ZONE) != 0;
    };
    let Some(castle_id) = crate::game_loop::combat::pvp::active_siege_residence(world, player_oid)
    else {
        return (value & COND_NOT_ZONE) != 0;
    };
    let shift = if data::zone_data::is_fort(castle_id) {
        3
    } else {
        0
    };
    let (attack, defend, neutral) = (
        COND_CAST_ATTACK << shift,
        COND_CAST_DEFEND << shift,
        COND_CAST_NEUTRAL << shift,
    );
    let (state, side) = world
        .objects
        .get_component::<Player>(&player_oid)
        .map_or((0, 0), |p| (p.siege_state, p.siege_side));
    // Sides 81-89 are territory war sides.
    let registered = side == castle_id || (81..=89).contains(&side);
    if (value & attack) != 0 && registered && state == 1 {
        return true;
    }
    if (value & defend) != 0 && registered && state == 2 {
        return true;
    }
    (value & neutral) != 0 && state == 0
}

/// A clan leader passes any value; `-1` means leaders only.
fn pledge_class(world: &World, who: &Effector, min: i32) -> bool {
    let Some(player_oid) = who.player else {
        return false;
    };
    if acting_clan_of(world, who).is_none() {
        return false;
    }
    let leader = clans::is_clan_leader(world, player_oid);
    if min == -1 && !leader {
        return false;
    }
    leader
        || world
            .objects
            .get_component::<Player>(&player_oid)
            .is_some_and(|p| i32::from(p.pledge_class) >= min)
}

fn acting_clan_of(world: &World, who: &Effector) -> Option<i32> {
    who.player
        .and_then(|oid| clans::clan_of(world, oid))
        .filter(|id| world.clans.contains_key(id))
}

fn castle_of(world: &World, clan_id: i32) -> i32 {
    world.clans.get(&clan_id).map_or(0, |c| c.castle_id)
}

fn side_of(world: &World, who: &Effector) -> CastleSide {
    let Some(clan_id) = acting_clan_of(world, who) else {
        return CastleSide::Neutral;
    };
    let castle_id = castle_of(world, clan_id);
    world
        .castles
        .iter()
        .find(|c| c.id == castle_id)
        .map_or(CastleSide::Neutral, |c| c.side)
}

fn in_vehicle(world: &World, player_oid: i32) -> bool {
    world.has::<InVehicle>(player_oid)
}

fn in_any_zone(world: &World, object_id: i32, zone_ids: &[i32]) -> bool {
    let Some(pos) = position::maybe_position(world, object_id) else {
        return false;
    };
    world
        .data
        .zone_data
        .zones_at(pos.x, pos.y, pos.z)
        .any(|z| zone_ids.contains(&z.id))
}

fn category_id(world: &World, who: &Effector) -> Option<i32> {
    if let Some(p) = world.objects.get_component::<Player>(&who.object_id) {
        return Some(p.class_id);
    }
    npc_id_of(world, who.object_id)
}

fn is_oly_restricted(world: &World, template: &ItemTemplate) -> bool {
    template.is_oly_restricted
        || world
            .cfg
            .olympiad
            .restricted_items
            .contains(&template.item_id)
}

fn in_olympiad_mode(world: &World, player_oid: i32) -> bool {
    world.olympiad.is_in_mode(player_oid)
}

fn send_refusal(world: &World, object_id: i32, item_id: i32, message: &CondMessage) {
    match message {
        CondMessage::Silent => {}
        CondMessage::Text(text) => send_sm(
            world,
            object_id,
            sm_ids::S1_2,
            &[SmParam::Text(text.clone())],
        ),
        CondMessage::Sm { id, add_name } => {
            let params: &[SmParam] = if *add_name {
                &[SmParam::ItemName(item_id)]
            } else {
                &[]
            };
            send_sm(world, object_id, *id, params);
        }
    }
}

fn send_sm(world: &World, object_id: i32, message_id: i16, params: &[SmParam]) {
    let target = crate::game_loop::servitor::owner_of(world, object_id).unwrap_or(object_id);
    send_sm_to_player(world, target, message_id, params);
}

/// Strips worn items whose conditions no longer pass; call it after anything
/// they depend on changes. A cloak coming off ends the sweep, leaving later
/// failures for the next call.
pub(crate) fn check_item_restriction(world: &mut World, player_oid: i32) {
    let Some(client_id) = crate::game_loop::helpers::client_for_player(world, player_oid) else {
        return;
    };
    // Snapshot first: the sweep mutates the paperdoll it walks.
    let worn: Vec<(i32, i32, i32)> = world
        .objects
        .get_component::<data::model::inventory::Inventory>(&player_oid)
        .map_or_default(|inv| {
            inv.equipped_items()
                .iter()
                .map(|i| (i.object_id, i.item_id, i.enchant_level))
                .collect()
        });

    for (item_object_id, item_id, enchant) in worn {
        let Some(template) = world.data.item_data.get(item_id) else {
            continue;
        };
        if check_condition(world, player_oid, template, false) {
            continue;
        }
        let is_cloak = template.body_part == data::item_data::SLOT_BACK;
        crate::game_loop::items::unequip_if_worn(world, client_id, player_oid, item_object_id);
        if is_cloak {
            send_sm(
                world,
                player_oid,
                sm_ids::YOUR_CLOAK_HAS_BEEN_UNEQUIPPED_BECAUSE_YOUR_ARMOR_SET_IS_NO_LONGER_COMPLETE,
                &[],
            );
            return;
        }
        if enchant > 0 {
            send_sm(
                world,
                player_oid,
                sm_ids::S1_S2_HAS_BEEN_UNEQUIPPED,
                &[SmParam::Int(enchant), SmParam::ItemName(item_id)],
            );
        } else {
            send_sm(
                world,
                player_oid,
                sm_ids::S1_HAS_BEEN_UNEQUIPPED,
                &[SmParam::ItemName(item_id)],
            );
        }
    }
}

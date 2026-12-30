//! Item conditions — Java `ItemTemplate.checkCondition`, over the `<cond>`
//! trees [`data::item_cond`] parses.
//!
//! # What the function actually is
//!
//! Three gates and a loop, in this order:
//!
//! 1. a GM passes everything,
//!    unless `GMItemRestriction` (this dist: **True**) puts them back under the
//!    rules — the key whose only job is this branch, and which had nothing to
//!    gate until now;
//! 2. an Olympiad-restricted or hero item is refused *inside a match*, with a
//!    different message for equip and for use;
//! 3. an event-restricted item is refused while the holder is on an event;
//! 4. then each `<cond>` block in document order, first failure winning.
//!
//! # Who asks
//!
//! Java's signature is `checkCondition(Creature creature, WorldObject object,
//! boolean sendMessage)`, and **every one of its four call sites passes the
//! same object twice** — `UseItem` (player, player), `RequestPetUseItem` (pet,
//! pet), `Player.checkItemRestriction` (this, this) and `PetInventory.restore`
//! (owner, owner). So `effected` is always `effector`, and the one `<target>`
//! condition on this dist (item 21746's `levelRange`) asks about the user like
//! every `<player>` one does. This takes a single object id for that reason.
//!
//! The effector is **not** always a player. A pet uses items through its own
//! window, and the conditions split three ways on that:
//!
//! * `ConditionPlayerRace` and friends test `effector.isPlayer()` — false for a
//!   pet, so a race-gated item is refused for it;
//! * the majority read `effector.getActingPlayer()`, which for a summon is its
//!   **owner** — so a pet armour gated on `sex` reads the owner's sex;
//! * `ConditionCategoryType` reads `effector.getId()`, which is a player's
//!   *class* id but a summon's *npc* id. That is what makes
//!   `categoryType="STRIDER"` mean "the wearer is a strider", and it is why
//!   pet gear is gated this way at all.
//!
//! The three states are [`Effector`] below.

use crate::game_loop::clans;
use crate::game_loop::helpers::{instance_of, level_of, player_race, send_sm_to_player};
use crate::game_loop::npc::npc_id_of;
use crate::game_loop::space::position;
use crate::game_loop::world::World;
use data::item_cond::{Cond, CondMessage};
use data::item_data::template::ItemTemplate;
use data::model::Player;
use data::model::castle::CastleSide;
use network::server_packets::{SmParam, sm_ids};

/// Java `ItemTemplate.checkCondition(creature, object, sendMessage)`.
///
/// `object_id` is the creature using or wearing the item — a player, or a
/// pet/servitor acting through its own inventory.
pub(crate) fn check_condition(
    world: &World,
    object_id: i32,
    template: &ItemTemplate,
    send_message: bool,
) -> bool {
    let effector = Effector::of(world, object_id);

    // "creature.isGM() && !Config.GM_ITEM_RESTRICTION"
    if !world.cfg.general.gm_item_restriction
        && world
            .objects
            .get_component::<Player>(&object_id)
            .is_some_and(|p| p.is_gm(&world.data))
    {
        return true;
    }

    // "Don't allow hero equipment and restricted items during Olympiad."
    // `isOlyRestrictedItem()` is the template flag OR'd with the (empty)
    // `OlympiadRestrictedItems` list; `_heroItem` is an id range, not a flag.
    // Both gates sit inside Java's `if (creature.isPlayer())`: a pet using an
    // item is not held to its owner's match or event.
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
        // Java's plain `sendMessage`, which is `S1_2` on the wire.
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
        // Java answers a **summon** with its own line and ignores
        // `sendMessage` entirely — the pet windows call with `false` and would
        // otherwise refuse silently.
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

/// Java `ItemTemplate.isConditionAttached()` — used by `RequestPetUseItem` as a
/// gate in its own right: an equippable item with **no** `<cond>` is not pet
/// gear, and the pet is told so.
pub(crate) fn is_condition_attached(template: &ItemTemplate) -> bool {
    !template.pre_conditions.is_empty()
}

/// Java `Item.isAvailable()` for an item `player` carries: the item row's
/// "available" byte, 0 drawing the item red.
///
/// Not [`check_condition`]: Java calls each block's `testImpl(player, player,
/// null, template)` directly, so there is no GM pass, no Olympiad or event
/// gate and no message. An item without `<cond>` blocks is always available,
/// and so is anything in a pet's bag (`ItemLocation.PET`/`PET_EQUIP`), which
/// is why the pet packets do not ask.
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

/// The object ids among `items` that [`is_available`] refuses for `player`:
/// what the item-list and inventory-update packets write as unavailable.
/// Empty in the common case, since only items with `<cond>` blocks are
/// evaluated.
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

/// [`unavailable_items`] of everything `player` carries.
pub(crate) fn unavailable_in_bag(world: &World, player: i32) -> Vec<i32> {
    world
        .objects
        .get_component::<data::model::inventory::Inventory>(&player)
        .map(|inv| unavailable_items(world, player, inv.items()))
        .unwrap_or_default()
}

/// Send the rows whose "available" byte is no longer what it was in `before`:
/// armor that opens the cloak slot changes the cloaks in the bag.
///
/// J, fixed: Java updates only the items that moved, so a cloak stayed red
/// until the inventory was opened again.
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
        crate::game_loop::character::inventory::send_inventory_update(world, player, changes);
    }
}

/// The [`network::enter_world::OwnerRows`] of `items` held by
/// `player`: the ones [`is_available`] refuses (the "available" byte) and the
/// ones whose `Item.getVisualId()` is 0 for the player's race (the FIXED
/// stone that set the look excludes it).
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

/// [`owner_rows`] for a pet's bag, whose items belong to the pet's owner
/// (`PetInventory.getOwnerId`): every row is available (`isAvailable()` is
/// true at the `PET` location), and the look follows the owner's race.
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

/// `item` with the `Item.getVisualId()` its holder `owner` answers, as Java
/// copies it into a row built from the item (`new TradeItem(item, …)`,
/// `new ItemInfo(item)`): the stored look, or none when the FIXED stone that
/// set it excludes the owner's race. Unchanged when `owner` is not a player
/// in the world (`asPlayer()` null).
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

/// The object ids among `items` whose `Item.getVisualId()` is 0 for
/// `player`: a look set by a FIXED stone that excludes the player's race.
/// Empty when `player` is not a player.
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

/// `EnterWorld`'s item lists go out before the player is in the world store,
/// so the conditions cannot be read then: every row says available and shows
/// its stored visual id. Once spawned, the rows that should be red or show no
/// look ([`owner_rows`]) are re-sent as modified; nothing is sent when none is.
pub(crate) fn on_enter_world(world: &World, player: i32) {
    let rows = world
        .objects
        .get_component::<data::model::inventory::Inventory>(&player)
        .map(|inv| owner_rows(world, player, inv.items()))
        .unwrap_or_default();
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
    crate::game_loop::character::inventory::send_inventory_update(world, player, changes);
}

/// The creature a condition is evaluated against, resolved once.
///
/// Java re-derives `getActingPlayer()` inside every condition; the answers do
/// not change within one evaluation, so they are read once here. The three
/// fields are exactly the three questions the condition classes ask.
struct Effector {
    /// The object id itself — `getLevel()`, zones and position read this.
    object_id: i32,
    /// `getActingPlayer()`: the player themself, or a summon's **owner**.
    /// `None` for a creature with no owning player at all.
    player: Option<i32>,
    /// `isSummon()` — also the "`isPlayer()` is false" case the race, hero and
    /// clan conditions refuse outright.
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

    /// `effector.isPlayer()` — the conditions that refuse a pet outright.
    fn is_player(&self) -> bool {
        !self.is_summon && self.player.is_some()
    }
}

/// `Condition.test` for one node.
fn eval(world: &World, who: &Effector, node: &Cond) -> bool {
    match node {
        Cond::And(cs) => cs.iter().all(|c| eval(world, who, c)),
        Cond::Or(cs) => cs.iter().any(|c| eval(world, who, c)),
        Cond::Not(c) => !eval(world, who, c),

        // `ConditionPlayerRace`: a non-player effector fails outright.
        Cond::Race(races) => {
            who.is_player() && player_race(world, who.object_id).is_some_and(|r| races.contains(&r))
        }
        // `ConditionPlayerLevel` / `ConditionPlayerLevelRange` read the
        // **effector's** level (`Creature.getLevel`), so a pet answers with
        // its own — and `ConditionTargetLevelRange` asks the same creature,
        // since every call site passes it as the target too.
        Cond::Level(min) => level_of(world, who.object_id).is_some_and(|l| l >= *min),
        Cond::LevelRange(lo, hi) | Cond::TargetLevelRange(lo, hi) => {
            level_of(world, who.object_id).is_some_and(|l| l >= *lo && l <= *hi)
        }
        // `ConditionPlayerState(CHAOTIC)`: reputation below zero. With no
        // acting player Java returns `!required`.
        Cond::Chaotic(required) => match who.with_player(world, |p| p.reputation < 0) {
            Some(chaotic) => chaotic == *required,
            None => !*required,
        },
        Cond::IsHero(required) => who.with_player(world, |p| p.is_hero) == Some(*required),
        // Inclusive **maximum**, despite the name (`getPkKills() <= _pk`).
        Cond::PkCount(max) => who
            .with_player(world, |p| p.pk_kills <= *max)
            .unwrap_or(false),
        Cond::SiegeZone { value, .. } => siege_zone(world, who, *value),
        Cond::IsClanLeader(required) => {
            who.player.map(|p| clans::is_clan_leader(world, p)) == Some(*required)
        }
        Cond::PledgeClass(min) => pledge_class(world, who, *min),
        // The three residence conditions open with `if (!effector.isPlayer())
        // return false`: a pet never reads its owner's clan here.
        Cond::HasClanHall(_) | Cond::HasFort(_) | Cond::HasCastle(_) if !who.is_player() => false,
        Cond::HasClanHall(halls) => match acting_clan_of(world, who) {
            // No clan: Java's answer is "the list is exactly [0]".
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
        // `!effector.isPlayer() || isFlyingMounted() == value`: a pet passes,
        // and `Player.isFlyingMounted()` is a flying *transform* only — a
        // wyvern rider (`isFlying()`) is not fly-mounted.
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
        // `effector.isPlayer() && …`: a pet does not borrow its owner's class.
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
        // `effector.isPlayer()` — a summon is refused — then
        // `PlayerStat.canEquipCloak()`, opened by `EnableCloak`.
        Cond::CloakStatus(required) => {
            who.player == Some(who.object_id)
                && crate::game_loop::skills::effects::can_equip_cloak(world, who.object_id)
                    == *required
        }
        // Gated on there being an acting player, but read at the **effector's**
        // position (`ZoneManager.getZones(effector)`).
        Cond::InsideZoneId(zone_ids) => {
            who.player.is_some() && in_any_zone(world, who.object_id, zone_ids)
        }
        // `Creature.isInCategory` → `CategoryData.isInCategory(type, getId())`:
        // a player's class id, a summon's npc id.
        Cond::CategoryType(names) => match category_id(world, who) {
            None => false,
            Some(id) => names
                .iter()
                .any(|name| world.data.categories.contains(name, id)),
        },
        // `Player.getPlayerSide()`: NEUTRAL without a clan or a castle.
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
    /// Read something off the acting player, or `None` when there is none —
    /// the shape every `getActingPlayer()`-based condition opens with, and
    /// each one decides for itself what `None` means.
    fn with_player<T>(&self, world: &World, f: impl FnOnce(&Player) -> T) -> Option<T> {
        self.player
            .and_then(|oid| world.objects.get_component::<Player>(&oid))
            .map(f)
    }
}

/// `ConditionSiegeZone.testImpl` + `checkIfOk`. A fortress has the castle's
/// three bits again, behind them.
fn siege_zone(world: &World, who: &Effector, value: i32) -> bool {
    /// `ConditionSiegeZone.COND_*`.
    const COND_NOT_ZONE: i32 = 0x0001;
    const COND_CAST_ATTACK: i32 = 0x0002;
    const COND_CAST_DEFEND: i32 = 0x0004;
    const COND_CAST_NEUTRAL: i32 = 0x0008;

    let Some(player_oid) = who.player.filter(|_| who.is_player()) else {
        // `checkIfOk` refuses a non-player before it looks at anything else;
        // outside any castle or fortress the answer is the NOT_ZONE bit.
        return crate::game_loop::combat::pvp::active_siege_residence(world, who.object_id)
            .is_none()
            && (value & COND_NOT_ZONE) != 0;
    };
    // `CastleManager.getCastle(target)` + `castle.getZone().isActive()`: the
    // castle whose siege zone the creature stands in, with its siege running.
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
        .map(|p| (p.siege_state, p.siege_side))
        .unwrap_or((0, 0));
    // `Player.isRegisteredOnThisSiegeField(residenceId)`: the side the siege
    // stamped on the member, or a territory-war side (81-89).
    let registered = side == castle_id || (81..=89).contains(&side);
    if (value & attack) != 0 && registered && state == 1 {
        return true;
    }
    if (value & defend) != 0 && registered && state == 2 {
        return true;
    }
    (value & neutral) != 0 && state == 0
}

/// `ConditionPlayerPledgeClass`: a clan is required, a **leader** passes any
/// value, and `-1` means leaders only.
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

/// The acting player's clan id, or `None` when there is no player, no clan, or
/// no clan carrying that id.
///
/// [`clans::clan_of`] stops at the `0` sentinel; this adds the existence check
/// on top, because Java's `getActingPlayer().getClan()` hands back the `Clan`
/// object itself, so every condition here reading it as non-null has already
/// been told the clan is real.
fn acting_clan_of(world: &World, who: &Effector) -> Option<i32> {
    who.player
        .and_then(|oid| clans::clan_of(world, oid))
        .filter(|id| world.clans.contains_key(id))
}

fn castle_of(world: &World, clan_id: i32) -> i32 {
    world.clans.get(&clan_id).map(|c| c.castle_id).unwrap_or(0)
}

/// `Player.getPlayerSide()` — the side of the castle the clan owns.
fn side_of(world: &World, who: &Effector) -> CastleSide {
    let Some(clan_id) = acting_clan_of(world, who) else {
        return CastleSide::Neutral;
    };
    let castle_id = castle_of(world, clan_id);
    world
        .castles
        .iter()
        .find(|c| c.id == castle_id)
        .map(|c| c.side)
        .unwrap_or(CastleSide::Neutral)
}

fn in_vehicle(world: &World, player_oid: i32) -> bool {
    world
        .objects
        .has_component::<data::model::boat::InVehicle>(&player_oid)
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

/// `Creature.getId()` as `isInCategory` uses it.
fn category_id(world: &World, who: &Effector) -> Option<i32> {
    if let Some(p) = world.objects.get_component::<Player>(&who.object_id) {
        return Some(p.class_id);
    }
    npc_id_of(world, who.object_id)
}

/// `ItemTemplate.isOlyRestrictedItem()` — the flag OR the config list.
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

/// The failing block's own message: a literal string, a `SystemMessageId`, or
/// nothing at all.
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

/// Send to whoever is driving `object_id` — a pet's messages go to its owner's
/// client, which is what `player.sendPacket` does at the pet call sites.
fn send_sm(world: &World, object_id: i32, message_id: i16, params: &[SmParam]) {
    let target = crate::game_loop::servitor::owner_of(world, object_id).unwrap_or(object_id);
    send_sm_to_player(world, target, message_id, params);
}

/// Java `Player.checkItemRestriction` — re-run every equipped item's
/// conditions and strip what no longer passes.
///
/// This is the other half of the gate: [`check_condition`] stops an item going
/// **on**, and this takes off what stopped qualifying while worn. Java calls it
/// wherever one of the inputs can change without an equip — a level or class
/// change (`rewardSkills`), a PK (`onPlayerKill`), a pledge-class change, a
/// teleport (`onTeleported`, which is how the zone- and instance-gated items
/// come off), the Olympiad match start, a clan leader handover and the end of a
/// siege.
///
/// Two narrowings, both recorded rather than silent:
///
/// * Java sends a bare `InventoryUpdate`; the port unequips through
///   `unequip_if_worn`, which also refreshes `ExUserInfoEquipSlot`/`UserInfo`.
///   Every other unequip path here does the same, and the client needs the
///   refresh to stop drawing the item.
/// * The cloak `return` is Java's, not a typo: a cloak coming off ends the
///   whole sweep, so a second failing item stays on until the next call. It is
///   reproduced because the message it sends ("your armor set is no longer
///   complete") is the one the cloak condition exists for.
pub(crate) fn check_item_restriction(world: &mut World, player_oid: i32) {
    let Some(client_id) = crate::game_loop::helpers::client_for_player(world, player_oid) else {
        // Not connected: nothing to send, and the next login re-checks.
        return;
    };
    // Snapshot first — the sweep mutates the paperdoll it is walking.
    let worn: Vec<(i32, i32, i32)> = world
        .objects
        .get_component::<data::model::inventory::Inventory>(&player_oid)
        .map(|inv| {
            inv.equipped_items()
                .iter()
                .map(|i| (i.object_id, i.item_id, i.enchant_level))
                .collect()
        })
        .unwrap_or_default();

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

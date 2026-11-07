//! The wedding mod (`Custom/Wedding.ini`, off on this dist): Java's
//! `CoupleManager`, the `Player` engagement fields and `engageAnswer`, the
//! `EnterWorld` couple lookup, and the voiced `.engage`, `.divorce` and
//! `.gotolove` (`handlers/chat/commands/voiced/Wedding`). The Wedding
//! Manager NPC is [`crate::scripts::wedding`].
//!
//! # Java quirks kept
//!
//! - `married` is written with MySQL's `setBoolean` (`"1"`) and read back
//!   with `Boolean.parseBoolean`, so after a restart every couple is only
//!   engaged again.
//! - `.engage` reads the target's whole `character_friends` list, block
//!   list included.
//! - `.divorce` of a couple the manager does not hold (`getCoupleIndex` -1)
//!   throws in `deleteCouple`: the partner has already been told and paid,
//!   and both stay as they are.
//! - `.divorce` takes the fee with `Inventory.reduceAdena`, which sends no
//!   message, and the partner's refund is silent too.
//! - `.gotolove`'s skill lock is lifted only when the teleport happens: a
//!   player who died meanwhile, or whose partner stood in a running siege,
//!   keeps every skill disabled.
//! - The punishment for a second `.engage` is a big head (until logout) and
//!   the Seven Signs debuff, the mage one for mages.

use crate::model::wedding::{Couple, WeddingState};
use crate::world::World;

/// `.gotolove`'s escape animation.
const GO_TO_LOVE_SKILL: i32 = 1050;
/// `.engage`'s infidelity debuffs: fighter, mage.
const INFIDELITY_FIGHTER: i32 = 4361;
const INFIDELITY_MAGE: i32 = 4362;

fn message(world: &World, object_id: i32, text: &str) {
    crate::game_loop::helpers::send_message_to_player(world, object_id, text);
}

/// The player's wedding fields; the defaults for one not in the map.
pub(crate) fn state(world: &World, object_id: i32) -> WeddingState {
    world.wedding.get(&object_id).copied().unwrap_or_default()
}

pub(crate) fn state_mut(world: &mut World, object_id: i32) -> &mut WeddingState {
    world.wedding.entry(object_id).or_default()
}

/// Whether `object_id` is an online player.
fn online(world: &World, object_id: i32) -> bool {
    world
        .objects
        .has_component::<crate::model::Player>(&object_id)
}

/// `CoupleManager`'s load, kept only with `AllowWedding` (Java builds the
/// manager only then).
pub(crate) fn on_loaded(world: &mut World, couples: Vec<Couple>) {
    if world.cfg.wedding.enabled {
        world.couples = couples;
    }
}

/// `EnterWorld`'s wedding checks: the couple the player is in, then "Your
/// partner has logged in." to the partner.
pub(crate) fn on_enter_world(world: &mut World, object_id: i32) {
    world.wedding.remove(&object_id);
    if !world.cfg.wedding.enabled {
        return;
    }
    let found: Vec<(bool, i32, i32)> = world
        .couples
        .iter()
        .filter(|c| c.player1_id == object_id || c.player2_id == object_id)
        .map(|c| {
            let partner = if c.player1_id == object_id {
                c.player2_id
            } else {
                c.player1_id
            };
            (c.married, c.id, partner)
        })
        .collect();
    for (married, couple_id, partner_id) in found {
        let s = state_mut(world, object_id);
        if married {
            s.married = true;
        }
        s.couple_id = couple_id;
        s.partner_id = partner_id;
    }
    let partner_id = state(world, object_id).partner_id;
    if partner_id != 0 && online(world, partner_id) {
        message(world, partner_id, "Your partner has logged in.");
    }
}

/// The `Player` object going away takes its wedding fields with it.
pub(crate) fn on_leave_world(world: &mut World, object_id: i32) {
    world.wedding.remove(&object_id);
}

/// `CoupleManager.createCouple`: refused unless both are online and free;
/// the couple gets a world id and both dates now.
fn create_couple(world: &mut World, player1: i32, player2: i32) {
    if !online(world, player1)
        || !online(world, player2)
        || state(world, player1).partner_id != 0
        || state(world, player2).partner_id != 0
    {
        return;
    }
    let Some(id) = world.alloc_object_id() else {
        return;
    };
    let now = commons::util::now_millis();
    let couple = Couple {
        id,
        player1_id: player1,
        player2_id: player2,
        married: false,
        affianced_date: now,
        wedding_date: now,
    };
    let _ = world.db.send(crate::db::DbCommand::InsertCouple {
        couple: couple.clone(),
    });
    world.couples.push(couple);
    state_mut(world, player1).partner_id = player2;
    state_mut(world, player2).partner_id = player1;
    state_mut(world, player1).couple_id = id;
    state_mut(world, player2).couple_id = id;
}

/// `CoupleManager.deleteCouple`: both online partners freed, the row
/// deleted. `false` where Java throws (no such couple).
fn delete_couple(world: &mut World, couple_id: i32) -> bool {
    let Some(index) = world.couples.iter().position(|c| c.id == couple_id) else {
        return false;
    };
    let couple = world.couples.remove(index);
    for oid in [couple.player1_id, couple.player2_id] {
        if online(world, oid) {
            let s = state_mut(world, oid);
            s.partner_id = 0;
            s.married = false;
            s.couple_id = 0;
        }
    }
    let _ = world
        .db
        .send(crate::db::DbCommand::DeleteCouple { id: couple_id });
    true
}

/// `Couple.marry` on the couple `couple_id`.
pub(crate) fn marry(world: &mut World, couple_id: i32) {
    let wedding_date = commons::util::now_millis();
    if let Some(c) = world.couples.iter_mut().find(|c| c.id == couple_id) {
        c.married = true;
        c.wedding_date = wedding_date;
    }
    let _ = world.db.send(crate::db::DbCommand::MarryCouple {
        id: couple_id,
        wedding_date,
    });
}

/// The voiced commands, registered with `AllowWedding`.
pub(crate) fn handle_voiced(world: &mut World, client_id: u32, object_id: i32, command: &str) {
    // `command.startsWith(...)`, so `.engage now` still engages.
    if command.starts_with("engage") {
        engage(world, object_id);
    } else if command.starts_with("divorce") {
        divorce(world, object_id);
    } else if command.starts_with("gotolove") {
        go_to_love(world, client_id, object_id);
    }
}

/// `.divorce`: the married pay `WeddingDivorceCosts` percent of their adena
/// to the partner; an engagement is simply broken.
fn divorce(world: &mut World, object_id: i32) {
    let me = state(world, object_id);
    if me.partner_id == 0 {
        return;
    }
    let mut adena_amount = 0;
    if me.married {
        message(world, object_id, "You are now divorced.");
        adena_amount = (crate::game_loop::character::inventory::adena(world, object_id) / 100)
            * world.cfg.wedding.divorce_costs;
        if adena_amount > 0 {
            crate::game_loop::character::inventory::take_items(
                world,
                crate::game_loop::helpers::client_for_player(world, object_id).unwrap_or(0),
                object_id,
                crate::data::item_data::ADENA_ID,
                adena_amount,
            );
        }
    } else {
        message(world, object_id, "You have broken up as a couple.");
    }
    let partner = me.partner_id;
    if online(world, partner) {
        let married = state(world, partner).married;
        state_mut(world, partner).partner_id = 0;
        message(
            world,
            partner,
            if married {
                "Your spouse has decided to divorce you."
            } else {
                "Your fiance has decided to break the engagement with you."
            },
        );
        if adena_amount > 0 {
            // `addAdena(REFUND, amount, null, false)`: no message.
            if let Some(changes) =
                crate::game_loop::character::inventory::add_inventory_item_changes(
                    world,
                    partner,
                    crate::data::item_data::ADENA_ID,
                    adena_amount,
                )
            {
                crate::game_loop::character::inventory::send_inventory_update(
                    world, partner, changes,
                );
            }
        }
    }
    delete_couple(world, me.couple_id);
}

/// `.engage`: a confirm dialog to the targeted player, who must have the
/// engager on their friends list.
fn engage(world: &mut World, object_id: i32) {
    let Some(target) = crate::game_loop::combat::target::current(world, object_id) else {
        message(world, object_id, "You have no one targeted.");
        return;
    };
    if !online(world, target) {
        message(
            world,
            object_id,
            "You can only ask another player to engage you.",
        );
        return;
    }
    if state(world, object_id).partner_id != 0 {
        message(world, object_id, "You are already engaged.");
        if world.cfg.wedding.punish_infidelity {
            punish_infidelity(world, object_id);
        }
        return;
    }
    if target == object_id {
        message(
            world,
            object_id,
            "Is there something wrong with you, are you trying to go out with youself?",
        );
        return;
    }
    let them = state(world, target);
    if them.married {
        message(world, object_id, "Player already married.");
        return;
    }
    if them.engage_request {
        message(world, object_id, "Player already asked by someone else.");
        return;
    }
    if them.partner_id != 0 {
        message(
            world,
            object_id,
            "Player already engaged with someone else.",
        );
        return;
    }
    let female = |oid: i32| {
        world
            .objects
            .get_component::<crate::model::Player>(&oid)
            .is_some_and(|p| p.is_female)
    };
    if female(target) == female(object_id) && !world.cfg.wedding.same_sex {
        message(
            world,
            object_id,
            "Gay marriage is not allowed on this server!",
        );
        return;
    }
    // `SELECT friendId FROM character_friends WHERE charId=?` — both
    // relations.
    let on_friend_list = world
        .objects
        .get_component::<crate::model::components::social::Friends>(&target)
        .is_some_and(|f| f.0.iter().any(|f| f.char_id == object_id))
        || world
            .block_lists
            .get(&target)
            .is_some_and(|b| b.contains(&object_id));
    if !on_friend_list {
        message(
            world,
            object_id,
            "The player you want to ask is not on your friends list, you must first be on each others friends list before you choose to engage.",
        );
        return;
    }
    {
        let s = state_mut(world, target);
        s.engage_request = true;
        s.engage_id = object_id;
        s.engage_dialog = true;
    }
    let name = crate::game_loop::helpers::player_name_or_empty(world, object_id);
    crate::game_loop::helpers::send_to_player(
        world,
        target,
        crate::network::server_packets::confirm_dlg_with(
            crate::network::server_packets::S1_3_MESSAGE_ID,
            &[crate::network::server_packets::SmParam::Text(format!(
                "{name} is asking to engage you. Do you want to start a new relationship?"
            ))],
            15 * 1000,
            0,
        ),
    );
}

/// `WeddingPunishInfidelity`: the big head, and the Seven Signs debuff
/// (level 2 past level 40) unless already under it.
fn punish_infidelity(world: &mut World, object_id: i32) {
    if let Some(ave) = crate::model::skill::abnormal::abnormal_visual_client_id("BIG_HEAD") {
        crate::game_loop::admin::effects::set_admin_visual(world, object_id, ave, true);
        crate::game_loop::admin::flags::push_admin_visuals(world, object_id);
    }
    let Some((level, class_id)) = world
        .objects
        .get_component::<crate::model::Player>(&object_id)
        .map(|p| (p.level, p.class_id))
    else {
        return;
    };
    let skill_level = if level > 40 { 2 } else { 1 };
    let skill_id = if crate::model::class_names::is_mage(class_id) {
        INFIDELITY_MAGE
    } else {
        INFIDELITY_FIGHTER
    };
    if crate::game_loop::skills::abnormal::has_buff(world, object_id, skill_id) {
        return;
    }
    if let Some(skill) = crate::game_loop::skills::skill_by_id(world, skill_id, skill_level) {
        crate::game_loop::skills::effects::apply_skill_effects(world, object_id, object_id, &skill);
    }
}

/// `DlgAnswer`'s `S1_3` branch for `PlayerAction.USER_ENGAGE`: claimed
/// whenever that action was pending; answered only with `AllowWedding`.
pub(crate) fn handle_engage_dialog(
    world: &mut World,
    object_id: i32,
    message_id: i32,
    answer: i32,
) -> bool {
    if message_id != crate::network::server_packets::S1_3_MESSAGE_ID
        || !state(world, object_id).engage_dialog
    {
        return false;
    }
    state_mut(world, object_id).engage_dialog = false;
    if world.cfg.wedding.enabled {
        engage_answer(world, object_id, answer);
    }
    true
}

/// `Player.engageAnswer`.
fn engage_answer(world: &mut World, object_id: i32, answer: i32) {
    let me = state(world, object_id);
    if !me.engage_request || me.engage_id == 0 {
        return;
    }
    let requester = me.engage_id;
    {
        let s = state_mut(world, object_id);
        s.engage_request = false;
        s.engage_id = 0;
    }
    if !online(world, requester) {
        return;
    }
    if answer == 1 {
        create_couple(world, requester, object_id);
        message(world, requester, "Request to Engage has been >ACCEPTED<");
    } else {
        message(world, requester, "Request to Engage has been >DENIED<!");
    }
}

/// `TimeUtil.formatDuration`.
fn format_duration(millis: i64) -> String {
    if millis < 1 {
        return "0 milliseconds".to_string();
    }
    let mut rest = millis;
    let mut parts = Vec::new();
    for (unit, ms) in [
        ("day", 24 * 60 * 60 * 1000),
        ("hour", 60 * 60 * 1000),
        ("minute", 60 * 1000),
        ("second", 1000),
        ("millisecond", 1),
    ] {
        let n = rest / ms;
        rest %= ms;
        if n > 0 {
            parts.push(format!("{n} {unit}{}", if n > 1 { "s" } else { "" }));
        }
    }
    parts.join(", ")
}

/// Whether a siege is running where `object_id` stands
/// (`SiegeManager.getSiege(player).isInProgress()`).
fn in_running_siege(world: &World, object_id: i32) -> bool {
    crate::game_loop::space::position::maybe_position(world, object_id).is_some_and(|p| {
        crate::game_loop::siege::active_siege_castle_at(world, p.x, p.y, p.z).is_some()
    })
}

fn in_no_summon_friend_zone(world: &World, object_id: i32) -> bool {
    crate::game_loop::space::position::maybe_position(world, object_id)
        .is_some_and(|p| world.data.zone_data.in_no_summon_friend_zone(p.x, p.y, p.z))
}

/// `isInOlympiadMode()`.
fn in_olympiad(world: &World, object_id: i32) -> bool {
    crate::game_loop::olympiad::in_match(world, object_id)
}

/// `inObserverMode()`.
fn observing(world: &World, object_id: i32) -> bool {
    crate::game_loop::space::observation::is_observing(world, object_id)
        || crate::game_loop::olympiad::is_observing(world, object_id)
}

/// `.gotolove`: after `WeddingTeleportDuration` seconds of an escape
/// animation with every skill locked, to where the partner stood.
fn go_to_love(world: &mut World, client_id: u32, object_id: i32) {
    let cfg = world.cfg.wedding.clone();
    let teleport_timer = cfg.teleport_duration * 1000;
    if !cfg.teleport {
        message(
            world,
            object_id,
            "The 'Go to Love' teleport feature has been disabled.",
        );
        return;
    }
    let me = state(world, object_id);
    if !me.married {
        message(world, object_id, "You're not married.");
        return;
    }
    if me.partner_id == 0 {
        message(
            world,
            object_id,
            "Couldn't find your fiance in the Database - Inform a Gamemaster.",
        );
        let name = crate::game_loop::helpers::player_name_or_empty(world, object_id);
        tracing::error!("Married but couldn't find parter for {name}");
        return;
    }
    let player = |oid: i32| {
        world
            .objects
            .get_component::<crate::model::Player>(&oid)
            .cloned()
    };
    let Some(p) = player(object_id) else {
        return;
    };
    let mine: [(bool, &str); 9] = [
        (
            crate::game_loop::siege::combat_flag::is_equipped(world, object_id),
            "While you are holding a Combat Flag or Territory Ward you can't go to your love!",
        ),
        (
            p.cursed_weapon_equipped_id != 0,
            "While you are holding a Cursed Weapon you can't go to your love!",
        ),
        (p.jailed, "You are in Jail!"),
        (
            in_olympiad(world, object_id),
            "You are in the Olympiad now.",
        ),
        (p.registered_on_event, "You are registered in an event."),
        (
            crate::game_loop::combat::duel::is_in_duel(world, object_id),
            "You are in a duel!",
        ),
        (observing(world, object_id), "You are in the observation."),
        (
            in_running_siege(world, object_id),
            "You are in a siege, you cannot go to your partner.",
        ),
        (
            in_no_summon_friend_zone(world, object_id),
            "You are in area which blocks summoning.",
        ),
    ];
    if let Some((_, text)) = mine.iter().find(|(refused, _)| *refused) {
        message(world, object_id, text);
        return;
    }
    let partner_id = me.partner_id;
    let Some(partner) = player(partner_id) else {
        message(world, object_id, "Your partner is not online.");
        return;
    };
    let theirs: [(bool, &str); 9] = [
        (
            crate::game_loop::helpers::instance_of(world, object_id)
                != crate::game_loop::helpers::instance_of(world, partner_id),
            "Your partner is in another World!",
        ),
        (partner.jailed, "Your partner is in Jail."),
        (
            partner.cursed_weapon_equipped_id != 0,
            "Your partner is holding a Cursed Weapon and you can't go to your love!",
        ),
        (
            in_olympiad(world, partner_id),
            "Your partner is in the Olympiad now.",
        ),
        (
            partner.registered_on_event,
            "Your partner is registered in an event.",
        ),
        (
            crate::game_loop::combat::duel::is_in_duel(world, partner_id),
            "Your partner is in a duel.",
        ),
        (
            observing(world, partner_id),
            "Your partner is in the observation.",
        ),
        (
            in_running_siege(world, partner_id),
            "Your partner is in a siege, you cannot go to your partner.",
        ),
        (
            in_no_summon_friend_zone(world, partner_id),
            "Your partner is in area which blocks summoning.",
        ),
    ];
    if let Some((_, text)) = theirs.iter().find(|(refused, _)| *refused) {
        message(world, object_id, text);
        return;
    }
    // `reduceAdena(FEE, price, null, true)`: the short purse is told inside.
    if !crate::game_loop::character::inventory::destroy_item_by_item_id(
        world,
        client_id,
        object_id,
        crate::data::item_data::ADENA_ID,
        cfg.teleport_price,
        true,
    ) {
        return;
    }
    message(
        world,
        object_id,
        &format!(
            "You will be teleported to your partner in {}.",
            format_duration(i64::from(teleport_timer))
        ),
    );
    // `getAI().setIntentionIdle()`.
    world
        .objects
        .remove_component::<crate::model::components::combat::Intent>(&object_id);
    crate::game_loop::space::position::stop_movement(world, object_id);
    // The SoE animation: target self, every skill locked, the cast bar.
    crate::game_loop::combat::target::set_target(world, client_id, object_id, Some(object_id));
    world
        .objects
        .add_components(&object_id, crate::model::components::combat::SkillsDisabled);
    if let Some(pos) = crate::game_loop::space::position::maybe_position(world, object_id) {
        let at = (object_id, pos.x, pos.y, pos.z);
        let msu = crate::network::server_packets::magic_skill_use_raw(
            at,
            at,
            GO_TO_LOVE_SKILL,
            1,
            teleport_timer,
        );
        crate::game_loop::net::broadcast::broadcast_including_self(world, object_id, &msu);
    }
    crate::game_loop::helpers::send_to_player(
        world,
        object_id,
        crate::network::server_packets::setup_gauge(object_id, 0, teleport_timer),
    );
    let Some(to) = crate::game_loop::space::position::maybe_position(world, partner_id) else {
        return;
    };
    let token = world.next_request_seq();
    state_mut(world, object_id).teleport_token = token;
    world.scheduler.schedule(
        world.tick + crate::scheduler::ms_to_ticks(teleport_timer),
        crate::scheduler::ScheduledTask::WeddingTeleport {
            object_id,
            token,
            to: (to.x, to.y, to.z),
        },
    );
}

/// `EscapeFinalizer.run`, for the `.gotolove` that armed it (`token`).
pub(crate) fn on_teleport(world: &mut World, object_id: i32, token: u64, to: (i32, i32, i32)) {
    if !online(world, object_id) || state(world, object_id).teleport_token != token {
        return;
    }
    if crate::game_loop::helpers::is_dead(world, object_id) {
        return;
    }
    if crate::game_loop::siege::active_siege_castle_at(world, to.0, to.1, to.2).is_some() {
        message(
            world,
            object_id,
            "Your partner is in siege, you can't go to your partner.",
        );
        return;
    }
    world
        .objects
        .remove_component::<crate::model::components::combat::SkillsDisabled>(&object_id);
    crate::game_loop::combat::death::teleport_player(world, object_id, to.0, to.1, to.2);
}

#[cfg(test)]
mod tests {
    #[test]
    fn format_duration_is_java_s() {
        assert_eq!(super::format_duration(60_000), "1 minute");
        assert_eq!(
            super::format_duration(61_500),
            "1 minute, 1 second, 500 milliseconds"
        );
        assert_eq!(super::format_duration(0), "0 milliseconds");
        assert_eq!(super::format_duration(7_200_000), "2 hours");
    }
}

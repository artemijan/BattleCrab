//! Skill handlers: the casting pipeline (`cast`), effect application
//! (`effects`), and skill acquisition (inline here).

pub(crate) mod abnormal;
pub(crate) mod affect;
pub(crate) mod cast;
pub(crate) mod conditions;
pub(in crate::game_loop) mod cubic;
pub(in crate::game_loop) mod effect_point;
pub(crate) mod effects;
pub(crate) mod enchant;
pub(crate) mod guardian;
pub(crate) mod instant;
pub(crate) mod replace;
pub(crate) mod shadow;

use crate::game_loop::admin::refresh_skill_list;
use crate::game_loop::character::inventory;
use crate::game_loop::helpers::send_sm_to_client;
use crate::game_loop::helpers::send_to_client;
use crate::model;
use crate::network::client_packets as cp;
use crate::network::server_packets;
use crate::world::World;

/// `RequestMagicSkillList` (0x38) — the client asking for its own skill list
/// again, which it does whenever the skills window is reopened.
///
/// Java verifies the packet's object id against the sender's and **logs and
/// drops** a mismatch rather than serving another player's book; that check is
/// the whole reason the packet carries an id it could have derived.
pub(crate) fn handle_request_magic_skill_list(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    let mut r = commons::network::PacketReader::new(body);
    let Some(object_id) = r.read_i32() else {
        return;
    };
    if object_id != player {
        tracing::warn!(
            "Player {player} requested RequestMagicSkillList with different object id: {object_id}"
        );
        return;
    }
    refresh_skill_list(world, object_id);
}

/// `addSkill(skill, false)`: held in [`OptionSkills`], never stored. A
/// level the datapack lacks adds nothing. A passive's stats wait for the
/// caller's `recompute_conditioned_passives`.
///
/// [`OptionSkills`]: crate::model::components::skills::OptionSkills
pub(crate) fn add_unstored_skill(world: &mut World, oid: i32, skill_id: i32, level: i32) {
    if world.data.skill_data.get(skill_id, level).is_none() {
        return;
    }
    if let Some(o) = world
        .objects
        .get_component_mut::<crate::model::components::skills::OptionSkills>(&oid)
    {
        o.0.insert(skill_id, level);
    }
}

/// `removeSkill(skill)` for a skill held either unstored or in the book,
/// with its passive's stats.
pub(crate) fn remove_unstored_or_known_skill(world: &mut World, oid: i32, skill_id: i32) {
    let mut removed = false;
    if let Some(o) = world
        .objects
        .get_component_mut::<crate::model::components::skills::OptionSkills>(&oid)
    {
        removed |= o.0.remove(&skill_id).is_some();
    }
    if let Some(b) = world
        .objects
        .get_component_mut::<crate::model::components::skills::SkillBook>(&oid)
    {
        removed |= b.0.remove(&skill_id).is_some();
    }
    if removed {
        crate::game_loop::stats::context::with_stat_ctx(world, oid, |ctx| ctx.remove(skill_id));
    }
}

/// Java `Player.removeSkill(id)` — take the skill out of the book **and** stop
/// what it landed (`Creature.removeSkill` → `EffectList.stopSkillEffects`).
///
/// Dropping the `SkillBook` entry on its own is not enough: a passive skill's
/// stat effects live on as a hidden `passive` buff, and
/// [`super::stats::passive_skills::recompute_conditioned_passives`] deliberately only
/// manages passive buffs whose skill is *still in the book* (clan skills and
/// the expertise penalties are passive buffs with no book entry and must not be
/// swept), so a skill that has just left it is invisible to that diff and its
/// modifiers would stay applied for the rest of the session.
pub(crate) fn remove_player_skill(world: &mut World, object_id: i32, skill_id: i32) {
    let removed = world
        .objects
        .get_component_mut::<crate::model::components::skills::SkillBook>(&object_id)
        .and_then(|book| book.0.remove(&skill_id));
    // A no-op when the skill landed nothing (an active skill, or a passive with
    // no stat effects); otherwise it unmerges the modifiers, recomputes the max
    // vitals and rebroadcasts, exactly as a dispel of the same buff would.
    effects::handle_buff_expire(world, object_id, skill_id);
    // A passive's `onExit` runs even when it landed no buff: a passive
    // `ReplaceSkillBySkill` swaps its original back.
    if let Some(level) = removed {
        for effect in replace::effects_of(world, skill_id, level) {
            replace::exit(world, object_id, &effect);
        }
        // `TriggerSkillByStat.onExit`: what the passive fired goes with it.
        if let Some(carrier) = skill_by_id(world, skill_id, level) {
            effects::stop_stat_trigger(world, object_id, &carrier);
        }
    }
}

/// Port of `clientpackets/RequestDispel.runImpl` — the client's alt+click
/// buff-cancel on a buff icon (ex-opcode `0xD0:0x0048`). Strips one buff off the
/// player (forced removal, reverting its stats and refreshing the icons), gated
/// exactly as Java gates it.
pub(crate) fn handle_request_dispel(world: &mut World, client_id: u32, ex_body: &[u8]) {
    let Some(pkt) = cp::combat::RequestDispel::read(ex_body) else {
        return;
    };
    // Java: `(_skillId <= 0) || (_skillLevel <= 0)` → return.
    if pkt.skill_id <= 0 || pkt.skill_level <= 0 {
        return;
    }
    let Some(object_id) = world.player_oid(client_id) else {
        return;
    };
    // Java looks up `(skillId, skillLevel, skillSubLevel)`; the Rust skill store
    // is keyed by `(id, level)` only (sub-level is always 0 in Interlude), so the
    // sub-level is validated in the reader but not used for the lookup.
    let (can_be_dispelled, is_debuff, is_transform, is_dance, skill_id) =
        match world.data.skill_data.get(pkt.skill_id, pkt.skill_level) {
            Some(skill) => (
                skill.can_be_dispelled,
                skill.is_debuff,
                skill.abnormal_type == "TRANSFORM",
                skill.magic_type == 3, // Java `Skill.isDance()`
                skill.id,
            ),
            None => return,
        };
    // Java: `!skill.canBeDispelled() || skill.isDebuff()` → return, then the
    // TRANSFORM abnormal-type guard, then the dance gate under `DanceCancelBuff`.
    if !can_be_dispelled || is_debuff || is_transform {
        return;
    }
    if is_dance && !world.cfg.character.dance_cancel_buff {
        return;
    }
    // Java: `player.getObjectId() == _objectId` → `stopSkillEffects(REMOVED, id)`.
    // `handle_buff_expire` is the forced-removal path (reverts stats, rebroadcasts
    // UserInfo + AbnormalStatusUpdate) — same end state as `stopSkillEffects`.
    if pkt.object_id == object_id {
        effects::handle_buff_expire(world, object_id, skill_id);
    } else if crate::game_loop::servitor::pet_of(world, object_id) == Some(pkt.object_id)
        || crate::game_loop::servitor::servitor_of(world, object_id) == Some(pkt.object_id)
    {
        // Java's else branch: the alt-clicked object is the player's pet
        // (`getPet()`) or servitor (`getServitor(_objectId)`) — strip it there.
        effects::handle_buff_expire(world, pkt.object_id, skill_id);
    }
}

/// Port of `clientpackets/RequestAcquireSkill.runImpl`, `AcquireSkillType::CLASS`
/// only (see the G6 plan's scope notes — every other type is silently
/// ignored, same as Java ignores an out-of-state/unsupported request).
/// `RequestAcquireSkillInfo`'s CLASS branch: the learn detail of the clicked
/// skill, looked up under its original id (`ExAcquireSkillInfo`). Java skips
/// the trainer check for this type.
pub(crate) fn handle_request_class_skill_info(
    world: &World,
    client_id: u32,
    skill_id: i32,
    skill_level: i32,
) {
    if skill_id <= 0 || skill_level <= 0 {
        return;
    }
    let Some(object_id) = world.player_oid(client_id) else {
        return;
    };
    let original_id = replace::original_skill(world, object_id, skill_id);
    if world
        .data
        .skill_data
        .get(original_id, skill_level)
        .is_none()
    {
        return;
    }
    let Some(class_id) = world
        .objects
        .get_component::<crate::model::Player>(&object_id)
        .map(|p| p.class_id)
    else {
        return;
    };
    let Some(learn) = world
        .data
        .skill_trees
        .skill_learn(class_id, original_id, skill_level)
    else {
        return;
    };
    let book = world
        .objects
        .get_component::<crate::model::components::skills::SkillBook>(&object_id);
    let removed: Vec<(i32, i32)> = learn
        .remove_skills
        .iter()
        .filter_map(|&(id, _)| Some((id, *book?.0.get(&id)?)))
        .collect();
    send_to_client(
        world,
        client_id,
        server_packets::ex_acquire_skill_info(
            replace::replacement_skill(world, object_id, learn.skill_id),
            learn.skill_level,
            learn.level_up_sp,
            learn.get_level,
            learn.get_dual_class_level,
            &learn.required_items,
            &removed,
        ),
    );
}

pub(crate) fn handle_request_acquire_skill(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(pkt) = cp::combat::RequestAcquireSkill::read(body) else {
        return;
    };
    if pkt.acquire_type == cp::combat::RequestAcquireSkill::PLEDGE {
        // The rep-gated clan-skill learn (G18) lives with the clan handlers.
        super::clans::handle_learn_pledge_skill(world, client_id, pkt.skill_id, pkt.skill_level);
        return;
    }
    if pkt.acquire_type == cp::combat::RequestAcquireSkill::SUBPLEDGE {
        super::clans::handle_learn_sub_pledge_skill(
            world,
            client_id,
            pkt.skill_id,
            pkt.skill_level,
            pkt.sub_type,
        );
        return;
    }
    if pkt.acquire_type != cp::combat::RequestAcquireSkill::CLASS {
        return;
    }
    let Some(object_id) = world.player_oid(client_id) else {
        return;
    };
    // Java: `(_level < 1) || (_level > 1000) || (_id < 1)` — a malformed
    // request is a packet-manipulation signature and punishes.
    if pkt.skill_level < 1 || pkt.skill_level > 1000 || pkt.skill_id < 1 {
        super::moderation::punishment::illegal_action(
            world,
            object_id,
            "Wrong Packet Data in Aquired Skill",
        );
        return;
    }
    // "Consider skill replacements": the player learns the id they cast, and
    // the tree entry is the original's.
    let skill_id = replace::replacement_skill(world, object_id, pkt.skill_id);
    let original_id = replace::original_skill(world, object_id, pkt.skill_id);
    if world
        .data
        .skill_data
        .get(skill_id, pkt.skill_level)
        .is_none()
    {
        return;
    }
    // Java's hack check: class skills must be learned in order. Learning a
    // level already known is a silent refusal; skipping a level warns the
    // client and writes an audit record (punishment NONE).
    let prev_level = world
        .objects
        .get_component::<crate::model::components::skills::SkillBook>(&object_id)
        .and_then(|b| b.0.get(&skill_id).copied())
        .unwrap_or(0);
    if prev_level == pkt.skill_level {
        return;
    }
    if prev_level != pkt.skill_level - 1 {
        send_to_client(
            world,
            client_id,
            server_packets::system_message_with(
                server_packets::sm_ids::THE_PREVIOUS_LEVEL_SKILL_HAS_NOT_BEEN_LEARNED,
                &[],
            ),
        );
        super::moderation::punishment::handle_illegal_player_action(
            world,
            object_id,
            &format!(
                "Player {object_id} is requesting skill Id: {} level {} without knowing it's previous level!",
                pkt.skill_id, pkt.skill_level
            ),
            crate::model::punishment::IllegalActionPunishment::None,
        );
        return;
    }

    let Some(player) = world
        .objects
        .get_component::<crate::model::Player>(&object_id)
    else {
        return;
    };
    let Some(learn) =
        world
            .data
            .skill_trees
            .skill_learn(player.class_id, original_id, pkt.skill_level)
    else {
        return;
    };
    // `RequestAcquireSkill.checkPlayerSkill` gates, in Java's order: minimum
    // level first, then SP (the SP gate only bites a skill that actually costs
    // SP). Each failure sends its own SystemMessage and stops.
    if learn.get_level > player.level {
        send_to_client(
            world,
            client_id,
            server_packets::system_message_with(
                server_packets::sm_ids::YOU_DO_NOT_MEET_THE_SKILL_LEVEL_REQUIREMENTS,
                &[],
            ),
        );
        return;
    }
    if learn.level_up_sp > 0 && learn.level_up_sp > player.sp {
        send_to_client(
            world,
            client_id,
            server_packets::system_message_with(
                server_packets::sm_ids::YOU_DO_NOT_HAVE_ENOUGH_SP_TO_LEARN_THIS_SKILL,
                &[],
            ),
        );
        return;
    }
    let (skill_level, mut level_up_sp) = (learn.skill_level, learn.level_up_sp);
    // Java's `<item id count/>` children (`SkillLearn.getRequiredItems`) — on
    // this dist only Divine Inspiration (1405) carries any, its four Ancient
    // Books. Cloned out of `world.data` so the consumption below can take
    // `&mut world`.
    let required_items = learn.required_items.clone();

    // `if (!Config.DIVINE_SP_BOOK_NEEDED && (_id == DIVINE_INSPIRATION)) return true;`
    // — and that `return` sits *above* Java's SP deduction, so waiving the book
    // also waives the SP cost (the "enough SP?" gate above still applied). Kept
    // verbatim; `DivineInspirationSpBookNeeded = False` on this dist, so this is
    // the live branch for 1405.
    let book_waived = !world.cfg.character.divine_inspiration_sp_book_needed
        && skill_id == crate::data::skill_tree::DIVINE_INSPIRATION_SKILL_ID;
    if book_waived {
        level_up_sp = 0;
    } else if !required_items.is_empty() {
        // Java checks the whole list first, then consumes — a player short on the
        // second book keeps the first.
        let Some(inv) = world
            .objects
            .get_component::<crate::model::inventory::Inventory>(&object_id)
        else {
            return;
        };
        if required_items
            .iter()
            .any(|&(item_id, count)| inv.count_of(item_id) < count)
        {
            send_to_client(
                world,
                client_id,
                server_packets::system_message_with(
                    server_packets::sm_ids::YOU_DO_NOT_HAVE_ENOUGH_ITEMS_TO_LEARN_THIS_SKILL,
                    &[],
                ),
            );
            return;
        }
        // `destroyItemByItemId("SkillLearn", …, sendMessage = true)`: the
        // `InventoryUpdate` plus the disappear message per book. The message
        // rides the destroy's success, as it does inside Java's helper — the
        // check above means it always succeeds, but a failure must stay silent
        // rather than announce an item that never left the bag.
        for &(item_id, count) in &required_items {
            if !inventory::take_items(world, client_id, object_id, item_id, count) {
                continue;
            }
            if count > 1 {
                send_sm_to_client(
                    world,
                    client_id,
                    server_packets::sm_ids::S2_S1_S_DISAPPEARED,
                    &[
                        server_packets::SmParam::ItemName(item_id),
                        server_packets::SmParam::Long(count),
                    ],
                );
            } else {
                send_sm_to_client(
                    world,
                    client_id,
                    server_packets::sm_ids::S1_DISAPPEARED,
                    &[server_packets::SmParam::ItemName(item_id)],
                );
            }
        }
    }

    if let Some(player) = world
        .objects
        .get_component_mut::<crate::model::Player>(&object_id)
    {
        player.sp -= level_up_sp;
    }
    if let Some(book) = world
        .objects
        .get_component_mut::<crate::model::components::skills::SkillBook>(&object_id)
    {
        // Memory-first: the learned skill (and the SP spend above) live in memory
        // and persist on the next flush.
        book.0.insert(skill_id, skill_level);
    }
    // A newly learned passive (e.g. Shield Mastery, Expand Inventory) must
    // contribute its `StatModifier` immediately, not just at the next login —
    // `recompute_conditioned_passives` already diffs "book vs currently-applied
    // passive buffs" generically (it isn't armor-condition-specific despite the
    // module name), so this reuses it rather than a bespoke re-apply.
    super::stats::passive_skills::recompute_conditioned_passives(world, object_id);

    if let Some(v) = crate::model::PlayerView::of_world(world, object_id)
        && let Some(cs) = world.clients.get(&client_id)
    {
        let Some(skills) = world
            .objects
            .get_component::<crate::model::components::skills::SkillBook>(&object_id)
        else {
            return;
        };
        cs.send(server_packets::acquire_skill_done());
        refresh_skill_list(world, object_id);
        cs.send(crate::network::enter_world::acquire_skill_list(
            v.p,
            skills,
            world
                .objects
                .get_component::<crate::model::components::skills::ReplacedSkills>(&object_id),
            &world.data,
            world.cfg.character.maximum_player_level,
        ));
        cs.send(crate::network::user_info::user_info(
            &v,
            &world.data,
            &world.cfg.character,
            crate::game_loop::character::player_info::calculate_relation(world, v.p),
        ));
        // Java `RequestAcquireSkill`: "If skill is expand type then sends
        // packet" — 1368-1372 are the `EnlargeSlot` passives (Expand Dwarven
        // Craft / Common Craft / Trade / Warehouse / Inventory). Each raises a
        // capacity the client caches from `ExStorageMaxCount`, so without this
        // resend the new slots only appear after a relog.
        if (1368..=1372).contains(&skill_id) {
            cs.send(crate::network::enter_world::ex_storage_max_count(
                v.p.race,
                v.p.is_gm(&world.data),
                &world.cfg.character,
                v.mods,
            ));
        }
    }
    // `player.updateShortCuts(_id, _level, 0)` — refresh SKILL slots holding
    // the upgraded skill.
    super::client::shortcuts::update_skill_shortcuts(world, object_id, skill_id, skill_level);
    // `giveSkill`'s last line: `restoreAutoShortcutVisual()`.
    crate::game_loop::automation::auto_shortcuts::restore_auto_shortcut_visual(world, object_id);
}

/// Java `SkillData.getSkill(id, level)` — a datapack skill, **cloned**.
///
/// The clone is not incidental. Every `apply_*` in the skill pipeline wants
/// `&mut World`, so a borrow of `world.data.skill_data` cannot survive the
/// call; sixty-odd lookup sites all cloned immediately, and each spelled the
/// four-segment path out by hand. This is that, said once.
///
/// Enchanted sub-levels go through `SkillData::get_enchanted` instead — they
/// are a different lookup, not a defaulted argument.
pub(crate) fn skill_by_id(world: &World, id: i32, level: i32) -> Option<model::skill::Skill> {
    world.data.skill_data.get(id, level).cloned()
}

/// The `NORMAL` item-skill list Java's `PetFood` handler runs.
pub(crate) fn item_skills(world: &World, item_id: i32) -> Vec<(i32, i32)> {
    world
        .data
        .item_data
        .get(item_id)
        .map(|t| t.item_skills.clone())
        .unwrap_or_default()
}

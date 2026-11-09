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
            &learn
                .required_items
                .iter()
                .filter_map(|group| group.first().copied())
                .collect::<Vec<_>>(),
            &removed,
        ),
    );
}

pub(crate) fn handle_request_acquire_skill(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(pkt) = cp::combat::RequestAcquireSkill::read(body) else {
        return;
    };
    let Some(object_id) = world.player_oid(client_id) else {
        return;
    };
    // `player.isCastingNow()`.
    if world
        .objects
        .has_component::<crate::model::components::combat::Casting>(&object_id)
    {
        send_sm_to_client(
            world,
            client_id,
            server_packets::sm_ids::THE_OPTION_IS_UNAVAILABLE_WHEN_USING_SKILLS,
            &[],
        );
        return;
    }
    // `player.isTransformed() || player.isMounted()`.
    if world
        .objects
        .get_component::<crate::model::Player>(&object_id)
        .is_some_and(|p| p.transform_id != 0 || p.is_mounted())
    {
        send_sm_to_client(
            world,
            client_id,
            server_packets::sm_ids::YOU_CANNOT_USE_THE_SKILL_ENHANCING_FUNCTION_IN_THIS_STATE,
            &[],
        );
        return;
    }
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
    // Of Java's other types only `FISHING` has a tree on this dist, and the
    // `Fisherman`'s `FishSkillList` that would offer it is on no page; the
    // rest (`TRANSFORM`, `TRANSFER`, `SUBCLASS`, `DUALCLASS`, `COLLECT`,
    // `ALCHEMY`, `REVELATION*`) find no tree entry and stop at
    // `getSkillLearn == null`.
    if pkt.acquire_type != cp::combat::RequestAcquireSkill::CLASS {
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
    let player_level = player.level;
    let player_sp = player.sp;
    let Some(learn) = world
        .data
        .skill_trees
        .skill_learn(player.class_id, original_id, pkt.skill_level)
        .cloned()
    else {
        return;
    };
    if check_player_skill(
        world,
        client_id,
        object_id,
        &learn,
        pkt.skill_id,
        player_level,
        player_sp,
    ) {
        give_skill(
            world,
            client_id,
            object_id,
            pkt.skill_id,
            skill_id,
            pkt.skill_level,
        );
    }
}

/// `RequestAcquireSkill.checkPlayerSkill`, in Java's order: the level hack
/// check, the dual-class level, SP, the Divine Inspiration waiver, the
/// prerequisite skills, then the item groups — all checked before any is
/// consumed — the `<removeSkill>` entries and the SP spend.
///
/// `showSkillList` after the SP and item refusals only redraws a
/// `Fisherman`'s fishing list (or the subclass/dual-class lists, which this
/// `CLASS` path never is); no Fisherman page offers skills on this dist, so
/// it sends nothing here.
fn check_player_skill(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    learn: &crate::data::skill_tree::SkillLearn,
    requested_id: i32,
    player_level: i32,
    player_sp: i64,
) -> bool {
    if learn.get_level > player_level {
        send_sm_to_client(
            world,
            client_id,
            server_packets::sm_ids::YOU_DO_NOT_MEET_THE_SKILL_LEVEL_REQUIREMENTS,
            &[],
        );
        super::moderation::punishment::handle_illegal_player_action(
            world,
            object_id,
            &format!(
                "Player {object_id}, level {player_level} is requesting skill Id: {requested_id} level {} without having minimum required level, {}!",
                learn.skill_level, learn.get_level
            ),
            crate::model::punishment::IllegalActionPunishment::None,
        );
        return false;
    }
    // `player.getDualClass()` is always null here (no dual class in the
    // port, and no Essence tree entry sets `getDualClassLevel`).
    if learn.get_dual_class_level > 0 {
        return false;
    }
    let refuse = |world: &World, message: i16| {
        send_to_client(
            world,
            client_id,
            server_packets::ex_acquire_skill_result(
                learn.skill_id,
                learn.skill_level,
                false,
                message,
            ),
        );
    };
    let level_up_sp = learn.level_up_sp;
    if level_up_sp > 0 && level_up_sp > player_sp {
        refuse(
            world,
            server_packets::sm_ids::YOU_DO_NOT_HAVE_ENOUGH_SP_TO_LEARN_THIS_SKILL,
        );
        return false;
    }
    // `if (!DIVINE_SP_BOOK_NEEDED && (_id == DIVINE_INSPIRATION)) return true;`
    // — above the SP deduction, so waiving the book also waives the SP cost.
    // Kept verbatim; `DivineInspirationSpBookNeeded = False` on this dist.
    if !world.cfg.character.divine_inspiration_sp_book_needed
        && requested_id == crate::data::skill_tree::DIVINE_INSPIRATION_SKILL_ID
    {
        return true;
    }
    for &(id, level) in &learn.pre_req_skills {
        let known = world
            .objects
            .get_component::<crate::model::components::skills::SkillBook>(&object_id)
            .and_then(|b| b.0.get(&id).copied())
            .unwrap_or(0);
        if known < level {
            // Java's message for every other prerequisite is the items one.
            refuse(
                world,
                if id == ONYX_BEAST_TRANSFORMATION {
                    server_packets::sm_ids::YOU_MUST_LEARN_THE_ONYX_BEAST_SKILL_BEFORE_YOU_CAN_LEARN_FURTHER_SKILLS
                } else {
                    server_packets::sm_ids::NOT_ENOUGH_ITEMS_TO_LEARN_THE_SKILL
                },
            );
            return false;
        }
    }
    if !learn.required_items.is_empty() {
        // Every group needs one alternative the bag covers…
        let covered = learn.required_items.iter().all(|group| {
            group
                .iter()
                .any(|&(id, count)| inventory::count_of(world, object_id, id) >= count)
        });
        if !covered {
            refuse(
                world,
                server_packets::sm_ids::NOT_ENOUGH_ITEMS_TO_LEARN_THE_SKILL,
            );
            return false;
        }
        // …and each group is paid with the first alternative that is held and
        // destroyed (`destroyItemByItemId(FEE, …, sendMessage = true)`).
        for group in &learn.required_items {
            let paid = group.iter().any(|&(id, count)| {
                inventory::count_of(world, object_id, id) >= count
                    && inventory::destroy_item_by_item_id(
                        world, client_id, object_id, id, count, true,
                    )
            });
            if !paid && let Some(&(id, _)) = group.last() {
                super::moderation::punishment::handle_illegal_player_action(
                    world,
                    object_id,
                    &format!(
                        "Somehow Player {object_id}, level {player_level} lose required item Id: {id} to learn skill while learning skill Id: {requested_id} level {}!",
                        learn.skill_level
                    ),
                    crate::model::punishment::IllegalActionPunishment::None,
                );
            }
        }
    }
    for &(remove_id, _) in &learn.remove_skills {
        super::items::item_skills::remove_skill(world, object_id, remove_id, true, false);
    }
    if level_up_sp > 0 {
        if let Some(player) = world
            .objects
            .get_component_mut::<crate::model::Player>(&object_id)
        {
            player.sp -= level_up_sp;
        }
        // `UserInfo` with `CURRENT_HPMPCP_EXP_SP`; the port's `UserInfo` is
        // always the full one.
        if let Some(v) = crate::model::PlayerView::of_world(world, object_id) {
            let pkt = crate::network::user_info::user_info(
                &v,
                &world.data,
                &world.cfg.character,
                crate::game_loop::character::player_info::calculate_relation(world, v.p),
            );
            send_to_client(world, client_id, pkt);
        }
    }
    true
}

/// `CommonSkill.ONYX_BEAST_TRANSFORMATION` (617).
const ONYX_BEAST_TRANSFORMATION: i32 = 617;

/// `RequestAcquireSkill.giveSkill(player, trainer, skill)` — stored.
///
/// Java debounces `sendItemList` and `sendSkillList` (300 ms); here they go
/// out at once. No script on this dist listens for `ON_PLAYER_SKILL_LEARN`.
fn give_skill(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    requested_id: i32,
    skill_id: i32,
    skill_level: i32,
) {
    if let Some(book) = world
        .objects
        .get_component_mut::<crate::model::components::skills::SkillBook>(&object_id)
    {
        // Memory-first: the learned skill (and the SP spend) live in memory
        // and persist on the next flush.
        book.0.insert(skill_id, skill_level);
    }
    // A newly learned passive must contribute its `StatModifier` at once.
    super::stats::passive_skills::recompute_conditioned_passives(world, object_id);
    inventory::send_inventory_item_list(world, object_id);
    // `player.updateShortcuts(_id, level, subLevel)` then `ShortcutInit`.
    super::client::shortcuts::update_skill_shortcuts(world, object_id, skill_id, skill_level);
    if let Some(pkt) = super::client::shortcuts::init_packet(world, object_id) {
        send_to_client(world, client_id, pkt);
    }
    send_to_client(
        world,
        client_id,
        crate::network::enter_world::ex_basic_action_list(&world.data),
    );
    send_to_client(
        world,
        client_id,
        server_packets::ex_acquire_skill_result(
            skill_id,
            skill_level,
            true,
            server_packets::sm_ids::YOU_HAVE_LEARNED_THE_SKILL_S1,
        ),
    );
    // `sendSkillList(skill.getId())`: `SkillList` with the last learned id,
    // `AcquireSkillList`, `restoreAutoShortcutVisual`.
    if let Some(pkt) = crate::game_loop::helpers::skill_list_packet(world, object_id, skill_id) {
        send_to_client(world, client_id, pkt);
    }
    if let Some(v) = crate::model::PlayerView::of_world(world, object_id)
        && let Some(skills) = world
            .objects
            .get_component::<crate::model::components::skills::SkillBook>(&object_id)
    {
        let pkt = crate::network::enter_world::acquire_skill_list(
            v.p,
            skills,
            world
                .objects
                .get_component::<crate::model::components::skills::ReplacedSkills>(&object_id),
            &world.data,
            world.cfg.character.maximum_player_level,
        );
        send_to_client(world, client_id, pkt);
    }
    crate::game_loop::automation::auto_shortcuts::restore_auto_shortcut_visual(world, object_id);
    // "If skill is expand type then sends packet" — 1368-1372 are the
    // `EnlargeSlot` passives; the client caches the capacities from
    // `ExStorageMaxCount`.
    if (1368..=1372).contains(&requested_id)
        && let Some(v) = crate::model::PlayerView::of_world(world, object_id)
    {
        let pkt = crate::network::enter_world::ex_storage_max_count(
            v.p.race,
            v.p.is_gm(&world.data),
            &world.cfg.character,
            v.mods,
        );
        send_to_client(world, client_id, pkt);
    }
    // `giveSkill`'s last line.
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

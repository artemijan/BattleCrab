//! Skill learning: `RequestAcquireSkill` and `RequestAcquireSkillInfo` for
//! every `AcquireSkillType` (the clan's PLEDGE info lives with the clan
//! handlers), and the learnable-skill windows the trainers open.
//!
//! F93: Java's REVELATION_DUALCLASS learn refuses only a subclass that is not
//! the dual class, so a player on the base class can learn the dual class's
//! revelation skills (into the base class's book and the dual-class
//! variables); the info request and the Monk of Chaos both require the dual
//! class. The port requires the dual class to be active.

use rustc_hash::FxHashMap;

use crate::data::skill_tree::{AcquireSkillType, SkillLearn};
use crate::game_loop::character::{certification, inventory, subclass};
use crate::game_loop::helpers::{send_sm_to_player, send_to_player};
use crate::model::components::player::LastFolkNpc;
use crate::model::components::skills::SkillBook;
use crate::model::punishment::IllegalActionPunishment;
use crate::network::client_packets as cp;
use crate::network::server_packets::{self, SmParam, sm_ids};
use crate::world::World;

/// `PlayerVariables.REVELATION_SKILL_1/2_MAIN_CLASS`.
pub(crate) const REVELATION_VARS: [&str; 2] = ["RevelationSkill1", "RevelationSkill2"];
/// `PlayerVariables.REVELATION_SKILL_1/2_DUAL_CLASS`.
pub(crate) const DUAL_REVELATION_VARS: [&str; 2] = [
    subclass::REVELATION_SKILL_1_DUAL_CLASS,
    subclass::REVELATION_SKILL_2_DUAL_CLASS,
];

/// `canTransform`'s quest.
const MORE_THAN_MEETS_THE_EYE: &str = "Q00136_MoreThanMeetsTheEye";
/// `CommonSkill.ONYX_BEAST_TRANSFORMATION`.
const ONYX_BEAST_TRANSFORMATION: i32 = 617;
const ERTHEIA: i32 = 6;
/// Revelation skills need an awakened class of this level.
const REVELATION_MIN_LEVEL: i32 = 85;

pub(super) fn known(world: &World, oid: i32) -> FxHashMap<i32, i32> {
    world
        .objects
        .get_component::<SkillBook>(&oid)
        .map(|b| b.0.clone())
        .unwrap_or_default()
}

fn player(world: &World, oid: i32) -> Option<&crate::model::Player> {
    world.objects.get_component::<crate::model::Player>(&oid)
}

fn sm(world: &World, oid: i32, id: i16) {
    send_sm_to_player(world, oid, id, &[]);
}

fn in_category(world: &World, oid: i32, category: &str) -> bool {
    player(world, oid).is_some_and(|p| world.data.categories.contains(category, p.class_id))
}

/// `new ExAcquirableSkillListByClass(skills, type)`.
pub(crate) fn send_list(world: &World, oid: i32, kind: AcquireSkillType, skills: &[&SkillLearn]) {
    let rows: Vec<(i32, i32, i32, i64, u8)> = skills
        .iter()
        .map(|s| {
            (
                s.skill_id,
                s.skill_level,
                s.get_level,
                s.level_up_sp,
                s.required_items.len() as u8,
            )
        })
        .collect();
    send_to_player(
        world,
        oid,
        server_packets::ex_acquirable_skill_list_by_class(kind.id() as i16, &rows),
    );
}

/// The list, or `THERE_ARE_NO_OTHER_SKILLS_TO_LEARN`.
fn send_list_or_none(world: &World, oid: i32, kind: AcquireSkillType, skills: &[&SkillLearn]) {
    if skills.is_empty() {
        sm(world, oid, sm_ids::THERE_ARE_NO_OTHER_SKILLS_TO_LEARN);
    } else {
        send_list(world, oid, kind, skills);
    }
}

/// The list, or "come back at level N" when a later entry exists, or "no
/// other skills".
fn send_list_or_come_back(
    world: &World,
    oid: i32,
    kind: AcquireSkillType,
    skills: &[&SkillLearn],
    min_level: i32,
) {
    if !skills.is_empty() {
        send_list(world, oid, kind, skills);
    } else if min_level > 0 {
        send_sm_to_player(
            world,
            oid,
            sm_ids::YOU_DO_NOT_HAVE_ANY_FURTHER_SKILLS_TO_LEARN_COME_BACK_WHEN_YOU_HAVE_REACHED_LEVEL_S1,
            &[SmParam::Int(min_level)],
        );
    } else {
        sm(world, oid, sm_ids::THERE_ARE_NO_OTHER_SKILLS_TO_LEARN);
    }
}

/// `RequestAcquireSkill.showSubSkillList`.
pub(crate) fn show_sub_skill_list(world: &World, oid: i32) {
    let known = known(world, oid);
    let skills = world.data.skill_trees.available_sub_class(&known);
    send_list_or_none(world, oid, AcquireSkillType::Subclass, &skills);
}

/// `RequestAcquireSkill.showDualSkillList`.
pub(crate) fn show_dual_skill_list(world: &World, oid: i32) {
    let known = known(world, oid);
    let skills = world.data.skill_trees.available_dual_class(&known);
    send_list_or_none(world, oid, AcquireSkillType::Dualclass, &skills);
}

/// `Fisherman.showFishSkillList`.
pub(crate) fn show_fish_skill_list(world: &World, oid: i32) {
    let Some(p) = player(world, oid) else {
        return;
    };
    let known = known(world, oid);
    let trees = &world.data.skill_trees;
    let skills = trees.available_fishing(&known, p.level, p.race);
    let min = trees.min_level_for_new(true, p.level);
    send_list_or_come_back(world, oid, AcquireSkillType::Fishing, &skills, min);
}

/// `AvantGarde.showTransformSkillList`.
pub(crate) fn show_transform_skill_list(world: &World, oid: i32) {
    let Some(p) = player(world, oid) else {
        return;
    };
    let known = known(world, oid);
    let trees = &world.data.skill_trees;
    let skills = trees.available_transform(&known, p.level, p.race);
    let min = trees.min_level_for_new(false, p.level);
    send_list_or_come_back(world, oid, AcquireSkillType::Transform, &skills, min);
}

/// The Monk of Chaos's revelation list for the base or dual class.
pub(crate) fn show_revelation_skill_list(world: &World, oid: i32, dual: bool) {
    let known = known(world, oid);
    let skills = world.data.skill_trees.available_revelation(&known, dual);
    let kind = if dual {
        AcquireSkillType::RevelationDualclass
    } else {
        AcquireSkillType::Revelation
    };
    send_list_or_none(world, oid, kind, &skills);
}

/// The alchemists' list (`getAvailableAlchemySkills`).
pub(crate) fn show_alchemy_skill_list(world: &World, oid: i32) {
    let level = player(world, oid).map_or(0, |p| p.level);
    let known = known(world, oid);
    let skills = world.data.skill_trees.available_alchemy(&known, level);
    send_list_or_none(world, oid, AcquireSkillType::Alchemy, &skills);
}

/// The healers' transfer list (`getAvailableTransferSkills`).
pub(crate) fn show_transfer_skill_list(world: &World, oid: i32) {
    let class_id = player(world, oid).map_or(-1, |p| p.class_id);
    let known = known(world, oid);
    let skills = world.data.skill_trees.available_transfer(&known, class_id);
    send_list_or_none(world, oid, AcquireSkillType::Transfer, &skills);
}

/// `Folk.showSkillList`: Tolonis (32611) teaches the collect tree, everyone
/// else the class tree (no learned-by-FS, no autoGet entries).
pub(crate) fn show_skill_list(world: &World, oid: i32, npc_oid: i32) {
    const TOLONIS: i32 = 32611;
    let Some(p) = player(world, oid) else {
        return;
    };
    let npc_id = world
        .objects
        .get_component::<crate::model::npc::Npc>(&npc_oid)
        .map_or(0, |n| n.npc_id);
    let known = known(world, oid);
    let trees = &world.data.skill_trees;
    if npc_id == TOLONIS {
        let skills = trees.available_collect(&known);
        let min = trees
            .all_collect()
            .iter()
            .map(|s| s.get_level)
            .filter(|&l| l > p.level)
            .min()
            .unwrap_or(0);
        send_list_or_come_back(world, oid, AcquireSkillType::Collect, &skills, min);
        return;
    }
    let learner = crate::data::skill_tree::Learner {
        class_id: p.class_id,
        level: p.level,
        known: &known,
        awakened: world
            .data
            .categories
            .contains("SIXTH_CLASS_GROUP", p.class_id)
            && (p.race != ERTHEIA || p.is_dual_class_active()),
    };
    let mut skills = trees.available_skills(&learner, |id| world.data.skill_data.max_level(id));
    // `hasReplacedSkill`: an original a `ReplaceSkillBySkill` swapped out is
    // not offered again.
    if let Some(r) = world
        .objects
        .get_component::<crate::model::components::skills::ReplacedSkills>(&oid)
    {
        skills.retain(|s| !r.replaced.contains_key(&s.skill_id));
    }
    if !skills.is_empty() {
        send_list(world, oid, AcquireSkillType::Class, &skills);
        return;
    }
    let min = trees.min_class_level_for_new(p.class_id, p.level);
    if min > 0 {
        send_sm_to_player(
            world,
            oid,
            sm_ids::YOU_DO_NOT_HAVE_ANY_FURTHER_SKILLS_TO_LEARN_COME_BACK_WHEN_YOU_HAVE_REACHED_LEVEL_S1,
            &[SmParam::Int(min)],
        );
    } else if crate::model::class_names::class_level(p.class_id) == 1 {
        send_sm_to_player(
            world,
            oid,
            sm_ids::THERE_ARE_NO_OTHER_SKILLS_TO_LEARN_PLEASE_COME_BACK_AFTER_S1ND_CLASS_CHANGE,
            &[SmParam::Int(2)],
        );
    } else {
        sm(world, oid, sm_ids::THERE_ARE_NO_OTHER_SKILLS_TO_LEARN);
    }
}

/// `RequestAcquireSkill.canTransform`.
pub(crate) fn can_transform(world: &World, oid: i32) -> bool {
    world.cfg.character.allow_transform_without_quest
        || world
            .objects
            .get_component::<crate::model::components::social::Quests>(&oid)
            .and_then(|q| q.0.get(MORE_THAN_MEETS_THE_EYE))
            .is_some_and(|qs| qs.state == crate::model::quest::state::COMPLETED)
}

/// The trainer gate every type but CLASS runs: the last folk NPC, in reach
/// (a GM reaches any). Returns the trainer.
fn trainer(world: &World, oid: i32) -> Option<i32> {
    let &LastFolkNpc(npc) = world.objects.get_component::<LastFolkNpc>(&oid)?;
    let gm = player(world, oid).is_some_and(|p| p.is_gm(&world.data));
    (world.objects.has_component::<crate::model::npc::Npc>(&npc)
        && (crate::game_loop::combat::target::can_interact(world, oid, npc) || gm))
        .then_some(npc)
}

fn is_fisherman(world: &World, npc: Option<i32>) -> bool {
    npc.and_then(|n| crate::game_loop::npc::npc_template(world, n))
        .is_some_and(|t| t.type_name == "Fisherman")
}

/// The learn request as read, with the trainer it went through.
struct Learn {
    client_id: u32,
    oid: i32,
    kind: AcquireSkillType,
    id: i32,
    level: i32,
    trainer: Option<i32>,
}

impl Learn {
    /// `showSkillList(trainer, player)` after a failed check or a learn.
    fn show_skill_list(&self, world: &World) {
        match self.kind {
            AcquireSkillType::Subclass => show_sub_skill_list(world, self.oid),
            AcquireSkillType::Dualclass => show_dual_skill_list(world, self.oid),
            _ if is_fisherman(world, self.trainer) => show_fish_skill_list(world, self.oid),
            _ => {}
        }
    }

    fn illegal(&self, world: &mut World, what: &str) {
        crate::game_loop::moderation::punishment::handle_illegal_player_action(
            world,
            self.oid,
            &format!(
                "Player {} is requesting skill Id: {} level {} {what}",
                self.oid, self.id, self.level
            ),
            IllegalActionPunishment::None,
        );
    }

    /// `checkPlayerSkill`: level, dual-class level, SP, prerequisites and
    /// items; consumes the items, drops the `<removeSkill>`s and spends the
    /// SP.
    fn check(&self, world: &mut World, s: &SkillLearn) -> bool {
        let oid = self.oid;
        let Some(p) = player(world, oid) else {
            return false;
        };
        if s.get_level > p.level {
            sm(
                world,
                oid,
                sm_ids::YOU_DO_NOT_MEET_THE_SKILL_LEVEL_REQUIREMENTS,
            );
            let msg = format!("without having minimum required level, {}!", s.get_level);
            self.illegal(world, &msg);
            return false;
        }
        if s.get_dual_class_level > 0
            && p.dual_class().is_none_or(|d| {
                let level = if p.is_dual_class_active() {
                    p.level
                } else {
                    d.level
                };
                level < s.get_dual_class_level
            })
        {
            return false;
        }
        let sp = s.level_up_sp;
        if sp > 0 && sp > p.sp {
            sm(
                world,
                oid,
                sm_ids::YOU_DO_NOT_HAVE_ENOUGH_SP_TO_LEARN_THIS_SKILL,
            );
            self.show_skill_list(world);
            return false;
        }
        // `!DIVINE_SP_BOOK_NEEDED && DIVINE_INSPIRATION`: true before the SP
        // is spent, so waiving the book waives the SP too.
        if !world.cfg.character.divine_inspiration_sp_book_needed
            && self.id == crate::data::skill_tree::DIVINE_INSPIRATION_SKILL_ID
        {
            return true;
        }
        let book = known(world, oid);
        for &(req_id, req_level) in &s.pre_req_skills {
            if book.get(&req_id).copied().unwrap_or(0) < req_level {
                sm(
                    world,
                    oid,
                    if req_id == ONYX_BEAST_TRANSFORMATION {
                        sm_ids::YOU_MUST_LEARN_THE_ONYX_BEAST_SKILL_BEFORE_YOU_CAN_LEARN_FURTHER_SKILLS
                    } else {
                        sm_ids::YOU_DO_NOT_HAVE_THE_NECESSARY_MATERIALS_OR_PREREQUISITES_TO_LEARN_THIS_SKILL
                    },
                );
                return false;
            }
        }
        if !s.required_items.is_empty() {
            let short = world
                .objects
                .get_component::<crate::model::inventory::Inventory>(&oid)
                .is_none_or(|inv| {
                    s.required_items
                        .iter()
                        .any(|&(item, count)| inv.count_of(item) < count)
                });
            if short {
                sm(
                    world,
                    oid,
                    sm_ids::YOU_DO_NOT_HAVE_THE_NECESSARY_MATERIALS_OR_PREREQUISITES_TO_LEARN_THIS_SKILL,
                );
                self.show_skill_list(world);
                return false;
            }
            for &(item, count) in &s.required_items {
                if inventory::take_items(world, self.client_id, oid, item, count) {
                    inventory::send_disappeared(world, self.client_id, item, count);
                }
            }
        }
        // `player.removeSkill(skillToRemove, true)` for each one known: out of
        // the book, its effects stopped, its shortcuts gone.
        for &(id, _) in &s.remove_skills {
            if !known(world, oid).contains_key(&id) {
                continue;
            }
            super::remove_player_skill(world, oid, id);
            crate::game_loop::client::shortcuts::remove_skill_shortcuts(world, oid, id);
        }
        if sp > 0 {
            if let Some(p) = world
                .objects
                .get_component_mut::<crate::model::Player>(&oid)
            {
                p.sp -= sp;
            }
            crate::game_loop::character::player_info::send_user_info(world, oid);
        }
        true
    }

    /// `giveSkill(player, trainer, skill, store)`.
    fn give(&self, world: &mut World, store: bool) {
        let (oid, id, level) = (self.oid, self.id, self.level);
        send_sm_to_player(
            world,
            oid,
            sm_ids::YOU_HAVE_EARNED_S1_2,
            &[SmParam::SkillName {
                id,
                level,
                sub_level: 0,
            }],
        );
        if let Some(book) = world.objects.get_component_mut::<SkillBook>(&oid) {
            book.0.insert(id, level);
        }
        if store {
            subclass::note_learned_skill(world, oid, id, level);
        }
        crate::game_loop::stats::passive_skills::recompute_conditioned_passives(world, oid);
        inventory::send_inventory_item_list(world, oid);
        // Java passes sub-level 0 here though the skill keeps its enchant;
        // the slot keeps the enchant the skill has.
        let sub_level = world
            .objects
            .get_component::<crate::model::components::skills::SkillEnchants>(&oid)
            .and_then(|e| e.0.get(&id).copied())
            .unwrap_or(0);
        crate::game_loop::client::shortcuts::update_skill_shortcuts(
            world, oid, id, level, sub_level,
        );
        crate::game_loop::client::shortcuts::send_shortcut_init(world, oid);
        send_to_player(
            world,
            oid,
            crate::network::enter_world::ex_basic_action_list(&world.data),
        );
        // `sendSkillList(id)`: the skill list with the learned id as its
        // closing int (`lastLearnedSkillId`), then `AcquireSkillList`.
        if let Some(mut packet) = crate::game_loop::helpers::skill_list_packet(world, oid) {
            let tail = packet.len() - 4;
            packet[tail..].copy_from_slice(&id.to_le_bytes());
            send_to_player(world, oid, packet);
        }
        subclass::send_acquire_skill_list(world, oid);
        self.show_skill_list(world);
        // Expand Dwarven Craft / Common Craft / Trade / Warehouse / Inventory
        // raise a capacity the client caches.
        if (1368..=1372).contains(&id)
            && let Some(v) = crate::game_loop::character::player_info::player_view(world, oid)
        {
            let packet = crate::network::enter_world::ex_storage_max_count(
                v.p.race,
                v.p.is_gm(&world.data),
                &world.cfg.character,
                v.mods,
            );
            send_to_player(world, oid, packet);
        }
        // AvantGarde's `onAcquireSkill`: the transform list again.
        const AVANT_GARDE: i32 = 32323;
        if self.kind == AcquireSkillType::Transform
            && self
                .trainer
                .and_then(|n| world.objects.get_component::<crate::model::npc::Npc>(&n))
                .is_some_and(|n| n.npc_id == AVANT_GARDE)
        {
            show_transform_skill_list(world, oid);
        }
    }

    /// The REVELATION / REVELATION_DUALCLASS learn after its class gate.
    fn revelation(&self, world: &mut World, s: &SkillLearn, dual: bool) {
        let oid = self.oid;
        let awakened = player(world, oid).is_some_and(|p| p.level >= REVELATION_MIN_LEVEL)
            && in_category(world, oid, "SIXTH_CLASS_GROUP");
        if !awakened {
            sm(
                world,
                oid,
                sm_ids::YOU_DO_NOT_HAVE_THE_NECESSARY_MATERIALS_OR_PREREQUISITES_TO_LEARN_THIS_SKILL,
            );
            self.illegal(world, "while not being level 85 or awaken!");
            return;
        }
        let vars = if dual {
            DUAL_REVELATION_VARS
        } else {
            REVELATION_VARS
        };
        let count = vars
            .iter()
            .filter(|v| crate::game_loop::helpers::player_var_int(world, oid, v, 0) > 0)
            .count();
        if count >= 2 {
            sm(
                world,
                oid,
                sm_ids::YOU_DO_NOT_HAVE_THE_NECESSARY_MATERIALS_OR_PREREQUISITES_TO_LEARN_THIS_SKILL,
            );
            self.illegal(world, "while having already learned 2 skills!");
            return;
        }
        if self.check(world, s) {
            crate::game_loop::helpers::set_player_var_int(world, oid, vars[count], self.id);
            self.give(world, true);
            // `recalculateStats` + `broadcastUserInfo`, 100 ms later in Java.
            crate::game_loop::character::player_info::broadcast_user_info(world, oid);
        }
        show_revelation_skill_list(world, oid, dual);
    }

    /// SUBCLASS / DUALCLASS: on the base class only; the skill goes on its
    /// list and is not stored.
    fn certification(&self, world: &mut World, s: &SkillLearn, var: &str, prev: i32) {
        if self.check(world, s) {
            certification::record(world, self.oid, var, self.id, prev, self.level);
            self.give(world, false);
        }
    }
}

/// Port of `clientpackets/RequestAcquireSkill.runImpl`.
pub(crate) fn handle_request_acquire_skill(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(pkt) = cp::combat::RequestAcquireSkill::read(body) else {
        return;
    };
    let Some(oid) = world.player_oid(client_id) else {
        return;
    };
    if world
        .objects
        .has_component::<crate::model::components::combat::Casting>(&oid)
    {
        sm(
            world,
            oid,
            sm_ids::CANNOT_USE_THIS_FUNCTION_WHILE_CASTING_A_SKILL,
        );
        return;
    }
    if player(world, oid).is_some_and(|p| p.transform_id != 0 || p.is_mounted()) {
        sm(
            world,
            oid,
            sm_ids::YOU_CANNOT_USE_THE_SKILL_ENHANCING_FUNCTION_IN_THIS_STATE_YOU_CAN_ENHANCE_SKILLS_WHEN_NOT_IN_BATTLE_AND_CANNOT_USE_THE_FUNCTION_WHILE_TRANSFORMED_IN_BATTLE_ON_A_MOUNT_OR_WHILE_THE_SKILL_IS_ON_COOLDOWN,
        );
        return;
    }
    // A malformed request is a packet-manipulation signature and punishes.
    if pkt.skill_level < 1 || pkt.skill_level > 1000 || pkt.skill_id < 1 {
        crate::game_loop::moderation::punishment::illegal_action(
            world,
            oid,
            "Wrong Packet Data in Aquired Skill",
        );
        return;
    }
    // Java reads an unknown type as null and fails in the switch below.
    let Some(kind) = AcquireSkillType::from_id(pkt.acquire_type) else {
        return;
    };
    let trainer = trainer(world, oid);
    if kind != AcquireSkillType::Class && trainer.is_none() {
        return;
    }
    // `getSkill(id, level, existingSubLevel)`: an enchanted skill learns its
    // next level only where that level has the same enchant.
    let sub_level = world
        .objects
        .get_component::<crate::model::components::skills::SkillEnchants>(&oid)
        .and_then(|e| e.0.get(&pkt.skill_id).copied())
        .unwrap_or(0);
    if world
        .data
        .skill_data
        .get_enchanted(pkt.skill_id, pkt.skill_level, sub_level)
        .is_none()
    {
        return;
    }
    let learn = Learn {
        client_id,
        oid,
        kind,
        id: pkt.skill_id,
        level: pkt.skill_level,
        trainer,
    };
    // Learned in order, but for TRANSFER and SUBPLEDGE: the same level is a
    // silent refusal; a skipped level warns and is recorded.
    let prev = known(world, oid).get(&pkt.skill_id).copied().unwrap_or(0);
    if kind != AcquireSkillType::Transfer && kind != AcquireSkillType::Subpledge {
        if prev == pkt.skill_level {
            return;
        }
        if prev != pkt.skill_level - 1 {
            sm(
                world,
                oid,
                sm_ids::THE_PREVIOUS_LEVEL_SKILL_HAS_NOT_BEEN_LEARNED,
            );
            learn.illegal(world, "without knowing it's previous level!");
            return;
        }
    }
    let class_id = player(world, oid).map_or(-1, |p| p.class_id);
    let Some(s) = world
        .data
        .skill_trees
        .typed_skill_learn(kind, class_id, pkt.skill_id, pkt.skill_level)
        .cloned()
    else {
        return;
    };
    let (sub_active, dual_active, race) = player(world, oid).map_or((false, false, -1), |p| {
        (p.is_subclass_active(), p.is_dual_class_active(), p.race)
    });
    match kind {
        AcquireSkillType::Class | AcquireSkillType::Fishing | AcquireSkillType::Collect => {
            if learn.check(world, &s) {
                learn.give(world, true);
            }
        }
        AcquireSkillType::Transform => {
            if !can_transform(world, oid) {
                sm(
                    world,
                    oid,
                    sm_ids::YOU_HAVE_NOT_COMPLETED_THE_NECESSARY_QUEST_FOR_SKILL_ACQUISITION,
                );
                learn.illegal(world, "without required quests!");
                return;
            }
            if learn.check(world, &s) {
                learn.give(world, true);
            }
        }
        AcquireSkillType::Transfer => {
            if learn.check(world, &s) {
                learn.give(world, true);
            }
            show_transfer_skill_list(world, oid);
        }
        AcquireSkillType::Subclass | AcquireSkillType::Dualclass => {
            if sub_active {
                sm(
                    world,
                    oid,
                    sm_ids::THIS_SKILL_CANNOT_BE_LEARNED_WHILE_IN_THE_SUBCLASS_STATE_PLEASE_TRY_AGAIN_AFTER_CHANGING_TO_THE_MAIN_CLASS,
                );
                learn.illegal(world, "while Sub-Class is active!");
                return;
            }
            let var = if kind == AcquireSkillType::Subclass {
                certification::SUB_SKILL_LIST
            } else {
                certification::DUAL_SKILL_LIST
            };
            learn.certification(world, &s, var, prev);
        }
        AcquireSkillType::Alchemy => {
            if race != ERTHEIA {
                return;
            }
            if learn.check(world, &s) {
                learn.give(world, true);
                send_to_player(world, oid, server_packets::acquire_skill_done());
                send_alchemy_skill_list(world, oid);
                show_alchemy_skill_list(world, oid);
            }
        }
        AcquireSkillType::Revelation | AcquireSkillType::RevelationDualclass => {
            let dual = kind == AcquireSkillType::RevelationDualclass;
            // F93: the dual list needs the dual class; the base list the base.
            let wrong_class = if dual { !dual_active } else { sub_active };
            if wrong_class {
                sm(
                    world,
                    oid,
                    sm_ids::THIS_SKILL_CANNOT_BE_LEARNED_WHILE_IN_THE_SUBCLASS_STATE_PLEASE_TRY_AGAIN_AFTER_CHANGING_TO_THE_MAIN_CLASS,
                );
                learn.illegal(world, "while Sub-Class is active!");
                return;
            }
            learn.revelation(world, &s, dual);
        }
        // Squad skills: no squad on this server reaches them. Java's switch
        // has no PLEDGE arm (clan skills come from `RequestExPledgeMasterySet`)
        // and no DUMMY arm: both fall to its warning default.
        AcquireSkillType::Subpledge | AcquireSkillType::Pledge | AcquireSkillType::Dummy => {}
    }
}

/// `new ExAlchemySkillList(player)`.
pub(crate) fn send_alchemy_skill_list(world: &World, oid: i32) {
    let skills: Vec<(i32, i32)> = known(world, oid)
        .into_iter()
        .filter(|&(id, level)| world.data.skill_trees.is_alchemy_skill(id, level))
        .collect();
    send_to_player(world, oid, server_packets::ex_alchemy_skill_list(&skills));
}

/// Port of `clientpackets/RequestAcquireSkillInfo.runImpl`.
pub(crate) fn handle_request_acquire_skill_info(
    world: &World,
    client_id: u32,
    id: i32,
    level: i32,
    type_id: i32,
) {
    if id <= 0 || level <= 0 {
        return;
    }
    let Some(oid) = world.player_oid(client_id) else {
        return;
    };
    let Some(kind) = AcquireSkillType::from_id(type_id) else {
        return;
    };
    if kind != AcquireSkillType::Class && trainer(world, oid).is_none() {
        return;
    }
    if world.data.skill_data.get(id, level).is_none() {
        return;
    }
    if kind == AcquireSkillType::Pledge {
        crate::game_loop::clans::handle_request_pledge_skill_info(world, client_id, id, level);
        return;
    }
    let Some(p) = player(world, oid) else {
        return;
    };
    let Some(s) = world
        .data
        .skill_trees
        .typed_skill_learn(kind, p.class_id, id, level)
    else {
        return;
    };
    let info = |s: &SkillLearn| {
        // `AcquireSkillInfo` drops Divine Inspiration's books when they are
        // waived.
        let items: Vec<(i32, i64)> = if !world.cfg.character.divine_inspiration_sp_book_needed
            && s.skill_id == crate::data::skill_tree::DIVINE_INSPIRATION_SKILL_ID
        {
            Vec::new()
        } else {
            s.required_items.clone()
        };
        server_packets::acquire_skill_info(
            s.skill_id,
            s.skill_level,
            s.level_up_sp,
            kind.id(),
            &items,
        )
    };
    let packet = match kind {
        AcquireSkillType::Transform
        | AcquireSkillType::Fishing
        | AcquireSkillType::Subclass
        | AcquireSkillType::Collect
        | AcquireSkillType::Transfer
        | AcquireSkillType::Dualclass => info(s),
        AcquireSkillType::Class => {
            let book = known(world, oid);
            let removed: Vec<(i32, i32)> = s
                .remove_skills
                .iter()
                .filter_map(|&(id, _)| book.get(&id).map(|&l| (id, l)))
                .collect();
            server_packets::ex_acquire_skill_info(
                s.skill_id,
                s.skill_level,
                s.level_up_sp,
                s.get_level,
                s.get_dual_class_level,
                &s.required_items,
                &removed,
            )
        }
        AcquireSkillType::Alchemy if p.race == ERTHEIA => info(s),
        AcquireSkillType::Revelation
            if p.level >= REVELATION_MIN_LEVEL
                && world
                    .data
                    .categories
                    .contains("SIXTH_CLASS_GROUP", p.class_id) =>
        {
            info(s)
        }
        AcquireSkillType::RevelationDualclass
            if p.is_subclass_active() && p.is_dual_class_active() =>
        {
            info(s)
        }
        // SUBPLEDGE: no squad on this server reaches the tree.
        _ => return,
    };
    send_to_player(world, oid, packet);
}

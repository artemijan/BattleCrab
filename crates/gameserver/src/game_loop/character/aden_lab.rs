//! The Aden laboratory: Java `AdenLaboratoryManager` and
//! `clientpackets/adenlab`. Each boss is a run of pages played in order:
//! normal pages flip cards until one succeeds, special pages draw a stage
//! level per option and confirm the draw, and the incredible page
//! ("transcendent") is enchanted level by level. Every page gives skills,
//! unstored, and the special and incredible pages combat power.
//!
//! The progress is per character, in `aden_laboratory`, stored with every
//! save (Java's `autoSave` and `deleteMe`) and restored at enter world.
//!
//! Java's `AdenLabRequest` is added and removed within each request, so it
//! never blocks another; the port has none.
//!
//! Java quirks kept:
//! - The login gives the normal skills up to the page being played, that
//!   page's included, so a new character holds the first page's skill.
//! - The fee item of an index the list lacks, or that the player does not
//!   hold, is not charged: the normal game plays for adena alone.
//! - A normal success on an earlier page gives its skill again and resets
//!   the card count, without moving the page.
//! - The combat power counts each special page's first confirmed option
//!   only, and is not sent; the next `ExItemScore` carries it.
//! - Confirming a special page charges and moves the page on even with
//!   nothing drawn.
//! - The incredible page is page 25, option 1, whatever the data says, and
//!   its level has no cap: past the last stage the chance is 0.
//! - Each stored row carries every boss's option strings.
//!
//! Not kept:
//! - A disconnect before enter world stores nothing, where Java's `deleteMe`
//!   would store the unrestored defaults over the rows.
//! - The character delete leaves the rows, as it leaves every other
//!   character table.

use commons::network::PacketReader;

use crate::data::aden_lab_data::{AdenLabGameType, AdenLabPage};
use crate::data::item_data::ADENA_ID;
use crate::db::AdenLabRow;
use crate::game_loop::character::inventory;
use crate::game_loop::helpers::{send_sm_bare_to_client, send_to_client};
use crate::model::components::player::{AdenLab, AdenLabOptions};
use crate::model::components::skills::{OptionSkills, SkillBook};
use crate::model::components::stats::CombatPower;
use crate::network::server_packets::{self as sp, sm_ids};
use crate::world::World;

/// The page the transcendent enchant plays, whatever the data says.
const TRANSCENDENT_PAGE: i32 = 25;

/// `_adenLabBonusChance`, which nothing sets.
const BONUS_CHANCE: f32 = 1.0;

/// Java's `(byte)` casts of the client's ids.
fn byte(value: i32) -> i32 {
    value as i8 as i32
}

fn lab(world: &World, oid: i32) -> Option<&AdenLab> {
    world.objects.get_component::<AdenLab>(&oid)
}

fn lab_mut(world: &mut World, oid: i32) -> Option<&mut AdenLab> {
    world.objects.get_component_mut::<AdenLab>(&oid)
}

/// `getAdenLabCurrentlyUnlockedPage`: 1 when unset.
fn unlocked_page(lab: &AdenLab, boss_id: i32) -> i32 {
    lab.unlocked_page.get(&boss_id).copied().unwrap_or(1)
}

/// `getAdenLabCurrentTranscendLevel`.
fn transcend_level(lab: &AdenLab, boss_id: i32) -> i32 {
    lab.transcend_level.get(&boss_id).copied().unwrap_or(0)
}

/// `getAdenLabNormalGameOpenedCardsCount`.
fn opened_cards(lab: &AdenLab, boss_id: i32) -> i32 {
    lab.opened_cards.get(&boss_id).copied().unwrap_or(0)
}

/// `transformSpecialGameOptionsToString`.
fn options_to_string(options: &AdenLabOptions) -> String {
    let mut entries = Vec::new();
    for (boss_id, pages) in options {
        for (page, levels) in pages {
            for (option, level) in levels {
                entries.push(format!("{boss_id},{page},{option},{level}"));
            }
        }
    }
    entries.join(";")
}

/// `getSpecialGameOptionsFromString`: entries of four, the first three
/// bytes; the others skipped.
fn options_from_string(data: Option<&str>) -> AdenLabOptions {
    let mut options = AdenLabOptions::new();
    for entry in data.unwrap_or("").split(';') {
        let parts: Vec<&str> = entry.split(',').collect();
        let [boss_id, page, option, level] = parts.as_slice() else {
            continue;
        };
        let (Ok(boss_id), Ok(page), Ok(option), Ok(level)) = (
            boss_id.parse::<i8>(),
            page.parse::<i8>(),
            option.parse::<i8>(),
            level.parse::<i32>(),
        ) else {
            continue;
        };
        options
            .entry(i32::from(boss_id))
            .or_default()
            .entry(i32::from(page))
            .or_default()
            .insert(i32::from(option), level);
    }
    options
}

/// `storeAdenLabBossData`: a row per boss in the data; none with the
/// laboratory off.
pub(crate) fn rows(world: &World, oid: i32) -> Vec<AdenLabRow> {
    if !world.cfg.aden_laboratory.enabled {
        return Vec::new();
    }
    let Some(lab) = lab(world, oid) else {
        return Vec::new();
    };
    let drawn = options_to_string(&lab.drawn);
    let confirmed = options_to_string(&lab.confirmed);
    world
        .data
        .aden_lab
        .bosses()
        .map(|(boss_id, _)| AdenLabRow {
            boss_id,
            unlocked_page: unlocked_page(lab, boss_id),
            opened_cards: opened_cards(lab, boss_id),
            drawn_options: Some(drawn.clone()),
            confirmed_options: Some(confirmed.clone()),
            transcend_level: transcend_level(lab, boss_id),
        })
        .collect()
}

/// `EnterWorld`'s laboratory half: `restorePlayerData`,
/// `checkPlayerSkills` and `calculateAdenLabCombatPower`.
pub(crate) fn on_enter_world(world: &mut World, oid: i32) {
    if !world.cfg.aden_laboratory.enabled {
        return;
    }
    let Some(lab) = lab_mut(world, oid) else {
        return;
    };
    for row in std::mem::take(&mut lab.loaded) {
        let boss_id = byte(row.boss_id);
        lab.unlocked_page.insert(boss_id, byte(row.unlocked_page));
        lab.opened_cards.insert(boss_id, row.opened_cards);
        for (boss, pages) in options_from_string(row.drawn_options.as_deref()) {
            lab.drawn.entry(boss).or_default().extend(pages);
        }
        for (boss, pages) in options_from_string(row.confirmed_options.as_deref()) {
            lab.confirmed.entry(boss).or_default().extend(pages);
        }
        lab.transcend_level.insert(boss_id, row.transcend_level);
    }
    check_player_skills(world, oid);
    calculate_combat_power(world, oid);
    // Java runs this before `EnterWorld`'s one `sendSkillList()`, so the list
    // a client holds already carries the lab's skills; the port sent its list
    // earlier in the burst, so it sends the finished one now.
    crate::game_loop::admin::skills::refresh_skill_list(world, oid);
}

/// `addSkillIfNeeded`: unstored, unless already known at that level.
/// Reports whether it added.
fn add_skill_if_needed(world: &mut World, oid: i32, skill_id: i32, level: i32) -> bool {
    let known = world
        .objects
        .get_component::<SkillBook>(&oid)
        .and_then(|b| b.0.get(&skill_id).copied())
        .or_else(|| {
            world
                .objects
                .get_component::<OptionSkills>(&oid)
                .and_then(|o| o.0.get(&skill_id).copied())
        });
    if known == Some(level) || world.data.skill_data.get(skill_id, level).is_none() {
        return false;
    }
    let Some(o) = world.objects.get_component_mut::<OptionSkills>(&oid) else {
        return false;
    };
    o.0.insert(skill_id, level);
    true
}

/// Adds the skills and starts their passives.
fn add_skills(world: &mut World, oid: i32, skills: &[(i32, i32)]) {
    let mut added = false;
    for &(skill_id, level) in skills {
        added |= add_skill_if_needed(world, oid, skill_id, level);
    }
    if added {
        crate::game_loop::stats::passive_skills::recompute_conditioned_passives(world, oid);
    }
}

/// An option's skill at a stage level: the stage's skill at the option's
/// position (`skills.get(optionIndex - 1)`).
fn stage_skills(page: &AdenLabPage, option: i32, level: i32) -> Vec<(i32, i32)> {
    page.stages(option, level)
        .iter()
        .filter(|s| s.level == level)
        .filter_map(|s| s.skills.get(usize::try_from(option - 1).ok()?).copied())
        .collect()
}

/// `checkPlayerSkills`: every boss's normal skills up to the page being
/// played, its confirmed special options' skills, and its transcend
/// level's skills.
fn check_player_skills(world: &mut World, oid: i32) {
    let Some(lab) = lab(world, oid) else {
        return;
    };
    let data = &world.data.aden_lab;
    let mut skills = Vec::new();
    for (boss_id, pages) in data.bosses() {
        skills.extend_from_slice(data.normal_skills_up_to(boss_id, unlocked_page(lab, boss_id)));
        let confirmed = lab.confirmed.get(&boss_id);
        for page_index in data.special_pages(boss_id) {
            let Some(page) = pages
                .get(&page_index)
                .filter(|p| p.game_type == AdenLabGameType::Special)
            else {
                continue;
            };
            for (&option, &level) in confirmed
                .and_then(|c| c.get(&page_index))
                .into_iter()
                .flatten()
            {
                skills.extend(stage_skills(page, option, level));
            }
        }
        let level = transcend_level(lab, boss_id);
        for page in pages
            .values()
            .filter(|p| p.game_type == AdenLabGameType::Incredible)
        {
            for levels in page.options.values() {
                for stage in levels.get(&level).into_iter().flatten() {
                    skills.extend_from_slice(&stage.skills);
                }
            }
        }
    }
    add_skills(world, oid, &skills);
}

/// `giveAdenLabSkills`.
fn give_skills(world: &mut World, oid: i32, boss_id: i32, page: i32, option: i32, level: i32) {
    let Some(page) = world.data.aden_lab.page(boss_id, page) else {
        return;
    };
    let skills = stage_skills(page, option, level);
    add_skills(world, oid, &skills);
}

/// `calculateAdenLabCombatPower`: each played special page's first
/// confirmed option's stage, and the incredible pages' at the transcend
/// level. Not sent.
fn calculate_combat_power(world: &mut World, oid: i32) {
    let Some(lab) = lab(world, oid) else {
        return;
    };
    let data = &world.data.aden_lab;
    let mut total = 0i32;
    for (boss_id, pages) in data.bosses() {
        let current = unlocked_page(lab, boss_id);
        for page_index in data.special_pages(boss_id) {
            if page_index > current {
                continue;
            }
            let Some(page) = pages
                .get(&page_index)
                .filter(|p| p.game_type == AdenLabGameType::Special)
            else {
                continue;
            };
            let Some(options) = lab.confirmed.get(&boss_id).and_then(|c| c.get(&page_index)) else {
                continue;
            };
            if let Some(stage) = options.iter().find_map(|(&option, &level)| {
                page.stages(option, level).iter().find(|s| s.level == level)
            }) {
                total = total.wrapping_add(stage.combat_power);
            }
        }
        let level = transcend_level(lab, boss_id);
        if level > 0 {
            for page_index in data.transcendent_pages(boss_id) {
                // Java returns here, setting nothing at all.
                if page_index > current {
                    return;
                }
                total =
                    total.wrapping_add(data.transcendent_combat_power(boss_id, page_index, level));
            }
        }
    }
    if !world.objects.has_component::<CombatPower>(&oid) {
        world.objects.add_components(&oid, CombatPower::default());
    }
    if let Some(cp) = world.objects.get_component_mut::<CombatPower>(&oid) {
        cp.aden_lab = total;
    }
}

/// `calculateSuccess`: a roll of 100 against the page's game. A special
/// page draws a stage by the option's weights; a normal page succeeds on
/// its last card, or by its rate plus the bonus chance plus a bonus for the
/// cards opened (counted to 5); an incredible page by the next level's
/// chance. `None` where Java throws: no such option.
fn calculate_success(world: &World, oid: i32, page: &AdenLabPage, option: i32) -> Option<i32> {
    let lab = lab(world, oid)?;
    let random = world.roll_f64() * 100.0;
    let success_rate = page.success_rate * 100.0;
    let final_rate = match page.game_type {
        AdenLabGameType::Special => {
            let weights: Vec<f32> = page
                .options
                .get(&option)?
                .values()
                .flatten()
                .map(|s| s.chance * 100.0)
                .collect();
            let total: f32 = weights.iter().sum();
            let pick = world.roll_f64() as f32 * total;
            let mut cumulative = 0.0f32;
            for (i, weight) in weights.iter().enumerate() {
                cumulative += weight;
                if pick <= cumulative {
                    return Some(i as i32 + 1);
                }
            }
            return Some(1);
        }
        AdenLabGameType::Normal => {
            let total = page.card_count;
            let opened = opened_cards(lab, page.boss_id);
            if opened >= total {
                tracing::warn!(
                    "CHEAT attempt! Player [{oid}] tried to open a card that should not exist: total cards={total} <= opened cards={opened}"
                );
                return Some(0);
            }
            if total - opened == 1 {
                return Some(1);
            }
            let progression = (opened.min(5) as f32 / total as f32) * (25.0 - success_rate);
            (success_rate + BONUS_CHANCE + progression).min(100.0)
        }
        AdenLabGameType::Incredible => {
            let next = transcend_level(lab, page.boss_id) + 1;
            let mut rate = 0.0;
            for stage in page.options.get(&option)?.values().flatten() {
                if stage.level == next {
                    rate = stage.chance * 100.0;
                }
            }
            rate
        }
    };
    Some(i32::from(random <= f64::from(final_rate)))
}

/// The fee item at `index` of a fee list, if the player holds it.
fn fee_item(world: &World, oid: i32, list: &[(i32, i64)], index: i32) -> Option<(i32, i64)> {
    let &(item_id, count) = list.get(usize::try_from(index).ok()?)?;
    inventory::carried_item(world, oid, item_id).map(|_| (item_id, count))
}

/// `takeItemsAndUpdateInventory`.
fn take_fees(world: &mut World, client_id: u32, oid: i32, item: Option<(i32, i64)>, adena: i64) {
    if adena > 0 {
        inventory::take_items(world, client_id, oid, ADENA_ID, adena);
    }
    if let Some((item_id, count)) = item {
        inventory::take_items(world, client_id, oid, item_id, count);
    }
}

/// The refusal with the laboratory off.
fn refuse(world: &World, client_id: u32, sm_id: i16) {
    send_to_client(world, client_id, sp::action_failed());
    send_sm_bare_to_client(world, client_id, sm_id);
}

/// The gate every request opens with.
fn gate(world: &World, client_id: u32, sm_id: i16) -> Option<i32> {
    let oid = world.player_oid(client_id)?;
    if !world.cfg.aden_laboratory.enabled {
        refuse(world, client_id, sm_id);
        return None;
    }
    Some(oid)
}

/// `gate` for the two requests (`SpecialPlay`, `SpecialFix`) that send the
/// message before `ActionFailed`.
fn gate_message_first(world: &World, client_id: u32) -> Option<i32> {
    let oid = world.player_oid(client_id)?;
    if !world.cfg.aden_laboratory.enabled {
        send_sm_bare_to_client(world, client_id, sm_ids::NOT_WORKING_PLEASE_TRY_AGAIN_LATER);
        send_to_client(world, client_id, sp::action_failed());
        return None;
    }
    Some(oid)
}

/// Not enough of a held fee item.
fn short_of(world: &World, oid: i32, item: Option<(i32, i64)>) -> bool {
    item.is_some_and(|(item_id, count)| inventory::count_of(world, oid, item_id) < count)
}

/// `RequestAdenLabBossList`: the bosses as asked, if the data has them all.
pub(crate) fn handle_boss_list(world: &mut World, client_id: u32, body: &[u8]) {
    let mut r = PacketReader::new(body);
    let boss_ids: Vec<i32> = std::iter::from_fn(|| r.read_i32()).collect();
    if gate(world, client_id, sm_ids::THE_FUNCTION_IS_UNAVAILABLE).is_none() {
        return;
    }
    let data = &world.data.aden_lab;
    if data.bosses().next().is_none() || boss_ids.iter().any(|&id| !data.has_boss(byte(id))) {
        return;
    }
    send_to_client(world, client_id, sp::ex_aden_lab_boss_list(&boss_ids));
}

/// `RequestAdenLabBossUnlock`: a known boss is answered "not unlocked".
pub(crate) fn handle_boss_unlock(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(boss_id) = PacketReader::new(body).read_i32() else {
        return;
    };
    if gate(world, client_id, sm_ids::NOT_WORKING_PLEASE_TRY_AGAIN_LATER).is_none()
        || !world.data.aden_lab.has_boss(byte(boss_id))
    {
        return;
    }
    send_to_client(
        world,
        client_id,
        sp::ex_aden_lab_boss_unlock(boss_id, false),
    );
}

/// `RequestAdenLabBossInfo`: the transcendent chances, then the boss's
/// progress.
pub(crate) fn handle_boss_info(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(boss_id) = PacketReader::new(body).read_i32() else {
        return;
    };
    let Some(oid) = gate(world, client_id, sm_ids::THE_FUNCTION_IS_UNAVAILABLE) else {
        return;
    };
    let boss_id = byte(boss_id);
    if !world.data.aden_lab.has_boss(boss_id) {
        send_to_client(world, client_id, sp::action_failed());
        return;
    }
    send_transcendent_prob(world, client_id, boss_id);
    let Some(lab) = lab(world, oid) else {
        return;
    };
    let special = lab.confirmed.get(&boss_id).cloned().unwrap_or_default();
    let packet = sp::ex_aden_lab_boss_info(
        boss_id,
        unlocked_page(lab, boss_id),
        transcend_level(lab, boss_id),
        &special,
    );
    send_to_client(world, client_id, packet);
}

/// Each stage's chance in 0.01% points (`Math.round(chance * 10000)`), by
/// level, the gaps 0.
fn chances_by_level<'a>(
    stages: impl Iterator<Item = &'a crate::data::aden_lab_data::AdenLabStage>,
) -> Vec<i32> {
    let mut chances = Vec::new();
    for stage in stages {
        let Ok(index) = usize::try_from(stage.level - 1) else {
            continue;
        };
        if chances.len() <= index {
            chances.resize(index + 1, 0);
        }
        chances[index] = (stage.chance * 10000.0 + 0.5).floor() as i32;
    }
    chances
}

/// `processTranscendentProbabilities`: page 25's stage chances.
fn send_transcendent_prob(world: &World, client_id: u32, boss_id: i32) {
    let Some(page) = world.data.aden_lab.page(boss_id, TRANSCENDENT_PAGE) else {
        send_to_client(world, client_id, sp::action_failed());
        return;
    };
    let chances = chances_by_level(page.options.values().flat_map(|l| l.values().flatten()));
    send_to_client(
        world,
        client_id,
        sp::ex_aden_lab_transcend_prob(boss_id, &chances),
    );
}

/// `RequestAdenLabTranscendentProbability`.
pub(crate) fn handle_transcendent_prob(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(boss_id) = PacketReader::new(body).read_i32() else {
        return;
    };
    if gate(world, client_id, sm_ids::NOT_WORKING_PLEASE_TRY_AGAIN_LATER).is_none() {
        return;
    }
    send_transcendent_prob(world, client_id, byte(boss_id));
}

/// `RequestAdenLabNormalSlot`: the page's cards left to open.
pub(crate) fn handle_normal_slot(world: &mut World, client_id: u32, body: &[u8]) {
    let mut r = PacketReader::new(body);
    let (Some(boss_id), Some(page_index)) = (r.read_i32(), r.read_i32()) else {
        return;
    };
    let Some(oid) = gate(world, client_id, sm_ids::NOT_WORKING_PLEASE_TRY_AGAIN_LATER) else {
        return;
    };
    let Some(page) = world.data.aden_lab.page(byte(boss_id), byte(page_index)) else {
        send_to_client(world, client_id, sp::action_failed());
        return;
    };
    let opened = lab(world, oid).map_or(0, |l| opened_cards(l, byte(boss_id)));
    let remaining = byte(page.card_count - opened);
    send_to_client(
        world,
        client_id,
        sp::ex_aden_lab_normal_slot(boss_id, page_index, remaining),
    );
}

/// `RequestAdenLabNormalPlay`: the adena and the fee item, then a card. A
/// miss counts the card; a success moves the page on (when it is the one
/// being played), resets the cards and gives the page's skill.
pub(crate) fn handle_normal_play(world: &mut World, client_id: u32, body: &[u8]) {
    let mut r = PacketReader::new(body);
    let (Some(boss_id), Some(page_index), Some(fee_index)) =
        (r.read_i32(), r.read_i32(), r.read_i32())
    else {
        return;
    };
    let Some(oid) = gate(world, client_id, sm_ids::NOT_WORKING_PLEASE_TRY_AGAIN_LATER) else {
        return;
    };
    let (boss_id, page_index) = (byte(boss_id), byte(page_index));
    let Some(page) = world.data.aden_lab.page(boss_id, page_index).cloned() else {
        send_to_client(world, client_id, sp::action_failed());
        return;
    };
    let adena = world.cfg.aden_laboratory.normal_adena_fee;
    if inventory::adena(world, oid) < adena {
        refuse(world, client_id, sm_ids::YOU_DO_NOT_HAVE_ENOUGH_ADENA);
        return;
    }
    let item = fee_item(
        world,
        oid,
        &world.cfg.aden_laboratory.normal_fee_items,
        fee_index,
    );
    if short_of(world, oid, item) {
        refuse(world, client_id, sm_ids::NOT_ENOUGH_ITEMS);
        return;
    }
    take_fees(world, client_id, oid, item, adena);
    let Some(result) = calculate_success(world, oid, &page, 1) else {
        return;
    };
    let Some(lab) = lab_mut(world, oid) else {
        return;
    };
    if result == 0 {
        *lab.opened_cards.entry(boss_id).or_insert(0) += 1;
    } else {
        if unlocked_page(lab, boss_id) == page_index {
            *lab.unlocked_page.entry(boss_id).or_insert(1) += 1;
        }
        lab.opened_cards.insert(boss_id, 0);
        give_skills(world, oid, boss_id, page_index, 1, 1);
    }
    send_to_client(
        world,
        client_id,
        sp::ex_aden_lab_normal_play(boss_id, page_index, result),
    );
}

/// `RequestAdenLabSpecialSlot`: the page's drawn and confirmed levels.
pub(crate) fn handle_special_slot(world: &mut World, client_id: u32, body: &[u8]) {
    let mut r = PacketReader::new(body);
    let (Some(boss_id), Some(page_index)) = (r.read_i32(), r.read_i32()) else {
        return;
    };
    let Some(oid) = gate(world, client_id, sm_ids::NOT_WORKING_PLEASE_TRY_AGAIN_LATER) else {
        return;
    };
    let Some(lab) = lab(world, oid) else {
        return;
    };
    let levels = |options: &AdenLabOptions| -> Vec<i32> {
        options
            .get(&byte(boss_id))
            .and_then(|pages| pages.get(&byte(page_index)))
            .map(|levels| levels.values().copied().collect())
            .unwrap_or_default()
    };
    let packet = sp::ex_aden_lab_special_slot(
        boss_id,
        page_index,
        &levels(&lab.drawn),
        &levels(&lab.confirmed),
    );
    send_to_client(world, client_id, packet);
}

/// `RequestAdenLabSpecialProbability`: each option's stage chances.
pub(crate) fn handle_special_prob(world: &mut World, client_id: u32, body: &[u8]) {
    let mut r = PacketReader::new(body);
    let (Some(boss_id), Some(page_index)) = (r.read_i32(), r.read_i32()) else {
        return;
    };
    if gate(world, client_id, sm_ids::NOT_WORKING_PLEASE_TRY_AGAIN_LATER).is_none() {
        return;
    }
    let Some(page) = world.data.aden_lab.page(byte(boss_id), byte(page_index)) else {
        send_to_client(world, client_id, sp::action_failed());
        return;
    };
    let options: Vec<Vec<i32>> = page
        .options
        .values()
        .map(|levels| chances_by_level(levels.values().flatten()))
        .collect();
    send_to_client(
        world,
        client_id,
        sp::ex_aden_lab_special_prob(boss_id, page_index, &options),
    );
}

/// `RequestAdenLabSpecialPlay`: the research fee, then a stage level drawn
/// for every option.
pub(crate) fn handle_special_play(world: &mut World, client_id: u32, body: &[u8]) {
    let mut r = PacketReader::new(body);
    let (Some(boss_id), Some(page_index), Some(_fee_index)) =
        (r.read_i32(), r.read_i32(), r.read_i32())
    else {
        return;
    };
    let Some(oid) = gate_message_first(world, client_id) else {
        return;
    };
    let (boss_id, page_index) = (byte(boss_id), byte(page_index));
    let Some(page) = world.data.aden_lab.page(boss_id, page_index).cloned() else {
        send_to_client(world, client_id, sp::action_failed());
        return;
    };
    let adena = world.cfg.aden_laboratory.special_research_fee;
    if inventory::adena(world, oid) < adena {
        refuse(world, client_id, sm_ids::YOU_DO_NOT_HAVE_ENOUGH_ADENA);
        return;
    }
    let mut drawn = Vec::new();
    for option in 1..=page.options.len() as i32 {
        let Some(level) = calculate_success(world, oid, &page, option) else {
            return;
        };
        drawn.push(level);
    }
    take_fees(world, client_id, oid, None, adena);
    let Some(lab) = lab_mut(world, oid) else {
        return;
    };
    for (option, &level) in (1..).zip(&drawn) {
        let levels = lab
            .drawn
            .entry(boss_id)
            .or_default()
            .entry(page_index)
            .or_default();
        // `setAdenLabSpecialGameDrawnOptionsIndividual`: 0 or less clears.
        if level <= 0 {
            levels.remove(&option);
        } else {
            levels.insert(option, level);
        }
    }
    send_to_client(
        world,
        client_id,
        sp::ex_aden_lab_special_play(boss_id, page_index, &drawn),
    );
}

/// `RequestAdenLabSpecialFix`: the confirm fee, then every drawn option is
/// confirmed and gives its skill, and the page moves on.
pub(crate) fn handle_special_fix(world: &mut World, client_id: u32, body: &[u8]) {
    let mut r = PacketReader::new(body);
    let (Some(boss_id), Some(page_index), Some(_fee_index)) =
        (r.read_i32(), r.read_i32(), r.read_i32())
    else {
        return;
    };
    let Some(oid) = gate_message_first(world, client_id) else {
        return;
    };
    let (boss_id, page_index) = (byte(boss_id), byte(page_index));
    let adena = world.cfg.aden_laboratory.special_confirm_fee;
    if inventory::adena(world, oid) < adena {
        refuse(world, client_id, sm_ids::YOU_DO_NOT_HAVE_ENOUGH_ADENA);
        send_to_client(
            world,
            client_id,
            sp::ex_aden_lab_special_fix(boss_id, page_index, false),
        );
        return;
    }
    let Some(lab) = lab_mut(world, oid) else {
        return;
    };
    let drawn = lab
        .drawn
        .get_mut(&boss_id)
        .and_then(|pages| pages.get_mut(&page_index))
        .map(std::mem::take)
        .unwrap_or_default();
    for (&option, &level) in &drawn {
        lab.confirmed
            .entry(boss_id)
            .or_default()
            .entry(page_index)
            .or_default()
            .insert(option, level);
    }
    let advance = unlocked_page(lab, boss_id) == page_index;
    if advance {
        *lab.unlocked_page.entry(boss_id).or_insert(1) += 1;
    }
    for (option, level) in drawn {
        give_skills(world, oid, boss_id, page_index, option, level);
    }
    if advance {
        calculate_combat_power(world, oid);
    }
    take_fees(world, client_id, oid, None, adena);
    send_to_client(
        world,
        client_id,
        sp::ex_aden_lab_special_fix(boss_id, page_index, true),
    );
}

/// `RequestAdenLabTranscendentEnchant`: with every incredible page
/// unlocked, the fee item, then a roll for the next level, announced to
/// everyone online.
pub(crate) fn handle_transcendent_enchant(world: &mut World, client_id: u32, body: &[u8]) {
    let mut r = PacketReader::new(body);
    let (Some(boss_id), Some(fee_index)) = (r.read_i32(), r.read_i32()) else {
        return;
    };
    let Some(oid) = gate(world, client_id, sm_ids::NOT_WORKING_PLEASE_TRY_AGAIN_LATER) else {
        return;
    };
    let boss_id = byte(boss_id);
    let fees = &world.cfg.aden_laboratory.incredible_fee_items;
    if usize::try_from(fee_index).map_or(true, |i| i >= fees.len()) {
        refuse(world, client_id, sm_ids::THE_FUNCTION_IS_UNAVAILABLE);
        return;
    }
    let Some(lab) = lab(world, oid) else {
        return;
    };
    let (level, current) = (transcend_level(lab, boss_id), unlocked_page(lab, boss_id));
    if world
        .data
        .aden_lab
        .transcendent_pages(boss_id)
        .any(|page| current < page)
    {
        return;
    }
    let Some(item) = fee_item(world, oid, fees, fee_index) else {
        send_sm_bare_to_client(world, client_id, sm_ids::NOT_WORKING_PLEASE_TRY_AGAIN_LATER);
        return;
    };
    if short_of(world, oid, Some(item)) {
        refuse(world, client_id, sm_ids::NOT_ENOUGH_ITEMS);
        return;
    }
    take_fees(world, client_id, oid, Some(item), 0);
    // Java throws past the fee without the page.
    let Some(page) = world
        .data
        .aden_lab
        .page(boss_id, TRANSCENDENT_PAGE)
        .cloned()
    else {
        return;
    };
    let Some(result) = calculate_success(world, oid, &page, 1) else {
        return;
    };
    if result == 1 {
        let new_level = level + 1;
        if let Some(lab) = lab_mut(world, oid) {
            lab.transcend_level.insert(boss_id, new_level);
        }
        give_skills(world, oid, boss_id, TRANSCENDENT_PAGE, 1, new_level);
        calculate_combat_power(world, oid);
        let name = crate::game_loop::helpers::player_name_or_empty(world, oid);
        world.broadcast_to_all_online(&sp::ex_aden_lab_transcend_announce(
            &name, boss_id, new_level,
        ));
    }
    send_to_client(
        world,
        client_id,
        sp::ex_aden_lab_transcend_enchant(boss_id, result == 1),
    );
}

/// `AdenLaboratoryManager.deletePlayerSkills(player, bossId)`: every skill any
/// stage of the boss's pages names is removed if the player knows it, at
/// whatever level — `removeSkill(skill)`, stored, its effects cancelled.
fn delete_player_skills(world: &mut World, oid: i32, boss_id: i32) {
    let Some(pages) = world
        .data
        .aden_lab
        .bosses()
        .find(|(b, _)| *b == boss_id)
        .map(|(_, p)| p)
    else {
        return;
    };
    let skills: Vec<i32> = pages
        .values()
        .flat_map(|page| page.options.values())
        .flat_map(|levels| levels.values())
        .flatten()
        .flat_map(|stage| stage.skills.iter().map(|&(id, _)| id))
        .collect();
    for skill_id in skills {
        crate::game_loop::items::item_skills::remove_skill(world, oid, skill_id, true, true);
    }
}

/// The boss's `ExAdenLabBossInfo` for `oid`.
fn send_boss_info(world: &World, oid: i32, boss_id: i32) {
    let Some(lab) = lab(world, oid) else {
        return;
    };
    let special = lab.confirmed.get(&boss_id).cloned().unwrap_or_default();
    let packet = sp::ex_aden_lab_boss_info(
        boss_id,
        unlocked_page(lab, boss_id),
        transcend_level(lab, boss_id),
        &special,
    );
    crate::game_loop::helpers::send_to_player(world, oid, packet);
}

/// `inventory.applyItemSkills()` and `getStat().recalculateStats(true)`,
/// the two closing steps of both admin edits.
fn reapply_and_recalculate(world: &mut World, oid: i32) {
    crate::game_loop::items::item_skills::apply_item_skills(world, oid);
    crate::game_loop::helpers::recalculate_player_stats_and_vitals(world, oid);
}

/// `AdminAdenLab`'s `//adenlab_reset` body. Per boss in the data: page 1,
/// no opened cards, both option maps cleared (whole, on the first boss),
/// transcend level 0, the boss's skills removed and its `ExAdenLabBossInfo`
/// sent. Then the stored rows are deleted, the combat power recalculated,
/// the item skills re-applied, and the player kicked as an illegal action.
///
/// The row delete is the save that the kick's logout runs, which writes the
/// reset state over the rows Java has just deleted; a boss no longer in the
/// data keeps its row here, where Java's `DELETE` drops it.
pub(crate) fn admin_reset(world: &mut World, oid: i32) {
    let bosses: Vec<i32> = world.data.aden_lab.bosses().map(|(b, _)| b).collect();
    for boss_id in bosses {
        if let Some(lab) = lab_mut(world, oid) {
            lab.unlocked_page.insert(boss_id, 1);
            lab.opened_cards.insert(boss_id, 0);
            lab.drawn.clear();
            lab.confirmed.clear();
            lab.transcend_level.insert(boss_id, 0);
        }
        delete_player_skills(world, oid, boss_id);
        send_boss_info(world, oid, boss_id);
    }
    calculate_combat_power(world, oid);
    reapply_and_recalculate(world, oid);
    crate::game_loop::moderation::punishment::handle_illegal_player_action(
        world,
        oid,
        "Your Aden Lab progression has been reset by an admin.",
        crate::model::punishment::IllegalActionPunishment::Kick,
    );
}

/// `AdminAdenLab`'s `//adenlab_setmax <boss>` body, after its maxed-out
/// check: page 25, transcend level 3, no opened cards, and Java's fixed
/// option string merged into the confirmed options. The string is boss 1's
/// (`"1,16,1,50;1,5,1,20;…"`), whatever boss was named — kept.
pub(crate) fn admin_set_max(world: &mut World, oid: i32, boss_id: i32) -> bool {
    let Some(lab) = lab_mut(world, oid) else {
        return false;
    };
    if unlocked_page(lab, boss_id) >= 25 && transcend_level(lab, boss_id) >= 3 {
        return false;
    }
    lab.unlocked_page.insert(boss_id, 25);
    lab.transcend_level.insert(boss_id, 3);
    for (boss, pages) in
        options_from_string(Some("1,16,1,50;1,5,1,20;1,21,1,50;1,21,2,50;1,10,1,50"))
    {
        lab.confirmed.entry(boss).or_default().extend(pages);
    }
    lab.opened_cards.insert(boss_id, 0);
    check_player_skills(world, oid);
    calculate_combat_power(world, oid);
    reapply_and_recalculate(world, oid);
    send_boss_info(world, oid, boss_id);
    true
}

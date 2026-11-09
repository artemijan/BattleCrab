//! `ai/others/AdditionalServicesAdvisor`: the Essence class change for a
//! Class Change Coupon (103209). Juni (34152) checks the conditions and sends
//! the player into the Additional Services Lab (instance 190); Hermin (34153)
//! inside takes the race, class and gender, then rebuilds the character as
//! that class and disconnects them.
//!
//! The rebuild (`confirm_class`): the coupon goes, the sealed books for the
//! one-off skills the character had come back, every effect and skill goes,
//! vitality drops to 0, the new sex and class are set, 50 SP scrolls are
//! given (plus the race's mount spellbook for a 4th-class choice), the
//! servitors go, unusable gear comes off, the hair and face reset, the
//! olympiad record is deleted and the client is sent back to log in.
//!
//! Java quirks kept:
//! - `choose_gender_confirm` is unreachable: `startsWith("choose_gender")`
//!   matches it first, so it shows the confirm page like `choose_gender`.
//! - The "unavailable" gender page (every class above Soul Hound) always
//!   offers "male", even for the female-only lines; `choose_gender` then
//!   flips it with its message.
//! - `confirm_class`'s first male/female-only fix of the appearance is
//!   overwritten by the chosen sex later on, so the sex in the bypass wins.
//! - A missing coupon at `confirm_class` (only reachable if
//!   `checkConditions` let it through) answers Juni's `34152-no_coupon.htm`.
//! - The Death Knight, Vanguard and Warg mount exceptions read the flags
//!   Java caches at login (`Player.restore`), so they follow the class the
//!   character had *before* the change.
//! - Wild Health and Wild Movement refund the steed spellbooks of Glorious
//!   Steed and Shining Lady, as the Java list has it.

use crate::game_loop::character::class_change::{ClassKind, class_kind};
use crate::game_loop::helpers;
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::model::Player;
use crate::model::components::skills::SkillBook;
use crate::world::World;

const JUNI: i32 = 34152;
const HERMIN: i32 = 34153;

const CLASS_CHANGE_COUPON: i32 = 103209;
const SP_SCROLL: i32 = 94829;
const SPELLBOOK_HUMAN: i32 = 90038; // Spellbook: Mount Golden Lion
const SPELLBOOK_ELF: i32 = 90039; // Spellbook: Mount Pegasus
const SPELLBOOK_DELF: i32 = 90040; // Spellbook: Mount Saber Tooth Cougar
const SPELLBOOK_ORC: i32 = 90042; // Spellbook: Mount Black Bear
const SPELLBOOK_DWARF: i32 = 90041; // Spellbook: Mount Kukuru
const SPELLBOOK_KAMAEL: i32 = 91946; // Spellbook: Mount Griffin
const SPELLBOOK_DEATH_KNIGHT: i32 = 93383; // Spellbook: Mount Nightmare Steed
const SPELLBOOK_SYLPH: i32 = 95367; // Spellbook: Mount Elemental Lyn Draco

const TELEPORT_ADEN_LOCATION: (i32, i32, i32) = (146856, 25803, -2008);
const TELEPORT_GIRAN_LOCATION: (i32, i32, i32) = (83386, 148014, -3400);
const INSTANCE_ID: i32 = 190;

/// `PlayerClass.SOUL_HOUND`: the classes past it have one sex only.
const SOUL_HOUND: i32 = 195;

/// The pages Juni and Hermin open as they are.
const JUNI_PAGES: &[&str] = &["34152.htm", "34152-1.htm"];
const HERMIN_PAGES: &[&str] = &[
    "34153.htm",
    "34153-1.htm",
    "34153-class_darkelf.htm",
    "34153-class_dwarf.htm",
    "34153-class_elf.htm",
    "34153-class_human.htm",
    "34153-class_kamael.htm",
    "34153-class_orc.htm",
    "34153-class_sylph.htm",
    "34153-race.htm",
    "34153-class_highelf.htm",
];

/// `(skill id, level, book)` refunds, in Java's order; a level of 0 means
/// any level (`getSkillLevel(id) > 0`).
const BOOK_REFUNDS: &[(i32, i32, i32)] = &[
    (54102, 0, 95502), // White Guardian Transformation
    (54231, 0, 96780), // Dragon Slayer Appearance
    (45269, 0, 96614), // Expanded Potential of Dyes
    (45235, 0, 93064), // Increased Weight Limit of Glory
    (45234, 0, 93063), // Expand Inventory of Glory
    (45361, 1, 94046), // Glorious Warrior's Ability Lv. 1
    (45361, 2, 95890), // Glorious Warrior's Ability Lv. 2
    (45361, 3, 95891), // Glorious Warrior's Ability Lv. 3
    (54200, 0, 93059), // Mount Glorious Steed
    (47867, 0, 93059), // Wild Health
    (54202, 0, 93061), // Mount Shining Lady
    (47868, 0, 93061), // Wild Movement
    (40140, 0, 93485), // Mount Wyvern
    (54227, 0, 95712), // Mount Black Wyvern
    (54240, 0, 97203), // Mount Red Wyvern
    (45472, 0, 98838), // Glorious Warrior: Special Teleport
];

/// `isMaleOnlyClass`: the Death Knights, Sylph gunners, Vanguards, male
/// Assassins, Divine Templars, Wargs and Samurai.
fn is_male_only_class(class_id: i32) -> bool {
    matches!(class_id, 196..=211 | 217..=224 | 240..=243 | 247..=250 | 260..=263)
}

/// `isFemaleOnlyClass`: the female Assassins, Element Weavers and Blood Roses.
fn is_female_only_class(class_id: i32) -> bool {
    matches!(class_id, 225..=228 | 236..=239 | 251..=254)
}

fn skill_level(world: &World, oid: i32, skill_id: i32) -> i32 {
    world
        .objects
        .get_component::<SkillBook>(&oid)
        .and_then(|b| b.0.get(&skill_id).copied())
        .unwrap_or(0)
}

fn in_category(world: &World, oid: i32, category: &str) -> bool {
    world
        .objects
        .get_component::<Player>(&oid)
        .is_some_and(|p| world.data.categories.contains(category, p.class_id))
}

fn class_name(world: &World, class_id: i32) -> Option<String> {
    world.data.class_list.name(class_id).map(str::to_string)
}

/// `checkConditions`: the npc's refusal page, or `None` when the player may
/// go on.
fn check_conditions(ctx: &QuestCtx) -> Option<String> {
    let (world, oid, npc_id) = (&*ctx.world, ctx.player, ctx.npc_id);
    if ctx.quest_items_count(CLASS_CHANGE_COUPON) <= 0 {
        return Some(format!("{npc_id}-no_coupon.htm"));
    }
    let any_equipped = world
        .objects
        .get_component::<crate::model::inventory::Inventory>(&oid)
        .is_some_and(|inv| !inv.equipped_items().is_empty());
    if any_equipped {
        return Some(format!("{npc_id}-unequip_items.htm"));
    }
    let penalty = world
        .objects
        .get_component::<crate::model::components::stats::WeightPenalty>(&oid)
        .map_or(0, |w| w.level);
    if !ctx.is_inventory_under_80() || penalty >= 3 {
        return Some(format!("{npc_id}-no_inventory.htm"));
    }
    if !in_category(world, oid, "FOURTH_CLASS_GROUP") {
        return Some(format!("{npc_id}-3rd_class.htm"));
    }
    let is_hero_flag = world
        .objects
        .get_component::<Player>(&oid)
        .is_some_and(|p| p.is_hero);
    if crate::game_loop::olympiad::matches::in_match(world, oid)
        || is_hero_flag
        || world.olympiad.is_hero(oid)
        || world.olympiad.is_unclaimed_hero(oid)
    {
        return Some(format!("{npc_id}-1.htm"));
    }
    None
}

/// `split[n]`, as Java's array index (a short bypass throws and shows
/// nothing).
fn arg(event: &str, n: usize) -> Option<&str> {
    event.split(' ').nth(n)
}

pub struct AdditionalServicesAdvisor;

impl AdditionalServicesAdvisor {
    fn juni(ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if JUNI_PAGES.contains(&event) {
            return Some(event.to_string());
        }
        if event == "teleport_inside" {
            if let Some(html) = check_conditions(ctx) {
                return Some(html);
            }
            let player = ctx.player;
            let instance = crate::game_loop::space::instances::create_from_template(
                ctx.world,
                INSTANCE_ID,
                player,
            )?;
            crate::game_loop::space::instances::enter(ctx.world, player, instance);
        }
        None
    }

    fn hermin(ctx: &mut QuestCtx, event: &str) -> Option<String> {
        let mut html = None;
        if HERMIN_PAGES.contains(&event) {
            html = Some(event.to_string());
        } else if event == "teleport_aden" {
            crate::game_loop::space::instances::exit_to(
                ctx.world,
                ctx.player,
                TELEPORT_ADEN_LOCATION,
            );
        } else if event == "teleport_giran" {
            crate::game_loop::space::instances::exit_to(
                ctx.world,
                ctx.player,
                TELEPORT_GIRAN_LOCATION,
            );
        }

        if event.starts_with("choose_class") {
            let class_id: i32 = arg(event, 1)?.parse().ok()?;
            let page = if class_id > SOUL_HOUND {
                "34153-choose_gender_unavailable.htm"
            } else {
                "34153-choose_gender.htm"
            };
            let name = class_name(ctx.world, class_id)?;
            return Some(
                ctx.get_htm(page)
                    .replace("%class_id%", &class_id.to_string())
                    .replace("%class_name%", &name),
            );
        } else if event.starts_with("choose_gender") {
            let class_id: i32 = arg(event, 1)?.parse().ok()?;
            let mut female = arg(event, 2)? == "female";
            if female && is_male_only_class(class_id) {
                helpers::send_message(
                    ctx.world,
                    ctx.client_id,
                    "You can't choose female for these classes. Changed to male.",
                );
                female = false;
            }
            if !female && is_female_only_class(class_id) {
                helpers::send_message(
                    ctx.world,
                    ctx.client_id,
                    "You can't choose male for these classes. Changed to female.",
                );
                female = true;
            }
            let name = class_name(ctx.world, class_id)?;
            html = Some(
                ctx.get_htm("34153-choose_gender_confirm.htm")
                    .replace("%class_id%", &class_id.to_string())
                    .replace("%class_name%", &name)
                    .replace("%sex%", if female { "female" } else { "male" }),
            );
        } else if event.starts_with("confirm_class") {
            if let Some(refusal) = check_conditions(ctx) {
                return Some(refusal);
            }
            let class_id: i32 = arg(event, 1)?.parse().ok()?;
            let current = ctx
                .world
                .objects
                .get_component::<Player>(&ctx.player)
                .map_or(-1, |p| p.class_id);
            if current == class_id {
                helpers::send_message(ctx.world, ctx.client_id, "You're in the same class now.");
                return None;
            }
            let female = arg(event, 2)? == "female";
            if let Some(p) = ctx.world.objects.get_component_mut::<Player>(&ctx.player) {
                if female && is_male_only_class(class_id) {
                    p.is_female = false;
                }
                if !female && is_female_only_class(class_id) {
                    p.is_female = true;
                }
            }
            if ctx.quest_items_count(CLASS_CHANGE_COUPON) > 0 {
                ctx.take_items(CLASS_CHANGE_COUPON, 1);
                change_class(ctx, class_id, female);
            } else {
                html = Some("34152-no_coupon.htm".to_string());
            }
        }
        html
    }
}

/// `confirm_class` past the coupon.
fn change_class(ctx: &mut QuestCtx, class_id: i32, female: bool) {
    let oid = ctx.player;
    let refunds: Vec<i32> = BOOK_REFUNDS
        .iter()
        .filter(|&&(skill, level, _)| {
            let have = skill_level(ctx.world, oid, skill);
            if level == 0 { have > 0 } else { have == level }
        })
        .map(|&(_, _, book)| book)
        .collect();
    // Java's `_isDeathKnight`/`_isVanguard`/`_isWarg`, cached at login.
    let kind = class_kind(ctx.world, oid);

    remove_all_effects_and_skills(ctx.world, oid);
    crate::game_loop::character::vitality::set_vitality_points(ctx.world, oid, 0, true);
    if let Some(p) = ctx.world.objects.get_component_mut::<Player>(&oid) {
        p.lost_exp_on_death = 0;
    }
    // `setFemale`/`setMale`, `setPlayerClass`, `setBaseClass`.
    crate::game_loop::character::class_coupon::apply_class(
        ctx.world,
        oid,
        class_id,
        i32::from(female),
    );

    ctx.give_items(SP_SCROLL, 50);
    if in_category(ctx.world, oid, "FOURTH_CLASS_GROUP") {
        helpers::set_player_var(ctx.world, oid, "3rdClassMountRewarded", "true");
        if kind == Some(ClassKind::DeathKnight) {
            ctx.give_items(SPELLBOOK_DEATH_KNIGHT, 1);
        } else {
            let race = ctx
                .world
                .objects
                .get_component::<Player>(&oid)
                .map_or(-1, |p| p.race);
            use crate::enums::Race;
            let book = match race {
                r if r == Race::Elf as i32 => Some(SPELLBOOK_ELF),
                r if r == Race::DarkElf as i32 => Some(SPELLBOOK_DELF),
                r if r == Race::Orc as i32 => {
                    (kind != Some(ClassKind::Vanguard)).then_some(SPELLBOOK_ORC)
                }
                r if r == Race::Dwarf as i32 => Some(SPELLBOOK_DWARF),
                r if r == Race::Kamael as i32 => Some(SPELLBOOK_KAMAEL),
                r if r == Race::Human as i32 => {
                    (kind != Some(ClassKind::Warg)).then_some(SPELLBOOK_HUMAN)
                }
                r if r == Race::Sylph as i32 => Some(SPELLBOOK_SYLPH),
                _ => None,
            };
            if let Some(book) = book {
                ctx.give_items(book, 1);
            }
        }
    }
    for book in refunds {
        ctx.give_items(book, 1);
    }

    // `getServitorsAndPets().forEach(s -> s.unSummon(player))`.
    for servitor in crate::game_loop::servitor::extra_servitors(ctx.world, oid) {
        crate::game_loop::servitor::unsummon_extra_servitor(ctx.world, oid, servitor);
    }
    while crate::game_loop::servitor::unsummon_servitor(ctx.world, oid).is_some() {}
    // `getEffectList().stopAllEffects(true)`.
    crate::game_loop::skills::effects::expire_active_buffs(ctx.world, oid);
    crate::game_loop::character::class_change::disarm_unusable_equipment(ctx.world, oid);
    if let Some(p) = ctx.world.objects.get_component_mut::<Player>(&oid) {
        p.hair_style = 0;
        p.hair_color = 0;
        p.face = 0;
    }
    // `Olympiad.removeNobleStats`.
    ctx.world.olympiad.nobles.remove(&oid);
    let _ = ctx
        .world
        .db
        .send(crate::db::DbCommand::RemoveNobleStats { char_id: oid });

    crate::game_loop::net::store_player_now(ctx.world, oid);
    crate::game_loop::character::player_info::broadcast_user_info(ctx.world, oid);
    if let Some(list) = helpers::skill_list_packet(ctx.world, oid, 0) {
        helpers::send_to_player(ctx.world, oid, list);
    }
    if let Some(p) = ctx.world.objects.get_component::<Player>(&oid) {
        let pkt = crate::network::enter_world::ex_subjob_info(
            p,
            crate::network::enter_world::SUBJOB_CLASS_CHANGED,
        );
        helpers::send_to_player(ctx.world, oid, pkt);
    }
    let max_load = crate::game_loop::stats::weight::max_load(ctx.world, oid);
    if let Some(inv) = ctx
        .world
        .objects
        .get_component::<crate::model::inventory::Inventory>(&oid)
    {
        let pkt = crate::network::enter_world::ex_user_info_inven_weight(
            oid,
            inv,
            &ctx.world.data,
            max_load,
        );
        helpers::send_to_player(ctx.world, oid, pkt);
    }
    helpers::disconnect_player(ctx.world, oid);
}

/// `stopAllEffects()`, `stopAllToggles()`, `stopAllEffectsWithoutExclusions`,
/// `removeAllSkills()` (the book, the clan and residence skills, and their
/// shortcuts), then `stopAllEffectsWithoutExclusions` again.
fn remove_all_effects_and_skills(world: &mut World, oid: i32) {
    use crate::game_loop::skills::effects::{expire_active_buffs, expire_buffs_where};
    expire_active_buffs(world, oid);
    expire_buffs_where(world, oid, |world, buff| {
        world
            .data
            .skill_data
            .get(buff.skill_id, 1)
            .is_some_and(|s| s.operate_type == crate::model::skill::target::OperateType::Toggle)
    });
    expire_buffs_where(world, oid, |_, _| true);
    let skills: Vec<i32> = world
        .objects
        .get_component::<SkillBook>(&oid)
        .map(|b| b.0.keys().copied().collect())
        .unwrap_or_default();
    for skill_id in skills {
        crate::game_loop::skills::remove_player_skill(world, oid, skill_id);
        crate::game_loop::client::shortcuts::remove_skill_shortcuts(world, oid, skill_id);
    }
    crate::game_loop::clans::clan_skills::remove_clan_skills_from_member(world, oid);
    expire_buffs_where(world, oid, |_, _| true);
}

impl QuestScript for AdditionalServicesAdvisor {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "AdditionalServicesAdvisor"
    }
    fn html_dir(&self) -> &'static str {
        "ai/others/AdditionalServicesAdvisor"
    }
    fn start_npcs(&self) -> &[i32] {
        &[JUNI, HERMIN]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[JUNI, HERMIN]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[JUNI, HERMIN]
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }
    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        Some(format!("{}.htm", ctx.npc_id))
    }
    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        match ctx.npc_id {
            JUNI => Self::juni(ctx, event),
            HERMIN => Self::hermin(ctx, event),
            _ => None,
        }
    }
}

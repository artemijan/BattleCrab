use crate::GameData;
use crate::model::char_data::{CharData, ItemRow};
use crate::model::components::skills::ItemReuses;
use crate::model::components::stats::ExpertisePenalty;
use crate::model::components::stats::WeightPenalty;
use commons::number::ToNumber;

use super::components::player::{Macros, Shortcuts};
use super::components::skills::{Buffs, Reuses, SkillBook};
use super::components::space::{Collision, Position, RegionCell};
use super::components::stats::{CombatStats, PlayerVitals, Speeds, StatModifiers, Vitals};
use super::equip_conditions::conditioned_passive_buffs;
use super::inventory::{self, Inventory};
use super::max_vitals::{calc_max_cp, calc_max_hp, calc_max_mp, hp_percent_of};
use super::{
    APPEARANCE_DEFAULT_TITLE_COLOR, DEFAULT_NAME_COLOR, DEFAULT_TITLE_COLOR, Player, PlayerData,
    SkillReuse,
};
use super::{components, shortcut};

pub fn restore_item_ensoul(data: &GameData, row: &mut ItemRow) {
    let Some(template) = data.item_data.get(row.item_id) else {
        return;
    };
    let keeps = |option_id: i32, position: i32, slots: i32| {
        option_id != 0 && data.ensoul.option(option_id).is_some() && position < slots
    };
    let equipable = template.body_part != crate::item_data::SLOT_NONE;
    for (position, option_id) in row.ensoul_options.iter_mut().enumerate() {
        if !equipable || !keeps(*option_id, position.to_i32(), template.ensoul_normal_slots) {
            *option_id = 0;
        }
    }
    if !equipable || !keeps(row.ensoul_special_option, 0, template.ensoul_special_slots) {
        row.ensoul_special_option = 0;
    }
}

/// A timed appearance that already ran out ends here, before the player is in
/// the world, so without messages.
pub fn restore_item_appearance(row: &mut ItemRow, now_ms: i64) {
    if row.appearance.life_time > 0 && row.appearance.life_time - now_ms <= 0 {
        row.appearance = inventory::ItemAppearance::default();
    }
}

/// With `SkillCheckGM` off a GM is skipped entirely. Failures are returned even
/// when `SkillCheckRemove` is off.
fn check_restored_skills(
    data: &GameData,
    c: &CharData,
    skills: SkillBook,
) -> (SkillBook, Vec<(i32, i32)>) {
    if !data.skill_check.enable {
        return (skills, Vec::new());
    }
    let is_gm = data.admin.is_gm(
        data.admin
            .effective_access_level(c.access_level, data.default_access_level),
    );
    if is_gm && !data.skill_check.gm {
        return (skills, Vec::new());
    }
    let race = crate::enums::Race::from_ordinal(c.race);
    let mut illegal: Vec<(i32, i32)> = Vec::new();
    let mut kept = SkillBook::default();
    for (&id, &level) in &skills.0 {
        let excluded = data
            .skill_data
            .get(id, level)
            .is_some_and(|s| s.excluded_from_check);
        let max_level = data.skill_data.max_level(id);
        if excluded
            || data
                .skill_trees
                .is_skill_allowed(c.class_id, race, is_gm, id, level, max_level)
        {
            kept.0.insert(id, level);
            continue;
        }
        illegal.push((id, level));
    }
    illegal.sort_unstable();
    if data.skill_check.remove {
        (kept, illegal)
    } else {
        (skills, illegal)
    }
}

impl PlayerData {
    pub fn restore_reuses(&mut self, c: &CharData, now_tick: u64, now_wallclock_ms: i64) {
        for r in &c.skill_reuses {
            let remaining_ms = r.systime_ms - now_wallclock_ms;
            if remaining_ms <= 10 {
                continue;
            }
            self.reuses.0.insert(
                r.reuse_key,
                SkillReuse {
                    skill_level: r.skill_level,
                    until_tick: now_tick + crate::model::ticks::ms_to_ticks(remaining_ms),
                    total_ms: r.reuse_delay,
                },
            );
        }
    }

    pub fn restore_item_reuses(
        &mut self,
        data: &GameData,
        c: &CharData,
        now_tick: u64,
        now_wallclock_ms: i64,
    ) {
        for r in &c.item_reuses {
            let item = c
                .items
                .iter()
                .find(|i| i.item_id == r.item_id && (i.loc == "INVENTORY" || i.loc == "PAPERDOLL"))
                .or_else(|| {
                    c.items
                        .iter()
                        .find(|i| i.item_id == r.item_id && i.loc == "WAREHOUSE")
                });
            let Some(item) = item else {
                continue;
            };
            let Some(t) = data
                .item_data
                .get(item.item_id)
                .filter(|t| t.reuse_delay > 0)
            else {
                continue;
            };
            let remaining_ms = r.systime_ms - now_wallclock_ms;
            if remaining_ms <= 10 {
                continue;
            }
            self.item_reuses.0.insert(
                item.object_id,
                components::skills::ItemReuse {
                    item_id: item.item_id,
                    until_tick: now_tick + crate::model::ticks::ms_to_ticks(remaining_ms),
                    total_ms: r.reuse_delay,
                    group: t.shared_reuse_group,
                },
            );
        }
    }

    /// A buff's `remaining_time` is relative and frozen while offline, so it is
    /// used as is, unlike a cooldown.
    pub fn restore_buffs(&mut self, c: &CharData) {
        self.pending_buffs.clone_from(&c.skill_buffs);
    }
}

impl Player {
    #[must_use]
    pub fn from_char(data: &GameData, c: &CharData) -> PlayerData {
        // A stored point past a map edge is pulled back inside; the last server
        // position keeps the stored one.
        let (x, y) = crate::model::region::pull_inside_world(c.x, c.y);
        // Every access-level read below must use this promoted value, not the
        // stored one.
        let access_level = data
            .admin
            .effective_access_level(c.access_level, data.default_access_level);
        let t = data
            .player_templates
            .get_or_base(c.class_id, c.base_class_id)
            .cloned()
            .unwrap_or_default();
        let active = (c.class_id != c.base_class_id)
            .then(|| c.subclasses.iter().find(|s| s.class_id == c.class_id))
            .flatten();

        let now_ms = commons::util::now_millis();
        let (wh_rows, rest): (Vec<_>, Vec<_>) = c
            .items
            .iter()
            .cloned()
            .map(|mut r| {
                restore_item_ensoul(data, &mut r);
                restore_item_appearance(&mut r, now_ms);
                r
            })
            .partition(|r| r.loc == "WAREHOUSE");
        let (freight_rows, rest): (Vec<_>, Vec<_>) =
            rest.into_iter().partition(|r| r.loc == "FREIGHT");
        let (pet_rows, inv_rows): (Vec<_>, Vec<_>) = rest
            .into_iter()
            .partition(|r| r.loc == "PET" || r.loc == "PET_EQUIP");
        let warehouse = inventory::Warehouse::from_rows(&wh_rows);
        let freight = inventory::Freight::from_rows(&freight_rows);
        let pet_inventory = inventory::PetInventory::from_rows(&pet_rows);

        let inventory = Inventory::from_rows(&inv_rows);
        let henna_slots = components::skills::HennaSlots::restore_slots(
            &data.hennas,
            &c.hennas,
            &components::player::PlayerVariables(c.variables.iter().cloned().collect()),
            commons::util::now_millis(),
        );
        let henna = components::skills::HennaSlots(henna_slots);
        let hs = data.hennas.stat_sums(&henna_slots);
        // Must stay the same sum as `compose_base_stats`, which later
        // recomputes use.
        let sets = crate::model::armor_sets::set_stat_sums_for(&data.armor_sets, &inventory);
        let mut base_stats = crate::model::stat_finalize::compose_base_stats_from(&t, &hs, &sets);
        let no_mods = StatModifiers::default();
        let level = active.map_or(c.level, |s| s.level);
        let max_hp = calc_max_hp(data, &t, &base_stats, level, Some(&inventory), &no_mods);
        let max_mana = calc_max_mp(data, &t, &base_stats, level, Some(&inventory), &no_mods);
        let max_combat = calc_max_cp(data, &t, &base_stats, level, &no_mods);
        let mut vitals = Vitals {
            max_hp: max_hp.to_i32(),
            cur_hp: c.cur_hp.min(max_hp),
            max_mp: max_mana.to_i32(),
            cur_mp: c.cur_mp.min(max_mana),
            dead: c.cur_hp < 0.5,
        };
        let mut player_vitals = PlayerVitals {
            max_cp: max_combat.to_i32(),
            cur_cp: c.cur_cp.min(max_combat),
        };
        let mut speeds = Speeds {
            run_spd: f64::from(t.base_run_spd),
            walk_spd: f64::from(t.base_walk_spd),
            swim_run_spd: f64::from(t.base_swim_run_spd),
            swim_walk_spd: f64::from(t.base_swim_walk_spd),
            move_multiplier: 1.0,
            base_run_spd: f64::from(t.base_run_spd),
            base_walk_spd: f64::from(t.base_walk_spd),
            base_swim_run_spd: f64::from(t.base_swim_run_spd),
            base_swim_walk_spd: f64::from(t.base_swim_walk_spd),
            running: true,
            swimming: false,
            swamp_multiplier: 1.0,
        };
        // Collision comes from the original class if recorded, else the base
        // class.
        let original_class_id = c
            .variables
            .iter()
            .find(|(k, _)| k == super::ORIGINAL_CLASS_VAR)
            .and_then(|(_, v)| super::class_names::class_id_by_name(v));
        let base_template = data
            .player_templates
            .get(original_class_id.unwrap_or(c.base_class_id))
            .unwrap_or(&t);
        let (radius, height) = base_template.collision(c.sex != 0);
        let collision = Collision { radius, height };
        let player =
            Self::player_from_char(data, c, access_level, active, level, original_class_id);
        let mut combat = CombatStats::default();
        let mut mods = StatModifiers {
            item_elements: crate::model::attributes::ItemElementBase::of(data, &inventory),
            ..StatModifiers::default()
        };
        let mut buffs = Buffs::default();
        player.recalculate_stats(
            data,
            &base_stats,
            &mods,
            &inventory,
            &mut speeds,
            &mut combat,
        );
        let (skills, illegal_skills) = Self::restored_skills(data, c, &inventory);

        let skill_enchants = components::skills::SkillEnchants(c.skill_enchants());
        let mut recipe_book = components::commerce::RecipeBook::default();
        for &list_id in &c.recipe_book {
            if let Some(r) = data.recipes.get(list_id) {
                recipe_book.register(list_id, r.is_dwarven());
            }
        }
        // HP-conditioned passives are judged against the stored HP, so one who
        // logs out low logs in with the bonus up.
        for buff in conditioned_passive_buffs(
            data,
            &skills,
            &[],
            &inventory,
            hp_percent_of(vitals.cur_hp, vitals.max_hp),
            crate::model::game_time::is_night_at(commons::util::now_millis()),
            // No world yet, so only the equipment conditions; enter-world runs
            // the full gate.
            |skill| {
                super::equip_conditions::passive_equipment_gate(skill, &inventory, &data.item_data)
            },
        ) {
            player.apply_buff(
                data,
                &mut base_stats,
                &mut mods,
                &inventory,
                &mut buffs,
                &mut speeds,
                &mut combat,
                buff,
            );
        }
        // Passives add MaxHp/MaxMp/MaxCp, so the vitals must be recomputed
        // after the passive pass.
        vitals.max_hp = calc_max_hp(data, &t, &base_stats, level, Some(&inventory), &mods).to_i32();
        vitals.max_mp = calc_max_mp(data, &t, &base_stats, level, Some(&inventory), &mods).to_i32();
        player_vitals.max_cp = calc_max_cp(data, &t, &base_stats, level, &mods).to_i32();
        vitals.cur_hp = vitals.cur_hp.min(f64::from(vitals.max_hp));
        vitals.cur_mp = vitals.cur_mp.min(f64::from(vitals.max_mp));
        player_vitals.cur_cp = player_vitals.cur_cp.min(f64::from(player_vitals.max_cp));

        let shortcuts = Self::restored_shortcuts(data, c);

        PlayerData {
            player,
            position: Position {
                x,
                y,
                z: c.z,
                heading: c.heading,
            },
            region: RegionCell(crate::model::region::region_of(x, y, c.z)),
            vitals,
            player_vitals,
            base_stats,
            speeds,
            collision,
            combat,
            buffs,
            stat_modifiers: mods,
            inventory,
            warehouse,
            freight,
            skills,
            skill_enchants,
            henna,
            recipe_book,
            class_bank: components::skills::ClassBank {
                effects: c.effects_by_index.clone(),
                dwarven_recipes: c.dwarven_recipes_by_index.clone(),
            },
            variables: components::player::PlayerVariables(c.variables.iter().cloned().collect()),
            account_variables: components::player::AccountVariables(
                c.account_vars.iter().cloned().collect(),
            ),
            daily_missions: components::player::DailyMissionEntries(
                c.daily_missions
                    .iter()
                    .map(|&(id, status, progress, last_completed)| {
                        (
                            id,
                            components::player::MissionEntry {
                                status: components::player::MissionStatus::from_client_id(status),
                                progress,
                                last_completed,
                                recently_completed: false,
                            },
                        )
                    })
                    .collect(),
            ),
            pets: components::summons::PlayerPets(
                c.pets
                    .iter()
                    .map(|p| (p.collar_object_id, p.clone()))
                    .collect(),
            ),
            summons: components::summons::PlayerSummons(c.summons.clone()),
            summon_effects: components::summons::StoredSummonEffects(c.summon_effects.clone()),
            pet_inventory,
            shortcuts: Shortcuts::from_list(shortcuts),
            macros: Macros::from_list(c.macros.clone()),
            friends: components::social::Friends(c.friends.clone()),
            friend_memos: components::social::FriendMemos(c.friend_memos.iter().cloned().collect()),
            premium_items: components::social::PremiumItems(
                c.premium_items
                    .iter()
                    .map(|(num, item_id, count, sender)| {
                        (
                            *num,
                            components::social::PremiumItem {
                                item_id: *item_id,
                                count: *count,
                                sender: sender.clone(),
                            },
                        )
                    })
                    .collect(),
            ),
            contacts: components::social::Contacts(c.contacts.clone()),
            quests: components::social::Quests(c.quests.clone()),
            reuses: Reuses::default(),
            item_reuses: ItemReuses::default(),
            pending_buffs: Vec::new(),
            illegal_skills,
            expertise_penalty: ExpertisePenalty::default(),
            weight_penalty: WeightPenalty::default(),
        }
    }

    fn player_from_char(
        data: &GameData,
        c: &CharData,
        access_level: i32,
        active: Option<&super::SubClass>,
        level: i32,
        original_class_id: Option<i32>,
    ) -> Player {
        let access = data.admin.access_level(access_level);
        let (name_color, title_color) = if access_level != 0 {
            (access.name_color, access.title_color)
        } else {
            (DEFAULT_NAME_COLOR, DEFAULT_TITLE_COLOR)
        };
        let hero_aura = access.is_gm && data.gm.hero_aura;
        Player {
            object_id: c.object_id,
            name: c.name.clone(),
            account: c.account_name.clone(),
            title: c.title.clone(),
            access_level,
            name_color,
            title_color: if c.title_color == APPEARANCE_DEFAULT_TITLE_COLOR {
                title_color
            } else {
                c.title_color
            },
            hero_aura,
            is_noble: c.noble,
            is_exalted: c.noble && c.exalted,
            is_good: c.faction == 1,
            is_evil: c.faction == 2,
            class_index: active.map_or(0, |s| s.class_index),
            subclasses: c.subclasses.clone(),
            skills_by_index: c.skills_by_index.clone(),
            team: 0,
            on_event: false,
            on_solo_event: false,
            registered_on_event: false,
            active_request: None,
            request_expire_tick: 0,
            hennas_by_index: c.hennas_by_index.clone(),
            shortcuts_by_index: c.shortcuts_by_index.clone(),
            base_level: c.level,
            base_exp: c.exp,
            base_sp: c.sp,
            base_vitality_points: c.vitality_points,
            original_class_id,
            fists_class_id: c.class_id,
            is_hero: false,
            true_hero: false,
            visible_name: None,
            tele_mode: crate::enums::AdminTeleportType::Normal,
            blink_active: false,
            last_server_position: (c.x, c.y, c.z),
            cursor_key_movement: false,
            falling_until_tick: 0,
            level,
            class_id: c.class_id,
            base_class_id: c.base_class_id,
            race: super::class_names::race_of_base_class(c.base_class_id, c.race),
            is_female: c.sex != 0,
            exp: active.map_or(c.exp, |s| s.exp),
            sp: active.map_or(c.sp, |s| s.sp),
            reputation: c.reputation,
            pk_kills: c.pk_kills,
            raidboss_points: c.raidboss_points,
            pvp_kills: c.pvp_kills,
            cursed_weapon_equipped_id: 0,
            entered_world: false,
            charges: 0,
            charges_seq: 0,
            souls: 0,
            souls_seq: 0,
            vitality_points: active.map_or(c.vitality_points, |s| s.vitality_points),
            pccafe_points: c.pccafe_points,
            bookmark_slot: c.bookmark_slot,
            bookmarks: c.bookmarks.iter().map(|b| (b.id, b.clone())).collect(),
            prime_points: c.prime_points,
            fame: c.fame,
            rec_have: c.rec_have,
            rec_left: c.rec_left,
            reco_two_hours_given: false,
            reco_give_seq: 0,
            pc_cafe_seq: 0,
            clan_id: c.clan_id,
            clan_privs: c.clan_privs,
            clan_leader: false,
            pledge_class: 0,
            clan_create_expiry_time: c.clan_create_expiry_time,
            clan_join_expiry_time: c.clan_join_expiry_time,
            create_date: c.create_date.clone(),
            power_grade: c.power_grade,
            ally_id: 0,
            siege_state: 0,
            siege_side: 0,
            pledge_type: c.pledge_type,
            lvl_joined_academy: c.lvl_joined_academy,
            apprentice: c.apprentice,
            sponsor: c.sponsor,
            clan_crest_id: 0,
            clan_crest_large_id: 0,
            ally_crest_id: 0,
            face: c.face,
            hair_style: c.hair_style,
            hair_color: c.hair_color,
            cast_seq: 0,
            pending_revive: false,
            lost_exp_on_death: c.lost_exp_on_death,
            online_time: c.online_time,
            online_begin_ms: commons::util::now_millis(),
            last_access: c.last_access,
            revive_request: None,
            summon_request: None,
            pending_pet_collar: None,
            pending_mercenary_ticket: None,
            teleporting: false,
            jailed: false,
            sitting: false,
            selling_buffs: false,
            sell_buff_list: Vec::new(),
            last_petition_gm_name: None,
            snoop_listeners: Vec::new(),
            snooped: Vec::new(),
            gm_hidden: false,
            quest_zone_id: -1,
            charged_shots: 0,
            auto_shots: Vec::new(),
            mount_type: 0,
            mount_npc_id: 0,
            mount_level: 0,
            mount_feed: 0,
            mount_collar_object_id: 0,
            mount_feed_due: 0,
            mount_uses_food: false,
            char_info_pending: false,
            known_relations: rustc_hash::FxHashMap::default(),
            trade_refusal: false,
            transform_id: 0,
            transform_display_id: 0,
            transform_flying: false,
            agathion_id: 0,
            store_type: 0,
            spawn_protect_end_tick: 0,
            teleport_protect_end_tick: 0,
        }
    }

    fn restored_skills(
        data: &GameData,
        c: &CharData,
        inventory: &Inventory,
    ) -> (SkillBook, Vec<(i32, i32)>) {
        // Transform skills are session-only but old rows may hold them: drop
        // them. Only ids no skill tree teaches count, so a learned Aggression
        // 28 is kept though knight stances grant it too.
        let skills = SkillBook(
            c.skills
                .iter()
                // Armor-set skills are session-only: dropped here and
                // re-granted below by the worn set.
                .filter(|&&(id, _, _)| {
                    !data.transforms.is_transform_skill(id)
                        && !data.armor_sets.is_armor_set_skill(id)
                })
                .map(|&(id, lvl, _)| (id, lvl))
                .collect(),
        );
        // The check covers stored rows only: run it before the derived grants
        // (armor set, noble), or it strips them.
        let (skills, illegal_skills) = check_restored_skills(data, c, skills);

        let mut skills = skills;
        for (id, level) in crate::model::armor_sets::granted_skills_for(
            &data.armor_sets,
            inventory,
            &data.appearance,
            c.race,
        ) {
            skills.0.insert(id, level);
        }
        // Noble skills come from the `nobless` column and are never stored.
        // Only the `autoGet` ones are granted here; the rest come back from
        // `restore_dual_skills`.
        if c.noble {
            for &(id, level) in data.skill_trees.noble_skills() {
                if super::DUAL_CLASS_SKILLS.contains(&id) {
                    continue;
                }
                skills.0.insert(id, level);
            }
        }
        (skills, illegal_skills)
    }

    fn restored_shortcuts(data: &GameData, c: &CharData) -> Vec<shortcut::Shortcut> {
        // ITEM shortcuts whose item left the inventory are dropped so the next
        // flush deletes their rows. Only etc items take a shared reuse group;
        // weapons and armor keep -1.
        c.shortcuts
            .iter()
            .filter(|sc| {
                sc.kind != shortcut::ShortcutType::Item
                    || c.items.iter().any(|i| i.object_id == sc.id)
            })
            .map(|sc| {
                let mut sc = *sc;
                if sc.kind == shortcut::ShortcutType::Item
                    && let Some(t) = c
                        .items
                        .iter()
                        .find(|i| i.object_id == sc.id)
                        .and_then(|i| data.item_data.get(i.item_id))
                        .filter(|t| t.kind == crate::item_data::kinds::ItemKind::Etc)
                {
                    sc.shared_reuse_group = t.shared_reuse_group;
                }
                sc
            })
            .collect()
    }

    #[must_use]
    pub fn stale_item_shortcuts(c: &CharData) -> Vec<(i32, i32)> {
        c.shortcuts
            .iter()
            .filter(|sc| {
                sc.kind == shortcut::ShortcutType::Item
                    && !c.items.iter().any(|i| i.object_id == sc.id)
            })
            .map(|sc| (sc.slot, sc.page))
            .collect()
    }
}

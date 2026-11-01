# Tests left red after E1

Part of [PLAN_ESSENCE.md](../PLAN_ESSENCE.md). E1 swapped the datapack and
config. The tests below pin Salvation content: ids, counts, templates, class
chains and html. Each one goes green, or is deleted with the system it
covers, in the milestone listed.

Owners are assigned by module, so a milestone that picks up a module re-reads
each failure before re-baselining it. A test is re-baselined against Essence
Java and its datapack, never against what the port happens to produce.

Recorded at the end of E1 (`cargo nextest run --workspace`): 3800 run,
3515 passed, 285 failed (284 distinct names), 9 skipped.

## E3 (39)

| Module | Tests | Why |
|---|---|---|
| `data::category_data::tests` | 1 | 44 category groups |
| `data::experience::tests` | 2 | the new experience table |
| `data::experience_loss_data::tests` | 1 | the new experience table |
| `data::npc_data::race_tests` | 1 | the playable races |
| `data::player_template::tests` | 2 | the new templates and spawn points |
| `e2e_create` | 1 | creation, then the E4/E5 UserInfo stats block |
| `e2e_create` | 1 | the 22 creatable bases |
| `game_loop::tests::awakening_tests` | 6 | the S8 awakening chain is removed |
| `game_loop::tests::character_config_tests` | 2 | cap 99 and the new experience table |
| `game_loop::tests::ertheia_tests` | 9 | Ertheia is not an Essence race |
| `game_loop::tests::sayune_tests` | 4 | Sayune is removed |
| `game_loop::tests::shadow_weapons_tests` | 9 | Salvation class-chain rewards |

## E4 (9)

| Module | Tests | Why |
|---|---|---|
| `data::option_data::tests` | 1 | refine options (G4) |
| `game_loop::tests::henna_tests` | 6 | henna through the new-henna ex ops (G5) |
| `game_loop::tests::items_tests::augment` | 2 | the Essence RequestRefine flow (G4) |

## E5 (33)

| Module | Tests | Why |
|---|---|---|
| `dashboard_api::items::tests` | 1 | item templates (the item catalog) |
| `data::enchant_data::tests` | 4 | the rewritten enchant tables |
| `data::item_cond::tests` | 2 | item conditions |
| `data::item_data::tests` | 3 | item templates |
| `game_loop::tests::armor_set_tests` | 6 | armor sets and their stats |
| `game_loop::tests::attribute_tests` | 1 | stats and formulas |
| `game_loop::tests::basic_property_tests` | 1 | stats and formulas |
| `game_loop::tests::character_config_tests` | 1 | the rewritten enchant tables |
| `game_loop::tests::crit_damage_tests` | 3 | stats and formulas |
| `game_loop::tests::items_tests::enchant` | 1 | the rewritten enchant tables |
| `game_loop::tests::items_tests::equip` | 1 | equipment stats |
| `game_loop::tests::mana_restore_tests` | 2 | stats and formulas |
| `game_loop::tests::premium_rates_tests` | 3 | rates |
| `game_loop::tests::reduce_current_hp_tests` | 1 | stats and formulas |
| `game_loop::tests::two_handed_tests` | 3 | stats and formulas |

## E6 (14)

| Module | Tests | Why |
|---|---|---|
| `game_loop::tests::first_class_transfer_tests` | 8 | class transfer through the UI packets |
| `game_loop::tests::second_class_transfer_tests` | 3 | class transfer through the UI packets |
| `game_loop::tests::third_class_transfer_tests` | 3 | class transfer through the UI packets |

## E7 (76)

| Module | Tests | Why |
|---|---|---|
| `data::cubic_data::tests` | 1 | cubics |
| `data::skill_data::tests` | 5 | skills |
| `data::skill_expr::tests` | 1 | skills |
| `data::skill_tree::tests` | 5 | the new skill trees |
| `game_loop::tests::abnormal_tests::gates` | 1 | skills |
| `game_loop::tests::abnormal_tests::lifecycle` | 1 | skills |
| `game_loop::tests::abnormal_tests::mastery` | 1 | skills |
| `game_loop::tests::abnormal_tests::pvp` | 1 | skills |
| `game_loop::tests::abnormal_tests::travel` | 1 | skills |
| `game_loop::tests::admin_tests::skills` | 4 | skills |
| `game_loop::tests::admin_tests::transforms` | 4 | transformations |
| `game_loop::tests::affect_tests` | 1 | skills |
| `game_loop::tests::confuse_tests` | 2 | skills |
| `game_loop::tests::cursed_weapon_tests` | 5 | cursed weapons ship off (AllowCursedWeapons = False) |
| `game_loop::tests::effect_level_tests` | 3 | skills |
| `game_loop::tests::effect_scope_tests` | 2 | skills |
| `game_loop::tests::npc_cast_tests` | 1 | skills |
| `game_loop::tests::onhit_tests` | 1 | skills |
| `game_loop::tests::reflect_tests` | 2 | skills |
| `game_loop::tests::resist_tests` | 1 | skills |
| `game_loop::tests::servitor_tests::skills` | 2 | skills |
| `game_loop::tests::skill_condition_narrow_tests` | 1 | skills |
| `game_loop::tests::skill_rate_tests` | 1 | skills |
| `game_loop::tests::skills_tests::buffs` | 2 | skills |
| `game_loop::tests::skills_tests::cast` | 1 | skills |
| `game_loop::tests::skills_tests::charges` | 1 | skills |
| `game_loop::tests::skills_tests::damage` | 3 | skills |
| `game_loop::tests::skills_tests::damage_mods` | 1 | skills |
| `game_loop::tests::skills_tests::debuffs` | 1 | skills |
| `game_loop::tests::skills_tests::learning` | 2 | skills |
| `game_loop::tests::skills_tests::passives` | 9 | skills |
| `game_loop::tests::skills_tests::souls` | 3 | skills |
| `game_loop::tests::skills_tests::targeting` | 2 | skills |
| `game_loop::tests::stealth_tests` | 1 | skills |
| `game_loop::tests::symbol_tests` | 1 | skills |
| `game_loop::tests::trait_damage_tests` | 1 | skills |
| `game_loop::tests::trigger_skill_tests` | 1 | skills |

## E8 (16)

| Module | Tests | Why |
|---|---|---|
| `data::npc_data::clan_tests` | 2 | clan NPC data |
| `data::pledge_skill_tree::tests` | 2 | clan skills |
| `game_loop::tests::clan_hall_tests` | 2 | clan halls |
| `game_loop::tests::ensoul_tests` | 10 | soul crystals on the Essence item ids |

## E9 (12)

| Module | Tests | Why |
|---|---|---|
| `data::pet_data::tests` | 5 | Essence pets |
| `data::teleporter_data::tests` | 1 | the teleport list |
| `game_loop::tests::servitor_tests::feeding` | 1 | Essence pets |
| `game_loop::tests::servitor_tests::pet_summon` | 2 | Essence pets |
| `game_loop::tests::teleport_cmds_tests` | 1 | the teleport list |
| `game_loop::tests::wyvern_tests` | 2 | Essence pets and mounts |

## E12 (84)

| Module | Tests | Why |
|---|---|---|
| `data::admin_data::tests` | 1 | datapack goldens |
| `data::buy_list_data::tests` | 1 | datapack goldens |
| `data::door_data::tests` | 1 | datapack goldens |
| `data::fishing_data::tests` | 1 | datapack goldens |
| `data::htm_cache::tests` | 1 | datapack goldens |
| `data::instance_data::tests` | 1 | datapack goldens |
| `data::item_auction_data::tests` | 1 | datapack goldens |
| `data::karma_loss_data::tests` | 1 | datapack goldens |
| `data::multisell_data::tests` | 2 | datapack goldens |
| `data::npc_data::tests` | 5 | datapack goldens |
| `data::route_data::tests` | 1 | datapack goldens |
| `data::sell_buff_data::tests` | 1 | datapack goldens |
| `data::zone_data::effect_zone_tests` | 1 | datapack goldens |
| `data::zone_data::tests` | 1 | datapack goldens |
| `game_loop::tests::admin_tests::character` | 3 | admin content |
| `game_loop::tests::admin_tests::guard` | 1 | admin content |
| `game_loop::tests::bypass_verb_case_tests` | 2 | html |
| `game_loop::tests::community_board_tests` | 9 | custom board content (buff, multisell, premium ids) |
| `game_loop::tests::cruma_tower_tests` | 3 | AI scripts |
| `game_loop::tests::custom_loader_tests` | 2 | custom datapack overlays |
| `game_loop::tests::friendly_npc_tests` | 2 | AI scripts |
| `game_loop::tests::instance_script_tests` | 5 | instances |
| `game_loop::tests::items_tests::ground` | 2 | content |
| `game_loop::tests::misc_tests` | 1 | content |
| `game_loop::tests::move_type_tests` | 2 | content |
| `game_loop::tests::noble_tests` | 1 | scripts |
| `game_loop::tests::npc_path_tests` | 6 | walker routes |
| `game_loop::tests::npc_regen_tests` | 1 | NPC templates |
| `game_loop::tests::others_scripts_tests` | 9 | AI scripts and html |
| `game_loop::tests::player_actions_tests` | 2 | content |
| `game_loop::tests::quests_tests::high_level` | 1 | quests |
| `game_loop::tests::quests_tests::story` | 4 | quests |
| `game_loop::tests::quests_tests::trials::pet_quest` | 1 | quests |
| `game_loop::tests::quests_tests::tutorial` | 1 | quests |
| `game_loop::tests::raid_curse_tests` | 1 | raid content |
| `game_loop::tests::shop_stock_tests` | 3 | buy lists |
| `game_loop::tests::siege_schedule_tests` | 1 | sieges |
| `game_loop::tests::walker_tests` | 1 | walker routes |
| `model::npc::tests` | 1 | NPC templates |

## geodata (2)

| Module | Tests | Why |
|---|---|---|
| `game_loop::tests::geo_vertical_tests` | 1 | needs the user's geodata |
| `geo::tests` | 1 | needs the user's geodata |


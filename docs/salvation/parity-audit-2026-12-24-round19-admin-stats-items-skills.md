# Parity audit 19: admin — stats, items, skills (admin batch A2)

Java = L2J_Mobius 368d1d560b0, `L2J_Mobius_05.0_Salvation`, `dist/game/data/scripts/handlers/chat/commands/admin/`: `AdminSkill`, `AdminBuffs`, `AdminEffects`, `AdminCreateItem`, `AdminDestroyItems`, `AdminEnchant`, `AdminElement`, `AdminAugment`, `AdminExpSp`, `AdminLevel`, `AdminVitality`, `AdminHeal`, `AdminRes`, `AdminKill`, `AdminInvul`, `AdminHide`, `AdminSuperHaste`, `AdminGmSpeed`, `AdminTransform`, `AdminRide`, `AdminPcCafePoints`, `AdminPrimePoints`, `AdminPremium`, `AdminCamera` (24 files), with the parts of `Player` (`setHiding`, `setPcCafePoints`, `setPrimePoints`), `Skill.applyEffects`, `SkillTreeData` and `config/AdminCommands.xml` they call. Port = `crates/gameserver/src/game_loop/admin/{mod,skills,pledge,effects,flags,items,character,editchar,vitals,teleport,transforms,gm_util,points,premium}.rs`, `data/skill_tree.rs`, `game_loop/combat/death/mod.rs`.
Severity: V = visible in ordinary GM use, M = minor/edge, J = Java's own bug (the port does what Java means).
Outcome: **F** = fixed in this pass (with a test where one could be written); otherwise "Left:" and the reason.

Line numbers are from before the pass. The pass was built and passed clippy; the tests were not run (the main agent runs them after the merge). New tests are in `game_loop/tests/round19_admin_stats_items_skills_tests.rs`.

Kept deviations (user-requested, unchanged): the `//set_vitality` / `//full_vitality` / `//empty_vitality` GM-facing outcome lines (GitHub #8), the ride/mount visual refresh, and `//premium_*` with no account acting on the target's account (GitHub #5).

General: Java's `sendSysMessage` is a plain `sendMessage` on this dist, so every reply below is the port's `send_message` (`S1_2`). A Java `Integer.parseInt` failure caught and echoed with `e.getMessage()` is reproduced as `For input string: "x"`, and a missing token (`NoSuchElementException`, no message) as `null`.

## 1. AdminSkill

1. **V: `//add_skill`, `//remove_skill`, `//setskill`.** Java needs a player target for add/remove, takes one or two tokens, answers "Error: there is no such skill." and ends on the target's skill page; `//setskill` is silent on bad arguments and answers "You added yourself skill NAME(id) level L". The port fell back to the GM, used its own lines and pages. **F** `skills.rs` (add/remove end on `show_char_skills` / `remove_skills_page(0)`).
2. **J: `//remove_skill` left the target's skill bar stale.** Java never sends the target a new `SkillList`. **F** (J, fixed): the target's list is refreshed.
3. **V: `//give_all_skills` / `//give_all_skills_fs`.** Java's `giveAvailableSkills` loop (auto-learn tree, the `_fs` form including forgotten scrolls) and "You gave N skills to NAME". **F** `give_available_skills`, which reuses `rewardSkills`' selection (`death::reward_skill_grants`) with the two flags in place of the config's.
4. **V: `//remove_all_skills`.** Java removes every skill, stops all buffs, tells the player "Admin removed all skills from you." and broadcasts; it does not open the main page. **F**.
5. **V: `//get_skills` / `//reset_skills`.** Java swaps the GM's skills with the target's and back, with its own lines and `YOU_CANNOT_USE_THIS_ON_YOURSELF`; the port only printed. **F** (`AdminSavedSkills` component holds the GM's saved book).
6. **V: the skill browser.** `//skill_list`, `//skill_index`, `//skill_race`, `//skill_class`, `//skill_add_list` pages (race list, class list, the paged add list with `default_pager`), `//remove_skills [page]` (bare does nothing), class names in `%class%`. **F** `skill_list_page`, `skill_race_page`, `skill_class_page`, `skill_add_list_page`, `paged` (`SkillTreeData::complete_entries` made `pub` for the class lists). Java stripes the rows by the absolute index, so the second page starts on the wrong colour (J, fixed: per page).
7. **V: `//show_skills`** resolves the GM's target and shows the class name. **F** `show_char_skills`.
8. **V: `//cast` / `//castnow`.** Bare: Java's two lines; parse failure "Failed casting: For input string: …" plus usage; `//castnow` announces "Admin instant casting". **F**. Left: the port applies the effects; Java runs `doCast` with target-type resolution.
9. **V: `//add_clan_skill <id> <level>`.** Java: usage on a parse failure, no player target → skill page, not the clan leader → `S1_IS_NOT_A_CLAN_LEADER` and the main page, ids 370–391 and levels 1–3 only, "Error: there is no such skill.", then "You gave the Clan Skill: NAME to the clan CLAN.". **F** `pledge.rs add_clan_skill`. Java sends the clan's skill-acquired SM twice (J, fixed: once).
10. Left: `//setskill` persists through the port's `SkillBook` (Java's `addSkill(skill)` without `store` is session-only).

## 2. AdminBuffs

1. **V: `//buff <id> [level]`.** Java needs a creature target (`THAT_IS_AN_INCORRECT_TARGET`, no self fallback), defaults the level to the skill's highest (port: 1), answers "Skill Id and level are not specified." + usage, "Skill with id: X, level: Y not found.", "Admin buffing NAME (id,level)", "Failed buffing: …" + usage. **F** `admin_buff`. Test `buff_needs_a_target_and_reports_like_java`.
2. **V: `//stopbuff <objectId> <skillId>`.** The X buttons of `getbuff_skills.htm` pass an object id; the port read only a skill id on the GM's target. Java stops the effects ("Removed skill ID: N effects from NAME (oid).") and reopens the buff window. **F** `admin_stopbuff` / `show_buffs_of`. Test `stopbuff_takes_an_object_id`.
3. **V: `//stopallbuffs <objectId>`** (confirmDlg): "Removed all effects from NAME (oid)" and the buff window; usage "Usage: //stopallbuffs <objectId>". **F**. Test `stopallbuffs_takes_an_object_id`.
4. **V: `//viewblockedeffects <objectId>`.** Java's built page (Main/Back buttons, "Blocked buff slots:"); the port printed text off the target. **F** moved to `skills.rs`. Test `viewblockedeffects_serves_the_page`. Java's set has no order; the port sorts.
5. **M: `//viewskilleffects` parse failure** is "Failed viewing skill effects: …". **F**.
6. **M: `//removereuse`** with no player target is `THAT_IS_AN_INCORRECT_TARGET` (port: `INVALID_TARGET`). **F**.
7. **V: `//switch_gm_buffs`.** Java swaps the GM special-skill kit (holding 7041 → the aura kit) when `GMGiveSpecialSkills != GMGiveSpecialAuraSkills`, "You have succefully changed to target aura|one special skills."; the port always said "There is nothing to switch.". **F**. Test `switch_gm_buffs_with_equal_options`.
8. Compared and matching: `//getbuffs` pages, `//areacancel`.

## 3. AdminEffects

1. **V: `//para`, `//unpara`, `//bighead`, `//shrinkhead`** fell back to the GM and printed port-only lines. Java needs a creature target (null → empty catch) and says nothing. **F**. Test `bighead_and_para_need_a_target_and_are_silent`.
2. **V: `//setteam`** with nothing selected is Java's usage line; a non-creature is silent; `//setteam_close` reads its radius strictly and skips the GM (`forEachVisibleObjectInRange`); neither nor `//clearteams` prints a line. **F**. Test `setteam_without_a_target_is_the_usage`.
3. **M: `//settargetable`** is silent in Java. **F**.
4. **V: `//setinvis`.** Java tells the GM "You've made NAME invisible|visible." and the target nothing; a non-creature target is `INVALID_TARGET`. The port told the target "Now, you cannot be seen." **F**. Test `setinvis_reports_to_the_gm_only`. Left: NPC invisibility is not modelled.
5. **V: `//ave_abnormal NAME [radius]`.** Java: exact enum name (`valueOf`; anything else is silent), a radius only when exactly one all-digit token follows, "NAME affected by X abnormal visual effect." / "Affected all characters in radius R by X abnormal visual effect.", `NOTHING_HAPPENED` on a non-creature. **F** (the radius sweep now uses the shared `creatures_in_range`, GM excluded). Test `ave_abnormal_reports_java_line`. Left: the radius form reaches players only (the port's admin AVE store is player-side).
6. **M: `//atmosphere`** needs a numeric duration (usage otherwise); `sky` with an unknown state is silent. **F**. Test `atmosphere_needs_a_duration`.
7. **M: `//play_sound`** takes `substring(17)`, the rest of the line. **F**.
8. **M: `//event_trigger`** needs the second token. **F**.
9. **M: `//set_displayeffect`** checks the NPC target before the id. **F**.
10. Compared and matching: `//invis`, `//vis`, `//invis_menu` (gm_menu.htm), `//earthquake`, `//social`, `//effect`, `//playmovie`, `//play_sounds`, the `_menu` re-serve.

## 4. AdminHide, AdminInvul

1. **V: `//hide on|off`.** Java requires the argument ("//hide [on|off]"), answers "Currently, you cannot be seen." / "Currently, you can be seen." for the state already held, and moves silence, invulnerability and invisibility together (`setHiding`). The port only toggled. **F** `admin_hide`; the backlog line (round11-player-c §5.3) is removed. Test `hide_takes_on_or_off`.
2. **V: `//invul`, `//undying`, `//setinvul`, `//setundying`.** Java's lines: "You are now invulnerable." / "undying." / "mortal."; the target versions answer "You must target a player." / "You must target a creature.", tell the target, and tell the GM "You made NAME …". `//undying` re-serves `gm_menu.htm`. **F** `flags.rs`. Test `invul_uses_java_lines`. Left: `//setundying` on NPCs (no NPC undying flag).

## 5. AdminHeal, AdminRes, AdminKill

1. **J: `//heal <radius>` ignored the radius** in Java (it heals around the GM at a fixed range). **F** (J, fixed): the radius is honoured.
2. **M: `//heal` on a dead creature** does nothing (Java's `setCurrentHp` refuses the dead). **F**.
3. **V: `//res`.** Without arguments Java revives any dead target (NPCs too); a player comes back through `doRevive` with the configured HP/MP share and 100 % exp restore; an NPC gets the config share instead of full HP. **F** `res_creature` / `do_revive_with`. Left: dead pets.
4. **M: `//res_monster`**: "Enter a valid radius."; the target is still checked after the sweep. **F**.
5. **V: `//kill <name> <radius>`** kills every creature around that player (GM and friendly NPCs excluded); a bad radius is "Invalid radius.". **F** `kill_sweep`. Test `kill_name_with_a_bad_radius_is_refused`.
6. **J: `//kill_monster`** is `//kill` in Java; the port keeps its non-player meaning (J, fixed, documented).

## 6. AdminExpSp, AdminLevel, AdminVitality

1. **M: `//remove_exp_sp`** parses SP as `int`. **F**. `expsp.htm` `%class%` is the class name.
2. **V: `//add_level` / `//set_level`.** `//add_level` without a player target is silent, "Wrong Number Format" on a bad number; `//set_level` without a target is `THAT_IS_AN_INCORRECT_TARGET`, "You must specify level between 1 and N.", "Removed N exp." / "Added N exp.", then a full heal and broadcast. **F** `change_level`. Test `set_level_needs_a_target_and_reports_exp`. Left: `//add_level` on pets.
3. **M: vitality target lines** are Java's ("Admin set your Vitality points to N", "Admin completly recharged your Vitality", "Admin completly emptied your Vitality"); the GM report lines stay (kept deviation).

## 7. AdminCreateItem, AdminDestroyItems, AdminEnchant, AdminElement, AdminAugment

1. **V: `//create_item <id> [count] [enchant]`.** The enchant token was ignored. **F**: the last created item gets the level (capped under `OverEnchantProtection`); "This item is not enchantable, no enchant applied." Test `create_item_takes_an_enchant`. Java prints that line for an enchant of 0 too (J, fixed: only when one was asked for).
2. **V: `//give_item_target`** is "Invalid target." with no menu; **`//give_item_to_all`** skips the GM, tells each player "Admin spawned N NAME in your inventory.", reports "C players rewarded with NAME", id 0 is "This item doesn't exist.", a non-number is silent. **F**. Test `give_item_to_all_reports_java_lines`.
3. **M: `//create_coin`** goes through `createItem` and `itemcreation.htm`. **F**.
4. **M: `//destroy_items`** printed port-only lines. **F**.
5. **V: `//seteh` … `//setew`.** Java's lines: "Please specify a new enchant value.", "Please specify a valid new enchant value.", "You must set the enchant level to be between 0-127."; a non-player target is `INVALID_TARGET` (none = the GM); an empty slot is silent; non-GM targets are capped under `OverEnchantProtection` ("Maximum enchantment for weapon|accessory|armor items is N."); "Changed enchantment of X's ITEM from A to B." / "Admin has changed the enchantment of your ITEM from A to B."; `enchant.htm` always follows. **F** `set_enchant`.
6. AdminElement: matching. Java throws on a missing attribute (`getAttribute` null); the port shows "None" (J, fixed). AdminAugment: matching.
7. Left: `//delete_item`'s lookup (pre-existing deviation).

## 8. AdminSuperHaste, AdminGmSpeed

1. **V: `//superhaste <level 0-4> [seconds]`.** Java's usage line; level 0 removes the buff; 1–4 apply, a time > 0 overrides the duration. **F** `admin_superhaste`. Test `superhaste_usage`.
2. **M: `//gmspeed`** reply formats the multiplier as Java's double (`2.0`). **F**. Left: the port scales the finished speed instead of setting a base × boost.

## 9. AdminTransform, AdminRide

1. **V: `//transform <id>`.** Java needs a player target (`INVALID_TARGET`), refuses a sitting GM, untransforms an already transformed target on a bare command and otherwise sends `YOU_ALREADY_POLYMORPHED…`, then checks water and mount, takes exactly one numeric token ("Usage: //transform <id>"), and tells the target "Unknown transformation ID: N". **F** `admin_transform`.
2. **M: `//untransform`** acts on the target or the GM and is `INVALID_TARGET` when not transformed. **F**.
3. **M: `//ride_horse` / `//ride_bike` "already polymorphed"** is an SM; **`//unride`** untransforms only for 106/20001, otherwise dismounts. **F**. The mount visual refresh stays (kept deviation).

## 10. AdminPcCafePoints, AdminPrimePoints, AdminPremium, AdminCamera

1. **J: a negative `increase`** maxes the points in Java (`if (count < 0) count = MAX`, meant for overflow). **F** (J, fixed): clamped, floors at 0 (PC café and prime alike).
2. **M: prime `rewardOnline`** skips and does not count a player already at `Integer.MAX_VALUE`. **F**.
3. **J: prime `set` echoes a negative value** that was stored as 0. **F** (J, fixed): the stored value.
4. **M: `//premium_*` with no account and nothing selected** is "Please enter a valid account name." (the port was silent). **F**. Test `premium_info_without_account_or_target`.
5. AdminCamera: matching (round 14 F160 kept).

## Behaviour changes other tests may see

- `//buff`, `//para`, `//bighead`, `//setteam`, `//set_level`, `//transform`, `//add_skill` no longer act on the GM without a target.
- `//stopbuff` / `//stopallbuffs` / `//viewblockedeffects` take an object id; `//hide` needs `on`/`off`.
- Port-only reply lines are gone from `//para`, `//bighead`, `//setteam`, `//clearteams`, `//settargetable`, `//destroy_items`, `//ave_abnormal`.
- `//res` revives a player with the configured share, not full.

## Left

- `//cast` applies effects without `doCast` / target-type resolution.
- `//setskill` persists (Java session-only).
- `//res` on dead pets, `//add_level` on pets, `//setundying` / `//setinvis` on NPCs.
- `//ave_abnormal` radius form reaches players only.
- `//gmspeed` multiplier model.
- `//delete_item` lookup.

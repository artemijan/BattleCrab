# Parity audit 2026-12-24, round 29 backlog: UserInfo masks

Java reference: L2J_Mobius `368d1d560b0`, `L2J_Mobius_05.0_Salvation` (read with `git show`).

Java files: `model/actor/stat/CreatureStat.java` (`recalculateStats`), `model/actor/Creature.java` (`broadcastModifiedStats`, `addSkill`, `removeSkill`, `untransform`), `model/actor/holders/creature/EffectList.java` (`add`, `remove`, `updateEffectList`), `model/itemcontainer/Inventory.java` (`StatsListener`, `ItemSkillsListener`), `model/actor/Player.java` (`useEquippableItem`, `addHenna`, `removeHenna`, `recalcHennaStats`), `model/options/Options.java` (`apply`, `remove`), `model/clan/Clan.java` (`addNewSkill`, `addSkillEffects`, `removeSkill`, `setNewLeader`), `model/residences/AbstractResidence.java` (`giveResidentialSkills`), `network/clientpackets/ability/RequestAcquireAbilityList.java`, `handlers/effecthandlers/NightStatModify.java`.

Port files: `game_loop/stats/passive_skills.rs`, `game_loop/stats/options.rs`, `game_loop/stats/night_stats.rs`, `game_loop/clans/clan_skills.rs`, `game_loop/character/henna.rs`.

Tests: `game_loop/tests/round29_backlog_userinfo_tests.rs`.

Legend: **F** fixed, **C** compared and matches, **Left:** not done, with the reason. V/M/J are the backlog's severities.

## Entries

1. **M** UserInfo partial masks: `broadcastModifiedStats`' per-stat masks are sent for a buff landing and leaving; the other `recalculateStats(true)` paths (passive refreshes, night stats, options, clan and ability skills, equip) still send the full UserInfo — round27-backlog-world-net §4.
   Each path compared against its Java tail:
   - **Passive refreshes — F.** `passive_skills::refresh_conditioned_passives` is the port's `recalculateStats(true)` for a passive set change (equip/unequip listeners, henna dye skills, skill learn and removal, certification, subclass, cursed weapon, admin skill edits, HP-conditioned passives, world-gated passive conditions). It now takes `player_info::stat_snapshot` before the pump and ends in `broadcast_modified_stats` (the masked `UserInfo`, `refreshOverloaded` when a base or weight stat moved, `refreshExpertisePenalty`, the coalesced `CharInfo`), where it sent a full self-only `UserInfo`. When the pump changed nothing it skips the diff, as before. `refresh_conditioned_passives_since(world, oid, before)` is the same for a caller that moved the stats itself first (a dye's or an option's pump buff taken off before the re-pump), so the diff sees that removal too: `henna::revoke_skills` uses it.
   - **Night stats — F.** `NightStatModify.onDayNightChange` runs `recalculateStats(true)` on every bearer. `night_stats::on_day_night_change` snapshots each player before the buff rewrite and the passive re-pump and sends `broadcast_modified_stats` (Shadow Sense's accuracy is the STATS block) instead of the full `UserInfo`.
   - **Options — F.** `Options.apply` / `Options.remove` end in `recalculateStats(true)`. `options::apply_option` and each id of `remove_option_ids` now snapshot first and close with `close_recalculation`: the passive pump when the option grants passive skills, then `broadcast_modified_stats`. Before, an option's own stat buff (an augment's or an enchant option's pAtk, max HP, …) sent nothing at all, and an option with passive skills sent the full `UserInfo` (or, on removal, missed the removed pump buff when the re-pump changed nothing else).
   - **Clan skills — F.** `Clan.addNewSkill`, `addSkillEffects(player)` and `AbstractResidence.giveResidentialSkills` call `addSkill(skill, false)` (→ `recalculateStats(true)`) and `sendSkillList`, with no `broadcastUserInfo` of their own. `clan_skills::refresh_clan_passives` now snapshots, re-pumps and sends `broadcast_modified_stats`, where it sent the full `UserInfo`. The removals already went through `handle_buff_expire` (masked since round 27) and `refresh_world_gated_passives` (masked above).
   - **Clan-leader handover — C.** `Clan.setNewLeader` ends in `exLeader.broadcastUserInfo()` / `newLeader.broadcastUserInfo()`, the full one; `force_new_leader` keeps it.
   - **Ability skills — C.** `RequestAcquireAbilityList`'s 300 ms task runs `recalculateStats(false)` (no broadcast) then `broadcastUserInfo()`, the full one; `ability_learn_done` keeps it.
   - **Equip — C.** `Inventory.StatsListener` / `ItemSkillsListener` run `recalculateStats(true)`, but `Player.useEquippableItem` ends in `broadcastUserInfo()`, the full one, which the port's equip tail (`send_user_info` after `ExUserInfoEquipSlot`) keeps. The passive re-pump inside the equip (robe passives, set skills, options) is now the masked one above, ahead of the full `UserInfo`. Item stats are not in `StatModifiers` (they are read off the paperdoll), so a diff could not see them anyway; the full send is the one that carries them, as in Java.
   - **Level change, transform/untransform — C.** `PlayerStat` level changes and `onTransform` / `onUntransform` / `untransform` end in `broadcastUserInfo()` / `updateUserInfo()`; the port keeps the full one.
   Behaviour change: an `AddSkillBySkill` raise (Unbind 1→2) that moves no stat used to send the full `UserInfo` from the pump; it now sends none. Java's `addSkill` → `recalculateStats(true)` would send its near-full mask, which is the round 27 **J, fixed** diff counting every stat at its reset value; with the fixed diff nothing moved, so nothing is sent. The skill list still goes out.
   Tests `a_passive_pump_sends_only_the_changed_blocks`, `the_night_flip_sends_the_stats_block`, `an_option_sends_the_blocks_it_moves`, `a_clan_passive_sends_only_the_changed_blocks`.

## Behaviour changes other tests may see

- A passive pump that moves a stat now sends a masked `UserInfo` (SLOTS + ENCHANTLEVEL + the moved stats' blocks) and schedules `CharInfo` to onlookers (`char_info_pending`), where it sent the full `UserInfo` to the player only. This includes the robe passives on equip, dye skills, skill learn, clan and residence grants, and the enter-world passive pump.
- Applying or removing an augment / enchant option that moves a stat now sends a masked `UserInfo`; before, an option without passive skills sent none.
- The day/night flip sends a masked `UserInfo` to a Shadow Sense bearer, not the full one.

## Left

- New: the other `recalculateStats(true)` sites not in this line still send the full `UserInfo` where Java's ends in `broadcastModifiedStats` only: the quest attribute item (`Quest.giveItems` with an attribute on a worn item → `items/attributes.rs`), `Creature.removeSkill` outside the passive pump (admin skill removal), and the self-only `send_user_info` after `refresh_expertise_penalty` / `refresh_weight_penalty` (Java's `refreshExpertisePenalty` / `refreshOverloaded` send their own `UserInfo` there, so those may well match; not compared this round).

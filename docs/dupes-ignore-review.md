# `.dupes-ignore.toml` review (round M2, 2026-12-25)

Every entry in `.dupes-ignore.toml` was checked against the groups
`cargo dupes` reports with the ignore list moved aside. Each group was sorted
into one of three kinds: same shape with different data (kept, with a reason
that says what differs), a real copy (removed, one copy kept in the module that
owns it), or stale (no group has that fingerprint any more, so the entry was
deleted).

## Counts

| | Entries |
|---|---|
| Before the review | 852 |
| Stale, deleted | 189 |
| Real copy removed, entry deleted | 10 |
| Re-keyed: a removal changed the group's fingerprint | 2 |
| New: a moved helper now lines up with a different function | 1 |
| Kept, reason checked or rewritten | 651 |
| **After the review** | **654** |

With the ignore list off: 4.57 % exact + 2.54 % near (14,117 + 7,847 lines, 663
groups) before, 4.51 % + 2.55 % (13,918 + 7,868 lines, 654 groups) after.
`cargo dupes check` passes at 0 %.

### Stale entries

189 fingerprints matched no group in the full report, and none in the
`-s` (sub-function) report either. Deleting all 189 still leaves
`cargo dupes check` at 0 %. They were deleted by hand, from that computed list.

`docs/maintainability.md` says `cargo dupes cleanup` "drops ~190 unrelated
entries in this repo". Those were these 189 stale entries, not unrelated ones.
On the reviewed file, `cargo dupes cleanup` finds nothing to remove (tried on a
scratch copy), so it is safe to use again from now on.

## Reason vocabulary

Groups of the same kind now share one reason text:

| Entries | Reason |
|---|---|
| 219 | quest scripts: the same hook shape; each quest has its own NPCs, items, steps and pages |
| 165 | same shape over different components, fields or constants |
| 57 | server packets: the same field layout; each has its own opcode and fields |
| 33 | quest engine: one QuestCtx wrapper or event dispatcher per call; each forwards to its own target |
| 31 | closures of the same shape over different components, fields or values |
| 27 | database: one statement per table or column set; same shape, different SQL and binds |
| 18 | scripts: helpers of the same shape over each script's own ids, zones, pages or state |
| 16 | enum tables: each maps its own enum to its own names or ids |
| 11 | the same few-line component lookup written in place inside different functions; too small to name |
| 7 | quest scripts: the same small hook body in different quests; each ports its own Java script and changes on its own |
| 6 | client packets: readers with the same field layout; each reads its own packet |
| 5 | loaders: one per config or data file; each reads its own file into its own type |
| 3 | database: row-mapping closures, each for its own table and columns |
| 2 | online-player lookups by different fields (character name, account) |

54 entries keep a reason written for that one group (for example "the HP and MP
effect gates: Java's isHpBlocked and isMpBlocked legs"). Those were checked and
kept, minus process notes ("regrouped round 24…", "pre-existing on main",
"read one by one 2026-12-22"). Vague or catch-all reasons were replaced: "same
text over different types, or a small closure repeated in place",
"same-shaped closure over different data", "similar closure over different
data" and the dated "read one by one" text. Two entries are real copies left on
purpose and say so (see below).

## Copies removed

Line numbers are from before the change.

| Copy (removed) | Now |
|---|---|
| `skills/cast/channeling.rs:216` `buff_level` | `skills::effects::maybe_buff_level` (`skills/effects/traits.rs`); its callers in `effects/triggers.rs` (7), `items/item_skills.rs` and the tests use it |
| `skills/limits.rs:63` `held_level` | `maybe_buff_level` |
| `npc/bosses/valakas.rs:194` `regen_level_worn` body | calls `maybe_buff_level(..).unwrap_or(0)` |
| `scripts/ai/areas/hot_springs.rs:28`, `scripts/ai/others/npc_buffers.rs:57`: inline Buffs lookups | `maybe_buff_level` |
| `commerce/sell_buffs.rs:701`, `skills/replace.rs:24`, `automation/use_items.rs:933` `known_level` (SkillBook level) | one `known_level` in `game_loop/skills/mod.rs` |
| `items/handlers.rs:651` `item_is_equipped`, `items/appearance.rs:113` and `items/item_mana.rs:139` `is_equipped` | one `item_is_equipped` in `game_loop/items/mod.rs` |
| `model/inventory.rs:745` `Inventory::set_enchant_level` | `Inventory::set_item_enchant` (doc comments merged) |
| `events/underground_coliseum.rs:89`, `skills/affect.rs:1339` `party_of` | `party::command_channel::party_id_of` |
| `events/underground_coliseum.rs:351` `has_cursed_weapon` | `items::cursed_weapon::is_cursed` |
| `social/couple_action.rs:35`, `items/crystallize.rs:36` `in_store_mode`, `items/attributes.rs:71` `store_mode` | new `commerce::private_store::in_store_mode` |
| `items/conditions.rs:586` `on_event` | `events::tvt::is_on_event` |
| `social/couple_action.rs:64` `teleporting`, `automation/use_items.rs:946` `is_teleporting` | new `helpers::is_teleporting` (`helpers/lookup.rs`) |
| `servitor/feeding.rs:798` `player_for_client` | `helpers::player_of` |
| `admin/skills.rs:1124` `creature_name`, `npc/view.rs:250` `attacker_name` | new `helpers::player_or_npc_name` (`helpers/lookup.rs`) |
| `network/server_packets/quest.rs:291` `play_voice` (same bytes as `play_npc_voice`) | `play_npc_voice`; `QuestCtx::play_voice` sends it |
| `commons/src/util.rs:86` `rnd::get_bound` (same as `rnd::get`, no callers) | deleted |
| `gameserver/src/network/mod.rs:76` and `loginserver/src/metrics.rs:57` `note_inbound_frame` | one `commons::network::traffic::note_inbound_frame`, beside the counters it bumps |

Everything is behaviour-identical: the same component reads, the same packet
bytes, no RNG call added, removed or reordered.

## Left on purpose

- **`combat/spawn_protection.rs:127` `in_peace` repeated `mail::in_peace_zone`.**
  Done in M3: the one copy is `space::zones::in_peace_zone`, both old copies
  are gone and entry `20d8cd5720f184e2` with them. `combat/pvp.rs` `in_peace`
  is *not* a copy: it also counts no-PvP zones.
- **`scripts/ai/bosses/helios.rs` and `scripts/ai/bosses/ramona.rs` `on_damage_received`**
  are the same boss-threat forwarder (only a local's name differs). Reviewed in
  M3 and kept: each is its script's port of Java's own `refreshAiParams`
  override, a trait method; a shared helper would still leave two forwarding
  methods. Entry `f08b67b6f7465553`.
- **11 inline lookups** ("too small to name"): closures such as the
  `Collision` radius read (`servitor/ai.rs`, `combat/damage.rs`,
  `skills/cast/fly.rs`, `automation/play.rs`), "is this NPC alive"
  (`npc/minions.rs`, `bosses/boss_respawn.rs`) and the region-adjacency filter
  in `space/shuttles.rs`/`airships.rs`. Each is one component read inside a
  larger function. The same read is written in place at many more sites below
  the detector's size limit, so naming the few it happens to catch would not
  remove the pattern. This is a judgement call; revisit it if the project
  wants a component-accessor layer.
- **7 identical quest hooks** (for example `on_kill` "cond 1 → 2" in
  `commander_assassination.rs` and `q10417_daimon_the_white_eyed.rs`). They are
  3–5 lines in each quest's own trait impl and port each quest's own Java.
  They do not change together, so sharing them would be an abstraction over a
  pattern, not a copy removal.
- **The long tail.** Small private one-component predicates repeated across
  modules sit under `min_nodes`/`min_lines` (for example 29 inline
  `store_type != 0` checks). Only the copies the detector reports were
  collapsed.

## How to repeat this

```sh
d=$(mktemp -d)
rsync -a --exclude target --exclude .git --exclude .dupes-ignore.toml \
  Cargo.toml dupes.toml crates "$d"/
(cd "$d" && cargo-dupes dupes --format json report) > report.json
```

The JSON is several concatenated values: a stats object, then the exact and the
near groups as arrays. Read it with a `json.JSONDecoder().raw_decode` loop,
then compare the fingerprints with `.dupes-ignore.toml`.

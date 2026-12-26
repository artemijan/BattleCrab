# Scope

What this server leaves out on purpose, so that a missing feature is not taken
for a bug.

It is a **Salvation** server (protocol 140). Content of earlier and later
chronicles is not here, even where Mobius still carries leftovers of it:
territory war, siegable clan halls and Seven Signs, for example.

## Left out

| Feature | Why |
|---|---|
| MariaDB | SQLite by default, or [PostgreSQL](DATABASE.md#postgresql) |
| The Swing server window | The server has no screen |
| Mobius' `tools/` | Not needed to run a server |
| Loading scripts at run time (`//script_load`, `//quest_reload`, `//script_dir`) | Scripts are compiled into the server |
| Forums on the community board | This datapack uses its own board |
| Mobius' `Custom/*.ini` extras that are switched off here, such as offline play and weddings | Only the ones this datapack turns on are built |

Switched off by the configuration, as in Mobius: the prime shop, the PC Café, the
Lucky Game, VIP attendance, the secondary password, `.lang` and
`.changepassword`.

## Quests that cannot be finished

The datapack or the Mobius scripts lack something these need:

| Quest | What is missing |
|---|---|
| 465 | Nothing frees a Fairy Citizen (32923), so no Mark of Friendship is given |
| 482, 483, 10353 | Kyuori, Ende and Rieyi spawn nowhere |
| 10876, 10882, 10883 | No source for the stew, the storybooks and the two bosses |

## Settings with no effect

These keys in `Rates.ini` are read but do nothing yet: `RateInstanceXp`,
`RateInstanceSp`, `RateInstancePartyXp`, `RateInstancePartySp`, and
`BossDropEnable`, `BossDropMinLevel`, `BossDropMaxLevel`, `BossDropList`.

## The level cap

Players and pets stop at level 110. As in Java, `MaximumPlayerLevel` is raised
by one when it is read: level 111 in `experience.xml` only marks where 110 ends.

## Tests that guard this

In `crates/tools/tests/`:

- `deferral_markers_match_the_recorded_inventory` lists every `TODO(<tag>)` in
  the code, today none. It fails when one is added or removed without updating
  the list.
- `persistence_census.rs` lists the tables and columns Java writes and this
  server does not.

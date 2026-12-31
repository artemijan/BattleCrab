# Scenarios for the fake client

`fake-client` logs in over the network like the real client, keeps track of the
world from the packets it gets, and plays a text scenario: one action or
expectation a line. It writes its packet layouts from Java, and every packet it
knows must decode to the last byte, so a malformed one fails the line it
arrived on.

```sh
cargo build --release -p loginserver -p gameserver -p migration -p fake_client
./target/release/fake-client crates/fake_client/scenarios/*.txt
./target/release/fake-client -          # type lines and see what happens
```

Without `--login` it starts servers of its own, on free ports and a throwaway
database, and stops them at the end. A failed run keeps its database and logs;
the run prints where. To play on a server that is already up:
`--login 127.0.0.1:2106 --server-key FINGERPRINT` (the server logs it at its
start), with `--db URL` if a scenario needs a GM.

## Language

`name: action` speaks for another client and stays with it. Quote what has
blanks. An NPC is named by its id or its name; a player by its client name.

| Line | What it does |
|---|---|
| `login NAME [class=N] [female] [gm]` | a new account and character, into the world |
| `relog`, `restart`, `logout` | out and in again by logging out, or through the lobby |
| `move X Y Z` | walks there and waits for the arrival |
| `target WHO`, `untarget` | WHO is an NPC, a client, `self`; a door or a flagpole by its id |
| `talk NPC` | walks up, clicks twice, waits for the window |
| `click TEXT [name=value]` | follows a link by its label or its action, filling edit boxes |
| `bypass CMD` | sends a bypass as it is |
| `attack WHO`, `kill WHO [within=S]` | until the first hit, or the death |
| `cast SKILL`, `learn SKILL LEVEL`, `action ID` | |
| `use`, `drop`, `destroy`, `sell` `ITEM [COUNT]` | a held item, by item id |
| `pickup ITEM`, `buy ITEM COUNT` | the nearest on the ground; from the open shop |
| `say`, `shout TEXT`, `tell WHO TEXT` | |
| `invite WHO`, `join [no]`, `leave` | the party |
| `trade ask WHO`, `yes`, `no`, `add ITEM N`, `done`, `cancel` | |
| `answer yes`, `answer no` | the open question |
| `revive [POINT]` | to the village by default |
| `abort QUEST` | |
| `gm COMMAND` | what a GM types after `//`; `{self}` is the character's object id |
| `raw HEX` | any client packet |
| `wait MS` | |
| `print state`, `html`, `npcs`, `players`, `items`, `ground`, `skills`, `quests`, `buffs`, `events` | |

`expect [not] WHAT [within=MS]` waits up to 5 s for it. A number takes `=`, `!=`,
`<`, `<=`, `>` or `>=`.

- State: `level`, `class`, `hp`, `mp`, `maxhp`, `maxmp`, `exp`, `sp`, `patk`,
  `pdef`, `matk`, `mdef`, `pspd`, `mspd`, `speed`, `dead`, `online`,
  `item ID [N]`, `worn ID`, `enchant ID N`, `skill ID [LEVEL]`, `buff ID`,
  `quest ID [COND]`, `npc ID`, `near X Y Z [DISTANCE]`, `target WHO`,
  `party [WHO]`, `shop [ITEM]`.
- Events since the last action: `html TEXT`, `sm ID [PARAM]`, `say TEXT`,
  `screen TEXT`, `teleport`, `cast SKILL`, `ask`, `packet NAME`.

What it does not check: how anything looks, and the layout of packets it has no
decoder for. It sees those go by (`-v`) and counts them as received.

//! `General.ini` — port of the `GENERAL_CONFIG_FILE` block of `Config.java`,
//! grown per milestone like the other config sections.
//!
//! # Keys parsed by Java and deliberately given no field here
//!
//! Following `config::character`'s convention: a field would imply something
//! consults the key, so these are named in prose instead. Each was checked
//! against the Java tree rather than assumed.
//!
//! * **`LogAutoAnnouncements`** — assigned to a `Config` field that nothing
//!   outside `Config.java` reads.
//! * **`Developer`** — gates `LOGGER.warning` inside seven `catch` blocks in
//!   the admin command handlers ("Heal error: …", "Set reputation error: …").
//!   Every one logs an **exception** thrown by parsing a malformed command;
//!   the port validates its arguments and answers with the same usage message
//!   Java sends after logging, so there is no exception to gate.
//!
//! # Read by Java, blocked on an unported feature
//!
//! * **`BookmarkConsumeItemId`** (20033, "My Teleport Flag") — the item
//!   `Player.teleportBookmarkAdd` spends to save a teleport bookmark. The
//!   bookmark subsystem is not ported: its four client packets arrive on Ex
//!   `0x4E` and nothing here dispatches them, so `ExGetBookMarkInfo` goes out
//!   at login declaring zero slots and no bookmark is ever saved. Unlike the
//!   keys above this one is **not** dead in Java — the datapack does ship the
//!   slot-granting effect and the flag item — so it is listed here rather than
//!   with them, and it lands when the subsystem does.
//!
//! (`CustomTeleportTable` is dead in Java too but *does* have a field below,
//! decided when the loader cluster landed. The two treatments are not a
//! disagreement about the key: a field costs nothing and stops the next audit
//! re-deriving it, while prose keeps the unread count honest. Prefer prose.)

use commons::config::PropertiesParser;

/// `GlobalChat` / `TradeChat` — Java compares the raw string case-insensitively
/// at every use, so an unrecognised value simply matches no branch and the
/// channel goes quiet. [`ChatScope::Off`] is that state, named rather than left
/// as a stray string.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ChatScope {
    /// `ON` — the speaker's map region.
    #[default]
    Region,
    /// `GM` — the region, but only for a GM (`isGM()`).
    GmOnly,
    /// `GLOBAL` — the whole server, behind the flood protector.
    Global,
    /// Anything else: no branch matches and nothing is sent.
    Off,
}

impl ChatScope {
    pub fn parse(raw: &str) -> Self {
        if raw.eq_ignore_ascii_case("on") {
            Self::Region
        } else if raw.eq_ignore_ascii_case("gm") {
            Self::GmOnly
        } else if raw.eq_ignore_ascii_case("global") {
            Self::Global
        } else {
            Self::Off
        }
    }
}

pub const GENERAL_CONFIG_FILE: &str = "config/General.ini";
/// Java's `DevelopmentConfig`: the developer switches and packet trace.
pub const DEVELOPMENT_CONFIG_FILE: &str = "config/Development.ini";
/// Java's `IdManagerConfig`.
pub const ID_MANAGER_CONFIG_FILE: &str = "config/IdManager.ini";

/// The GM login-state settings applied in `EnterWorld.runImpl` plus the hero
/// aura toggle read by CharInfo/UserInfo (`Config.GM_*`).
#[derive(Debug, Clone, Default)]
pub struct GeneralConfig {
    /// `GMHeroAura`: give GMs the Hero glow on login (CharInfo/UserInfo hero
    /// byte = `isHero() || (isGM() && GMHeroAura)`).
    pub gm_hero_aura: bool,
    /// `StoryQuestRewardBuff` (dist **True**): `Quest.giveStoryQuestReward`
    /// casts the story-quest buff (27580) on the player.
    pub story_quest_reward_buff: bool,
    /// `GMStartupBuilderHide`: hide the GM on login (retail builder default).
    /// When set, Java **skips** the invul/invis/silence/diet block below.
    pub gm_startup_builder_hide: bool,
    /// `GMStartupInvulnerable`: auto-set invulnerable on login.
    pub gm_startup_invulnerable: bool,
    /// `GMStartupInvisible`: auto-set invisible on login (also applied at
    /// char-select, matching `CharacterSelect.java`).
    pub gm_startup_invisible: bool,
    /// `GMStartupSilence`: auto-enable silence (whisper block) on login.
    pub gm_startup_silence: bool,
    /// `GMStartupAutoList`: register the GM in the visible GM list on login
    /// (vs. hidden). Drives the `addGm` hidden flag.
    /// `AllowWear` (True here) — whether the try-on shop works at all.
    pub allow_wear: bool,
    /// `WearDelay` (5 s) — how long a previewed outfit stays on before the
    /// server tells the client to drop it.
    pub wear_delay: i32,
    /// `WearPrice` (10 adena) — charged **per previewed slot**, not per
    /// request.
    pub wear_price: i32,
    pub gm_startup_auto_list: bool,
    /// `GMStartupDietMode`: auto-enable diet mode (no weight overload) on login.
    pub gm_startup_diet_mode: bool,
    /// `GMGiveSpecialSkills` / `GMGiveSpecialAuraSkills`: grant the GM
    /// convenience kits at enter-world (`SkillTreeData.addSkills`). Read by
    /// `admin::flags`; the skills are session-only and filtered out of the
    /// persistence flush.
    pub gm_give_special_skills: bool,
    pub gm_give_special_aura_skills: bool,

    // --- Ground-item auto-destroy (`ItemsAutoDestroyTaskManager`) ---
    /// `AutoDestroyDroppedItemAfter` (seconds): how long a dropped ground item
    /// lies before auto-destroying. `0` = never (Java code default). Applies to
    /// NPC drops unconditionally and to player drops only when
    /// [`Self::destroy_dropped_player_item`] is set.
    pub autodestroy_item_after: u64,
    /// `AutoDestroyHerbTime` (seconds, **60** here): the same clock for herbs —
    /// items with `ex_immediate_effect`, which are consumed by walking over
    /// them. A tenth of the ordinary 600 s, because a battlefield would
    /// otherwise be carpeted in them. Gated **independently** of
    /// `AutoDestroyDroppedItemAfter`: Java schedules a herb whenever *this* is
    /// non-zero, even with the ordinary destroyer switched off.
    pub herb_auto_destroy_time: u64,
    /// `DestroyPlayerDroppedItem`: whether **player**-dropped items are subject
    /// to auto-destroy at all. Java default `false` (and the dist value) — so a
    /// player's drop persists until pickup/restart, unlike an NPC drop.
    pub destroy_dropped_player_item: bool,
    /// `DestroyEquipableItem`: extends [`Self::destroy_dropped_player_item`] to
    /// equipable player drops (weapons/armor). When false, only non-equipable
    /// player drops auto-destroy.
    pub destroy_equipable_player_item: bool,
    /// `ListOfProtectedItems`: item ids never auto-destroyed on the ground
    /// (dist ships `0`, a non-existent id ⇒ effectively empty).
    pub protected_items: Vec<i32>,
    /// `JailDisableTransaction` (dist `False`): whether a jailed character is
    /// barred from item transactions — `RequestDropItem` refuses while it is
    /// on. Java's own default is `false` too, so nothing changes unless an
    /// operator turns it on.
    pub jail_disable_transaction: bool,
    /// `JailDisableChat` (dist `True`): a jailed non-GM is refused chat.
    ///
    /// **Only the world-chat branch consumes this today.** Java gates two
    /// places on it: `ChatWorld.handleChat` (ported) and `Say2`'s own guard
    /// over WHISPER/SHOUT/TRADE/HERO_VOICE, which this port has never had —
    /// ported 2026-08-07 alongside the olympiad gate beside it, so both
    /// call sites now consume this key.
    pub jail_disable_chat: bool,

    /// `AllowWater` (dist `True`): whether swimming can drown you. Java gates
    /// only `Player.checkWaterState()` on it inside `revalidateZone` — the
    /// swim-speed switch in `WaterZone.onEnter` is unconditional, so turning
    /// this off makes water slow but harmless, not inert.
    pub allow_water: bool,

    // --- Developer switches and packet tracing (`Development.ini`, Java
    // `DevelopmentConfig`), then the region grid ---
    /// `NoSpawns` (dist **False**) — boot with **no NPC spawns**. Java
    /// returns early from both `SpawnData.load` and `DatabaseSpawnManager.load`.
    pub no_spawns: bool,
    /// `ShowScriptLoadInLogs` (dist **False**) — log one line per registered
    /// **script**, `ScriptManager.addScript`'s half of the pair.
    ///
    /// Not a synonym for [`Self::show_quest_load_in_logs`]: Java's
    /// `Quest(int questId)` registers as a quest when the id is positive and
    /// as a script otherwise, so this one covers the AI and event classes —
    /// which are exactly the scripts an id-keyed listing cannot show.
    pub show_script_load_in_logs: bool,
    /// `DebugClientPackets` (dist **True**) — trace every inbound base packet.
    /// Java names the packet *class*; the port has no per-packet type and logs
    /// the opcode instead — see `dispatch::client_packet_trace_line`.
    pub debug_client_packets: bool,
    /// `DebugExClientPackets` (dist **True**) — the same for `0xD0` extended
    /// packets.
    pub debug_ex_client_packets: bool,
    /// `DebugServerPackets` (dist **True**) — trace outbound packets.
    pub debug_server_packets: bool,
    /// `DebugUnknownPackets` (dist **True**) — trace an opcode with no handler.
    ///
    /// Java nests it *inside* the two client-packet switches — `if
    /// (DEBUG_CLIENT_PACKETS) { … else if (DEBUG_UNKNOWN_PACKETS) … }` — so with
    /// tracing off the unknown-packet line never runs either, whatever this
    /// says.
    ///
    /// The port keeps its own unconditional `error!` for an unhandled opcode
    /// **as a deliberate deviation**: it is the only signal that a client is
    /// sending something the server cannot serve, and measured-gaps row 15 was
    /// derived from exactly those lines. Gating it behind a key that is
    /// effectively off would have hidden that work.
    pub debug_unknown_packets: bool,
    /// `ExcludedPacketList` (dist **empty**) — comma-separated entries the
    /// trace skips, trimmed as Java trims them. Matched against the same text
    /// the trace prints, so here that is `0x49` / `0xD0:0x005F` rather than
    /// Java's `Say2` — the deviation is on `client_packet_trace_line`.
    pub excluded_packets: Vec<String>,
    /// `GridsAlwaysOn` (dist **False**) — keep every world region active, so
    /// NPC AI runs everywhere regardless of where players are.
    pub grids_always_on: bool,
    /// `GridNeighborTurnOnTime` (dist **1**, seconds) — how long after a player
    /// arrives before the *neighbouring* regions wake. The player's own region
    /// activates immediately.
    pub grid_neighbor_turn_on_secs: i32,
    /// `GridNeighborTurnOffTime` (dist **90**, seconds) — how long a region
    /// stays awake after the last player leaves its neighbourhood.
    ///
    /// This is hysteresis, and the port had none: it recomputed the active set
    /// from player positions every tick, so an NPC walking home after losing
    /// its target froze the moment the player moved two cells away. Java keeps
    /// it thinking for another 90 seconds.
    pub grid_neighbor_turn_off_secs: i32,
    /// `ShowServerNews` (dist **False**) — show `html/servnews.htm` at login.
    /// Java's `else if` after the clan notice, so a player with a clan notice
    /// never sees it regardless.
    pub show_server_news: bool,

    // --- Instances and zones ---
    /// `PeaceZoneMode` (dist **0**) — three modes, not a flag:
    ///
    /// * **0** — peace zones always apply.
    /// * **1** — a player with a non-zero siege state is exempt *on entry*, so
    ///   siege participants can fight inside a town under siege.
    /// * **2** — the `PEACE` flag is never set at all; peace zones are off.
    ///
    /// Java applies the same three branches in `PeaceZone` **and** `NoPvPZone`.
    /// Note mode 1 is checked only in `onEnter`: a player whose siege state
    /// changes while standing in the zone keeps whatever flag they entered
    /// with, which is Java's behaviour and not an oversight to tidy.
    pub peace_zone_mode: i32,
    /// `JailIsPvp` (dist **False**) — whether the GM prison is also a PvP zone.
    /// Java sets `ZoneId.PVP` on entry and sends "you have entered a combat
    /// zone", clearing both on exit.
    pub jail_is_pvp: bool,
    /// `EjectDeadPlayerTime` (dist **1**, minutes) — how long a corpse may lie
    /// in an instance before being expelled. `0` disables the eject.
    ///
    /// It is the **default** for `InstanceTemplate.ejectTime`, overridable per
    /// template — and no instance on this dist overrides it, so all six use the
    /// configured minute.
    pub eject_dead_player_time_min: i32,
    /// `DefaultFinishTime` (dist **5**, minutes) — the delay
    /// `Instance.finishInstance()` uses when called without one.
    ///
    /// **No consumer here, and none in the datapack either.** Java's only
    /// no-arg caller is `AbstractInstance.finishInstance(Player)`, a protected
    /// helper of the script framework that **no script on this dist calls**.
    /// The port's instances end through the empty-destroy timer or an explicit
    /// `destroy`, so there is no "finish" state for the delay to apply to.
    pub instance_finish_time_min: i32,
    /// `RestorePlayerInstance` (dist **True**) — whether logging out inside an
    /// instance puts you back in it on your next login, rather than at the
    /// instance's exit location.
    pub restore_player_instance: bool,

    /// `BlueTeamAbnormalEffect` / `RedTeamAbnormalEffect` (dist
    /// `H_B_SPIRITWIND_AVE` / `VP_KEEP`) as client ids: with both set, a
    /// creature on a team shows the colour as an abnormal visual effect
    /// instead of the TEAM byte. An empty value disables it.
    pub blue_team_abnormal_effect: Option<i16>,
    pub red_team_abnormal_effect: Option<i16>,
    // --- Quests ---
    /// `OrderQuestListByQuestId` (dist **True**) — sort the NPC's quest-choice
    /// window by quest id. Java builds a `TreeMap` keyed by id, so it also
    /// **de-duplicates**: two scripts sharing an id would collapse to one.
    pub order_quest_list_by_quest_id: bool,
    /// `AutoDeleteInvalidQuestData` (dist **False**) — what to do with a
    /// `character_quests` row naming a quest the server no longer has.
    ///
    /// Java drops it from memory either way (`q == null` → `continue`); the key
    /// only decides whether the **row** is also deleted. The port used to keep
    /// such rows in the live component and write them straight back, so a
    /// renamed or removed quest left a phantom `QuestState` that outlived every
    /// restart.
    pub auto_delete_invalid_quest_data: bool,
    /// `NoQuests` (`Development.ini`, dist **False**) — a developer switch that
    /// starts the server with **no quests registered at all**.
    pub no_quests: bool,
    /// `ShowQuestLoadInLogs` (`Development.ini`, dist **False**) — log every
    /// quest as `ScriptManager` registers it, rather than only the total.
    pub show_quest_load_in_logs: bool,

    // --- Feature gates: subsystems an operator can switch off wholesale ---
    /// `AllowWarehouse` (dist **True**) — the private and clan warehouse
    /// bypasses (`WithdrawP`/`DepositP`/`WithdrawC`/`DepositC`). Java refuses
    /// the *bypass* rather than hiding the button, so with it off the keeper
    /// still offers the link and it does nothing.
    pub allow_warehouse: bool,
    /// `AllowRefund` (dist **True**) — the merchant refund tab. Two Java sites:
    /// `RequestSellItem` only files the sold stack into the refund list when
    /// this is on, and `Player.hasRefund()` gates the tab itself.
    pub allow_refund: bool,
    /// `AllowFishing` (dist **True**) — gates *casting*, and Java pairs it with
    /// `!isGM()` so a GM can still fish with it off.
    pub allow_fishing: bool,
    /// `AllowBoat` (dist **True**) — whether `BoatManager` loads its docks at
    /// all. Off means no boats exist, not that they stop moving.
    pub allow_boat: bool,
    /// `BoatBroadcastRadius` (dist **20000**) — how near a dock a player must
    /// be to receive a boat's departure/arrival packets.
    pub boat_broadcast_radius: i32,
    /// `AllowCursedWeapons` (dist **True**) — whether `CursedWeaponsManager`
    /// loads. Off disables the whole subsystem: no drops, no transfers.
    pub allow_cursed_weapons: bool,
    /// `AllowDiscardItem` (dist **True**) — whether `RequestDropItem` works at
    /// all, exempting a GM.
    pub allow_discard_item: bool,
    /// `TradeChat` (dist **`ON`**) and `GlobalChat` (dist **`ON`**) — where
    /// Trade and Shout go. Three values each, and they are not on/off:
    ///
    /// * `on` — the speaker's **map region** only.
    /// * `gm` — the same, but only for a GM; everyone
    ///   else falls through to the `global` test and, failing that, is dropped
    ///   silently.
    /// * `global` — the whole server, behind the global-chat flood protector.
    ///
    /// So "off" is spelled by setting something that matches no branch, and the
    /// line then vanishes with no message — Java's own shape.
    pub trade_chat: ChatScope,
    pub global_chat: ChatScope,
    /// `MinimumChatLevel` (dist **0**) — the level below which General, Shout
    /// and Whisper are refused, each with its own system message. A GM is
    /// exempt. Inert at 0.
    pub minimum_chat_level: i32,

    // --- Datapack `custom/` overlays and the HTML loader ---
    /// `CustomNpcData` (dist **True**) — also parse `stats/npcs/custom/`.
    ///
    /// The port read that directory nowhere, so 14 templates were missing —
    /// including the TvT event manager, which made `//event_start TvT` spawn
    /// no NPC at all.
    pub custom_npc_data: bool,
    /// `CustomSkillsLoad` (dist **True**) — `stats/skills/custom/`, one file
    /// here (`tvt_event.xml`, Ghost Walking 100000).
    pub custom_skills_load: bool,
    /// `CustomItemsLoad` (dist **True**) — `stats/items/custom/`, which this
    /// dist does not ship. Inert, and wired anyway.
    pub custom_items_load: bool,
    /// `CustomMultisellLoad` (dist **True**) — `multisell/custom/`, the
    /// `6000xx` community-board shop lists.
    pub custom_multisell_load: bool,
    /// `CustomBuyListLoad` (dist **True**) — `buylists/custom/`, the 143
    /// GM-shop lists.
    pub custom_buylist_load: bool,
    /// `AltBirthdayGift` (dist **7541**) — the item mailed to a character on
    /// the anniversary of its creation (Java `TaskBirthday`).
    pub alt_birthday_gift: i32,
    /// `AltBirthdayMailSubject` — the gift mail's subject line.
    pub alt_birthday_mail_subject: String,
    /// `AltBirthdayMailText` — its body, with Java's two substitutions:
    /// `$c1` is the character's name and `$s1` its age in years.
    pub alt_birthday_mail_text: String,
    /// `SubjugationTopicHeader` — the weekly purge reward mail's subject.
    pub subjugation_topic_header: String,
    /// `SubjugationTopicBody` — its body.
    pub subjugation_topic_body: String,
    /// `CorrectPrices` (dist **True**) — never let a shop sell below the
    /// item's own sell value. Java applies it in **two** loaders: `BuyListData`
    /// floors an npc-served product's price at `referencePrice / 2`, and
    /// `MultisellData` raises a single-adena-ingredient entry's cost to the
    /// total sell value of what it hands out. Read by both here through
    /// [`crate::data::DataOptions`], since it decides how the catalogue parses.
    pub correct_prices: bool,
    /// `HtmCache` (dist **True**, an operator deviation — upstream ships
    /// False; Java default `true`) — whether every `data/` html is loaded at
    /// boot. True keeps dialog opens off the disk entirely; the cache is then
    /// the existence oracle, so a file added after boot is invisible until
    /// `//reload html`. False is Java's lazy branch: read on first request,
    /// remember the hit. See `data::htm_cache`.
    pub htm_cache: bool,
    /// `CheckHtmlEncoding` (dist **True**) — warn at load when an html file is
    /// not pure ASCII. Diagnostics only; Java exempts `data/lang`.
    pub check_html_encoding: bool,
    /// `HtmlActionCacheDebug` (`Development.ini`, dist **False**) — verbose logging inside Java's
    /// `Util` html-action cache.
    ///
    /// Read by nothing in Java outside `Config`, as here: the cache itself is
    /// `game_loop::client::html_actions`.
    pub html_action_cache_debug: bool,

    // --- Ground-item persistence and the item write path ---
    /// `SaveDroppedItem` (dist **False**, Java default `false`) — persist items
    /// lying on the ground to `itemsonground`, so a restart does not swallow
    /// them. Off here, which is why the table has sat empty since the baseline
    /// migration created it.
    pub save_dropped_item: bool,
    /// `SaveDroppedItemInterval` (dist **60**, Java default 60) — **minutes**
    /// between full rewrites of that table. Java multiplies by 60000 at parse
    /// time; the port keeps minutes here and converts at the scheduler, so the
    /// unit in the field matches the unit in the ini.
    pub save_dropped_item_interval_minutes: i32,
    /// `EmptyDroppedItemTableAfterLoad` (dist **False**) — truncate
    /// `itemsonground` immediately after loading it, so the rows are consumed
    /// exactly once.
    pub empty_dropped_item_table_after_load: bool,
    /// `ClearDroppedItemTable` (dist **False**) — truncate at boot when
    /// [`Self::save_dropped_item`] is **off**. Java's comment: *"may want to
    /// delete all items previously stored to avoid add old items on
    /// reactivate"* — it stops a table written during an earlier
    /// `SaveDroppedItem = True` era from resurrecting when the key is turned
    /// back on.
    pub clear_dropped_item_table: bool,
    /// `DestroyAllItems` (dist **False**, Java default `false`) — when **on**,
    /// `RequestDestroyItem` skips its whole refusal gate: undestroyable items
    /// and cursed weapons alike can be deleted. Off here, so the gate applies,
    /// and a GM is exempt from the undestroyable half **but not** from the
    /// cursed-weapon half.
    pub destroy_all_items: bool,
    /// `MultipleItemDrop` (dist **True**, Java default `true`) — a
    /// non-stackable item added in quantity becomes *N instances of 1* rather
    /// than one instance of N.
    ///
    /// Java's loop `break`s early when this is off, which does **not** produce
    /// one instance of N — it produces **one instance of 1, silently dropping
    /// the rest**. Ported as written; see `items::inventory`.
    pub multiple_item_drop: bool,
    /// `UpdateItemsOnCharStore` (dist **True**, Java default `false`) — whether
    /// the periodic character save also writes the inventory, warehouse and
    /// freight. The port's save is a single transaction over all of it, so this
    /// selects whether the item half is included.
    pub update_items_on_char_store: bool,
    /// `DatabaseCleanUp` (`IdManager.ini`, dist **True**, Java default `true`) — delete orphaned
    /// rows at boot: every child table whose owning character, clan, item or
    /// forum is gone. Java runs 50 statements over 43 tables in `IdManager`;
    /// all 43 exist in this schema.
    pub database_clean_up: bool,
    /// `FirstObjectId` / `LastObjectId` (`IdManager.ini`): the range object
    /// ids are handed out from, inclusive at both ends. Java's
    /// `InitialCapacity` and the two `Resize*` keys size its free-id
    /// `BitSet`, which the port's counter does not have.
    pub first_object_id: i32,
    pub last_object_id: i32,
    /// `LazyItemsUpdate` (dist **False**, Java default `false`) — in Java,
    /// whether an item row is written on *every* change or only when something
    /// forces it.
    ///
    /// **No consumer here, and it cannot have one as things stand.** The port
    /// is memory-first by design: item state lives in components and reaches
    /// the database through the periodic flush and the logout store, so there
    /// is no per-change write for this key to make lazy. Turning it on in Java
    /// makes that engine behave more like this one; turning it off cannot make
    /// this one behave like that. Carried so the key is accounted for rather
    /// than looking unexamined.
    pub lazy_items_update: bool,
    /// `ClanVariablesStoreInterval` (dist **15** minutes) — how often
    /// `clan_variables` is flushed (0 = only at the daily reset and at
    /// shutdown). Its keys are the clan bonus's (`HUNTING_POINTS`,
    /// `MAX_ONLINE_MEMBERS` and their `PREVIOUS_*`).
    pub clan_variables_store_interval_minutes: i32,

    /// `GMSkillRestriction` (dist **True**, Java default `false`) — whether a
    /// GM is **still** bound by a skill's conditions.
    ///
    /// Java: `if (isFakePlayer() || (isGM() && !Config.GM_SKILL_RESTRICTION))
    /// return true;` — so **True, the dist value, restricts**: being a GM
    /// stops exempting them. The port used to
    /// let every GM skip every skill condition unconditionally, behind a
    /// comment asserting this key was off.
    pub gm_skill_restriction: bool,
    /// `GMItemRestriction` (dist **True**, Java default `false`) — whether a
    /// GM is put back under the item conditions `isGM()` otherwise bypasses.
    ///
    /// Read by [`crate::game_loop::items::check_condition`], the first branch
    /// of `ItemTemplate.checkCondition`. This key is what *found* that
    /// function: it was carried here with no consumer, because the port did
    /// not evaluate item conditions at all, and the note explaining why became
    /// the measured gap the conditions were ported to close. At the shipped
    /// **True** the exemption is inert — a GM obeys `<cond>` like anyone else.
    pub gm_item_restriction: bool,
    /// `GMTradeRestrictedItems` (dist **False**, Java default `false`) —
    /// whether a GM may drop, trade and store items the datapack
    /// marks untradeable or quest-bound. Four Java sites read it: the drop
    /// gate, the quest-item drop gate, `TradeStart`'s item list and
    /// `TradeList.addItem`.
    pub gm_trade_restricted_items: bool,
    /// `GMRestartFighting` (dist **True**, Java default `true`) — whether a GM
    /// may restart or log out while the attack stance is up
    /// (`Player.canLogout`). The one key in this family that *grants* rather
    /// than restricts.
    pub gm_restart_fighting: bool,
    /// `GMShowAnnouncerName` (dist **False**, Java default `false`) — append
    /// ` [GmName]` to a `//announce`. `//announce_screen` is deliberately
    /// exempt in Java, and so is the port.
    pub gm_announcer_name: bool,
    /// `GMDebugHtmlPaths` (dist **True**, Java default `true`) — send a GM the
    /// path of every HTML the server serves them (`HtmCache.getHtm`), as a
    /// plain chat line. A GM tool: it is how you find which file a dialog came
    /// from without grepping the datapack.
    pub gm_debug_html_paths: bool,
    /// `UseSuperHasteAsGMSpeed` (dist **False**, Java default `false`) —
    /// `//gmspeed <n>` forwards to `//superhaste <n>` instead of applying a
    /// run-speed multiplier. Java calls it a "rollback feature for old custom
    /// way, in order to make everyone happy".
    pub use_super_haste_as_gm_speed: bool,
    /// `DefaultAccessLevel` (dist **0**, Java default `0`) — the access level a
    /// character resolving to 0 is promoted to. Java applies it in
    /// `Player.setAccessLevel` behind a `> 0` guard, so **0 means "no
    /// promotion"** rather than "promote everyone to 0"; an operator setting it
    /// to a GM tier makes every character on the server a GM, which is why the
    /// guard is the whole feature.
    pub default_access_level: i32,
    /// `OnlyGMItemsFree` (dist **True**, Java default `true`) — a buy-list row
    /// priced at 0 is refused (and punished) for anyone who is not a GM. The
    /// port had this hard-coded to the dist's behaviour behind a comment
    /// naming the key; the field is what makes an operator's `False` mean
    /// something.
    pub only_gm_items_free: bool,
    /// `ServerGMOnly` (dist **False**, Java default `false`) — whether the
    /// server registers with the login server as GM-only at startup, and what
    /// the status returns to after a cancelled shutdown. `//server_gm_only` /
    /// `//server_all` flip it at runtime, in Java by assigning the config field
    /// itself.
    pub server_gm_only: bool,

    /// `SkillCheckEnable` (dist **True**, Java default `false`) — whether
    /// `restoreSkills` validates every row it reads out of `character_skills`
    /// against the skill trees. A row that fails is an illegal skill: it was
    /// never learnable by this class, so it arrived through a bug, a
    /// hand-edited database or an exploit.
    pub skill_check_enable: bool,
    /// `SkillCheckRemove` (dist **True**, Java default `false`) — whether a
    /// failing row is *removed* as well as reported. With it off the check is
    /// a pure audit.
    pub skill_check_remove: bool,
    /// `SkillCheckGM` (dist **False**, Java default `true`) — whether the check
    /// also applies to a GM. Java's guard reads
    /// `(!isGM() || Config.SKILL_CHECK_GM)`, so **False here exempts** a GM. Note the inversion: the key
    /// reads like "check GMs too", and that is exactly what it means — off, so
    /// they are skipped.
    pub skill_check_gm: bool,

    /// `EnableFallingDamage` (dist `True`) — whether a fall costs HP.
    /// Java reads it in exactly one place, `Formulas.calcFallDam`, which
    /// returns 0 when it is off; `Player.isFalling` still runs, so the
    /// position-validation suppression and the client re-grounding survive a
    /// server with damage disabled. Java's code default is `true`.
    pub enable_falling_damage: bool,

    /// `AllowManor`: whether the castle manor (seed sowing / crop harvest) runs.
    /// The dist ships `False`; the manor data + packets exist regardless so the
    /// feature works the moment an operator enables it.
    pub allow_manor: bool,
    /// `AltManorSaveAllActions`: persist every manor setup change immediately.
    /// `False` on this dist, in which case the setup is written by the periodic
    /// autosave every [`alt_manor_save_period_rate`] hours and again on
    /// shutdown — exactly Java's two branches in `CastleManorManager.load` and
    /// `Shutdown`.
    ///
    /// [`alt_manor_save_period_rate`]: General::alt_manor_save_period_rate
    pub alt_manor_save_all_actions: bool,
    /// `AltManorSavePeriodRate` (hours, dist 2) — the autosave interval used
    /// when `AltManorSaveAllActions` is off. Java schedules it at that rate
    /// both for the initial delay and the period.
    pub alt_manor_save_period_rate: i32,
    /// `AltManorRefreshTime` (hour, dist 20) — when the daily manor cycle rolls:
    /// the `APPROVED → MAINTENANCE` change (production rollover) fires at
    /// `refresh_time:refresh_min`.
    pub alt_manor_refresh_time: i32,
    /// `AltManorRefreshMin` (minute, dist 0).
    pub alt_manor_refresh_min: i32,
    /// `AltManorMaintenanceMin` (dist 6) — the maintenance window length; the
    /// `MAINTENANCE → MODIFIABLE` change fires at
    /// `refresh_time:(refresh_min + maintenance_min)`.
    pub alt_manor_maintenance_min: i32,
    /// `AltManorApproveTime` (hour, dist 4) — when the owner's edit window
    /// closes: the `MODIFIABLE → APPROVED` change fires at
    /// `approve_time:approve_min`.
    pub alt_manor_approve_time: i32,
    /// `AltManorApproveMin` (minute, dist 30).
    pub alt_manor_approve_min: i32,

    /// `AllowPartyInSameEvent` (dist and Java default `True`): an event
    /// participant may invite one of the same event, instance and team.
    pub allow_party_in_same_event: bool,
    /// `AllowMail`: whether the mail/post system is available (G30). Dist and
    /// Java default both `True`.
    pub allow_mail: bool,
    /// `AllowAttachments`: whether mail may carry items and COD (G30). Java
    /// still delivers the *message* when this is off — it just strips the
    /// attachments and the payment request.
    pub allow_attachments: bool,

    /// `AllowRace`: whether the Monster Race Track runs (G26.5). Dist ships
    /// `False`; the race engine exists regardless so an operator can enable it.
    pub allow_race: bool,

    /// `AltItemAuctionEnabled`: whether the item-auction house runs (G30.5).
    /// Dist ships `True`, but `ItemAuctions.xml` is empty, so nothing auctions
    /// until an operator adds instances.
    pub alt_item_auction_enabled: bool,
    /// `AltItemAuctionExpiredAfter` (days, dist 14): how long a finished auction
    /// + its bids linger before cleanup / after which a bid can't be canceled.
    pub alt_item_auction_expired_after_days: i32,
    /// `AltItemAuctionTimeExtendsOnBid` (seconds, dist 0): the extra
    /// bid-driven ending extension past the built-in 5-/3-minute phases. `0`
    /// disables the config phases.
    pub alt_item_auction_time_extends_on_bid: i64,

    // --- World chat ---------------------------------------------------------
    // `handlers/chathandlers/ChatWorld.java`. Enabled on this dist. See the
    // chronicle caveat on [`crate::enums::ChatType::World`].
    /// `WorldChatEnabled` (dist `True`): the master gate. With it off
    /// `ChatWorld.handleChat` returns immediately — **silently**, with no
    /// notice to the speaker — and the daily point reset is skipped too.
    pub world_chat_enabled: bool,
    /// `WorldChatMinLevel` (Java default 95, dist **40**): below this the
    /// speaker is told `YOU_CAN_USE_WORLD_CHAT_FROM_LV_S1` and the line is
    /// dropped. Also zeroes the count `ExWorldChatCnt` reports.
    pub world_chat_min_level: i32,
    /// `WorldChatPointsPerDay` (dist 10): the daily quota, before the
    /// `Stat.WORLD_CHAT_POINTS` add/mul Java folds in. No skill or item on this
    /// dist grants that stat, so the config value is the whole quota here.
    pub world_chat_points_per_day: i32,
    /// `WorldChatInterval` (dist `20secs`) as **seconds**: the per-speaker
    /// reuse window. `0` disables the window entirely — Java guards both the
    /// check and the stamp with `getSeconds() > 0`.
    pub world_chat_interval_secs: i64,
    /// `ShareLocationLcoinCost`: the L-Coins a chat line that shares the
    /// speaker's location costs.
    pub share_location_lcoin_cost: i64,
    /// `TeleportShareLocationLcoinCost`: the L-Coins a teleport to a shared
    /// location costs.
    pub teleport_share_location_lcoin_cost: i64,
    /// `PrivateStoreReviewLimit` (30): the private store search's history
    /// keeps this many newest sales per item.
    pub store_review_limit: i32,
    /// `PrivateStoreReviewCacheTime` (5000): ms the search's list of open
    /// stores is kept before it is read again.
    pub store_review_cache_time: i32,

    // --- Audit-record gates ------------------------------------------------
    // Which categories the never-dropped audit sink (`commons::audit`) records.
    // All ship `False`: these are operator decisions about retention and disk,
    // not features. The sink itself is always running — the gate only decides
    // whether a given category produces records.
    /// `LogChat`: record public and private chat (Java: `Say2`,
    /// `RequestSendFriendMsg`).
    pub log_chat: bool,
    /// `LogItems`: record item ownership and count changes.
    pub log_items: bool,
    /// `LogItemsSmallLog`: when [`Self::log_items`] is on, narrow it to adena
    /// and equippable items. Java treats this as an *override* rather than a
    /// filter — with it set, those items are recorded even though the broad
    /// branch is skipped.
    pub log_items_small_log: bool,
    /// `LogItemsIdsOnly`: narrow item records to [`Self::log_items_ids_list`],
    /// with the same override semantics as the small log.
    pub log_items_ids_only: bool,
    /// `LogItemsIdsList`: the ids [`Self::log_items_ids_only`] admits.
    pub log_items_ids_list: Vec<i32>,
    /// `LogItemEnchants`: record item enchant attempts and their outcome.
    pub log_item_enchants: bool,
    /// `LogSkillEnchants`: record skill enchant attempts and their outcome.
    pub log_skill_enchants: bool,
    /// `GMAudit`: record every GM command, its target and its arguments.
    pub gm_audit: bool,
    /// `DefaultPunish`: what happens to a player caught by a packet-validation
    /// guard (Java `Util.handleIllegalPlayerAction`). The dist ships `KICK`.
    pub default_punish: crate::model::punishment::IllegalActionPunishment,
    /// `DefaultPunishParam`: ban/jail duration in **seconds** for `KICKBAN` /
    /// `JAIL`. The dist ships `0`, which Java folds to one hundred years.
    pub default_punish_param: i64,
    /// `MultisellAmountLimit` — the most a `MultiSellChoose` may ask for in one
    /// go. **10000** (Java default 10000); the client's own cap is 999999.
    pub multisell_amount_limit: i64,
    /// `LogServerLoadTimes` (`Development.ini`) — each boot section logs how
    /// long the one before it took. **False**.
    pub log_server_load_times: bool,
}

impl GeneralConfig {
    /// `[blue, red]` team abnormal effects, `None` unless both are set —
    /// Java tests both before using either.
    pub fn team_abnormal_effects(&self) -> Option<[i16; 2]> {
        Some([
            self.blue_team_abnormal_effect?,
            self.red_team_abnormal_effect?,
        ])
    }

    pub fn load() -> Self {
        Self::load_from("")
    }

    pub fn load_from(root: &str) -> Self {
        let mut g = Self::from_parser(&PropertiesParser::load_rel(root, GENERAL_CONFIG_FILE));
        g.apply_development(&PropertiesParser::load_rel(root, DEVELOPMENT_CONFIG_FILE));
        let id = PropertiesParser::load_rel(root, ID_MANAGER_CONFIG_FILE);
        g.database_clean_up = id.get_bool("DatabaseCleanUp", true);
        g.first_object_id = id.get_int("FirstObjectId", 268_435_456);
        g.last_object_id = id.get_int("LastObjectId", i32::MAX);
        g
    }

    /// `Development.ini` — Java's `DevelopmentConfig`, read over the
    /// `General.ini` half. Salvation moved these keys out of `General.ini`.
    fn apply_development(&mut self, p: &PropertiesParser) {
        self.html_action_cache_debug = p.get_bool("HtmlActionCacheDebug", false);
        self.log_server_load_times = p.get_bool("LogServerLoadTimes", false);
        self.no_quests = p.get_bool("NoQuests", false);
        self.no_spawns = p.get_bool("NoSpawns", false);
        self.show_quest_load_in_logs = p.get_bool("ShowQuestLoadInLogs", false);
        self.show_script_load_in_logs = p.get_bool("ShowScriptLoadInLogs", false);
        self.debug_client_packets = p.get_bool("DebugClientPackets", false);
        self.debug_ex_client_packets = p.get_bool("DebugExClientPackets", false);
        self.debug_server_packets = p.get_bool("DebugServerPackets", false);
        self.debug_unknown_packets = p.get_bool("DebugUnknownPackets", true);
        self.excluded_packets = p
            .get_string("ExcludedPacketList", "")
            .split(',')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
    }

    /// Parse from an already-loaded `General.ini` (split out so tests can point
    /// at the real `dist/game` file without depending on the process cwd).
    fn from_parser(p: &PropertiesParser) -> Self {
        let d = Self::default();
        Self {
            gm_hero_aura: p.get_bool("GMHeroAura", d.gm_hero_aura),
            story_quest_reward_buff: p.get_bool("StoryQuestRewardBuff", true),
            gm_startup_builder_hide: p.get_bool("GMStartupBuilderHide", d.gm_startup_builder_hide),
            gm_startup_invulnerable: p.get_bool("GMStartupInvulnerable", d.gm_startup_invulnerable),
            gm_startup_invisible: p.get_bool("GMStartupInvisible", d.gm_startup_invisible),
            gm_startup_silence: p.get_bool("GMStartupSilence", d.gm_startup_silence),
            allow_wear: p.get_bool("AllowWear", true),
            wear_delay: p.get_int("WearDelay", 5),
            wear_price: p.get_int("WearPrice", 10),
            gm_startup_auto_list: p.get_bool("GMStartupAutoList", d.gm_startup_auto_list),
            gm_startup_diet_mode: p.get_bool("GMStartupDietMode", d.gm_startup_diet_mode),
            gm_give_special_skills: p.get_bool("GMGiveSpecialSkills", d.gm_give_special_skills),
            gm_give_special_aura_skills: p
                .get_bool("GMGiveSpecialAuraSkills", d.gm_give_special_aura_skills),
            autodestroy_item_after: p.get_int("AutoDestroyDroppedItemAfter", 0).max(0) as u64,
            herb_auto_destroy_time: p.get_int("AutoDestroyHerbTime", 60).max(0) as u64,
            destroy_dropped_player_item: p
                .get_bool("DestroyPlayerDroppedItem", d.destroy_dropped_player_item),
            destroy_equipable_player_item: p
                .get_bool("DestroyEquipableItem", d.destroy_equipable_player_item),
            // Java parses a comma-separated id list; the dist ships a lone `0`.
            protected_items: p
                .get_string("ListOfProtectedItems", "")
                .split(',')
                .filter_map(|s| s.trim().parse::<i32>().ok())
                .collect(),
            jail_disable_transaction: p
                .get_bool("JailDisableTransaction", d.jail_disable_transaction),
            // Java's code default is `true`, not the derived `Default`'s false.
            jail_disable_chat: p.get_bool("JailDisableChat", true),
            // Java's code default is `true` (not `d.allow_water`, which the
            // derived `Default` would make `false` — the opposite meaning).
            allow_water: p.get_bool("AllowWater", true),
            // Java's code default is `true` — same trap as `allow_water`: the
            // derived `Default` would be `false`, which is the opposite.
            enable_falling_damage: p.get_bool("EnableFallingDamage", true),
            // The developer switches and packet trace are `Development.ini`'s
            // (`apply_development`); Java's code defaults until then.
            no_spawns: false,
            show_script_load_in_logs: false,
            debug_client_packets: false,
            debug_ex_client_packets: false,
            debug_server_packets: false,
            debug_unknown_packets: true,
            excluded_packets: Vec::new(),
            grids_always_on: p.get_bool("GridsAlwaysOn", false),
            grid_neighbor_turn_on_secs: p.get_int("GridNeighborTurnOnTime", 1),
            grid_neighbor_turn_off_secs: p.get_int("GridNeighborTurnOffTime", 90),
            show_server_news: p.get_bool("ShowServerNews", false),
            peace_zone_mode: p.get_int("PeaceZoneMode", 0),
            jail_is_pvp: p.get_bool("JailIsPvp", false),
            eject_dead_player_time_min: p.get_int("EjectDeadPlayerTime", 1),
            instance_finish_time_min: p.get_int("DefaultFinishTime", 5),
            multisell_amount_limit: p.get_long("MultisellAmountLimit", 10000),
            // `Development.ini`, read by `apply_development`.
            log_server_load_times: false,
            restore_player_instance: p.get_bool("RestorePlayerInstance", false),
            blue_team_abnormal_effect: crate::model::skill::abnormal::abnormal_visual_client_id(
                p.get_string("BlueTeamAbnormalEffect", "").trim(),
            ),
            red_team_abnormal_effect: crate::model::skill::abnormal::abnormal_visual_client_id(
                p.get_string("RedTeamAbnormalEffect", "").trim(),
            ),
            order_quest_list_by_quest_id: p.get_bool("OrderQuestListByQuestId", true),
            auto_delete_invalid_quest_data: p.get_bool("AutoDeleteInvalidQuestData", false),
            no_quests: false,
            show_quest_load_in_logs: false,
            allow_warehouse: p.get_bool("AllowWarehouse", true),
            allow_refund: p.get_bool("AllowRefund", true),
            allow_fishing: p.get_bool("AllowFishing", true),
            allow_boat: p.get_bool("AllowBoat", true),
            boat_broadcast_radius: p.get_int("BoatBroadcastRadius", 20000),
            allow_cursed_weapons: p.get_bool("AllowCursedWeapons", true),
            allow_discard_item: p.get_bool("AllowDiscardItem", true),
            trade_chat: ChatScope::parse(&p.get_string("TradeChat", "ON")),
            global_chat: ChatScope::parse(&p.get_string("GlobalChat", "ON")),
            minimum_chat_level: p.get_int("MinimumChatLevel", 0),
            custom_npc_data: p.get_bool("CustomNpcData", false),
            custom_skills_load: p.get_bool("CustomSkillsLoad", false),
            custom_items_load: p.get_bool("CustomItemsLoad", false),
            custom_multisell_load: p.get_bool("CustomMultisellLoad", false),
            custom_buylist_load: p.get_bool("CustomBuyListLoad", false),
            alt_birthday_gift: p.get_int("AltBirthdayGift", 7541),
            alt_birthday_mail_subject: p
                .get_string("AltBirthdayMailSubject", "Happy Birthday!"),
            alt_birthday_mail_text: p.get_string(
                "AltBirthdayMailText",
                "Hello Adventurer!! Seeing as you're one year older now, I thought I would send you some birthday cheer :) Please find your birthday pack attached. May these gifts bring you joy and happiness on this very special day.\n\nSincerely, Alegria",
            ),
            subjugation_topic_header: p.get_string("SubjugationTopicHeader", "Purge reward"),
            subjugation_topic_body: p.get_string(
                "SubjugationTopicBody",
                "Reward for being in the top of the best players in clearing the lands of Aden",
            ),
            correct_prices: p.get_bool("CorrectPrices", true),
            // Java's code defaults are `true` for these three.
            htm_cache: p.get_bool("HtmCache", true),
            check_html_encoding: p.get_bool("CheckHtmlEncoding", true),
            html_action_cache_debug: false,
            save_dropped_item: p.get_bool("SaveDroppedItem", false),
            // Java stores this pre-multiplied into ms; kept in the ini's own
            // unit here and converted where it is scheduled.
            save_dropped_item_interval_minutes: p.get_int("SaveDroppedItemInterval", 60),
            empty_dropped_item_table_after_load: p
                .get_bool("EmptyDroppedItemTableAfterLoad", false),
            clear_dropped_item_table: p.get_bool("ClearDroppedItemTable", false),
            destroy_all_items: p.get_bool("DestroyAllItems", false),
            // Java's code default is `true` — the derived `Default` would be
            // `false`, which is the silently-lossy branch.
            multiple_item_drop: p.get_bool("MultipleItemDrop", true),
            update_items_on_char_store: p.get_bool("UpdateItemsOnCharStore", false),
            database_clean_up: true,
            first_object_id: 268_435_456,
            last_object_id: i32::MAX,
            lazy_items_update: p.get_bool("LazyItemsUpdate", false),
            clan_variables_store_interval_minutes: p.get_int("ClanVariablesStoreInterval", 15),
            // The GM-restriction family. Java's code defaults are all
            // `false`; this dist raises three of them.
            gm_skill_restriction: p.get_bool("GMSkillRestriction", false),
            gm_item_restriction: p.get_bool("GMItemRestriction", false),
            gm_trade_restricted_items: p.get_bool("GMTradeRestrictedItems", false),
            // …except this one, whose Java default is `true`.
            gm_restart_fighting: p.get_bool("GMRestartFighting", true),
            gm_announcer_name: p.get_bool("GMShowAnnouncerName", false),
            gm_debug_html_paths: p.get_bool("GMDebugHtmlPaths", true),
            use_super_haste_as_gm_speed: p.get_bool("UseSuperHasteAsGMSpeed", false),
            server_gm_only: p.get_bool("ServerGMOnly", false),
            only_gm_items_free: p.get_bool("OnlyGMItemsFree", true),
            default_access_level: p.get_int("DefaultAccessLevel", 0),
            // Java's code defaults, which the dist inverts on all three:
            // `false`/`false`/`true` there, `True`/`True`/`False` here — so
            // this dist checks every character, removes what fails, and
            // exempts a GM.
            skill_check_enable: p.get_bool("SkillCheckEnable", false),
            skill_check_remove: p.get_bool("SkillCheckRemove", false),
            skill_check_gm: p.get_bool("SkillCheckGM", true),
            allow_manor: p.get_bool("AllowManor", d.allow_manor),
            alt_manor_save_all_actions: p
                .get_bool("AltManorSaveAllActions", d.alt_manor_save_all_actions),
            alt_manor_save_period_rate: p.get_int("AltManorSavePeriodRate", 2),
            alt_manor_refresh_time: p.get_int("AltManorRefreshTime", 20),
            alt_manor_refresh_min: p.get_int("AltManorRefreshMin", 0),
            alt_manor_maintenance_min: p.get_int("AltManorMaintenanceMin", 6),
            alt_manor_approve_time: p.get_int("AltManorApproveTime", 4),
            alt_manor_approve_min: p.get_int("AltManorApproveMin", 30),
            allow_party_in_same_event: p.get_bool("AllowPartyInSameEvent", true),
            allow_mail: p.get_bool("AllowMail", true),
            allow_attachments: p.get_bool("AllowAttachments", true),
            allow_race: p.get_bool("AllowRace", d.allow_race),
            alt_item_auction_enabled: p
                .get_bool("AltItemAuctionEnabled", d.alt_item_auction_enabled),
            alt_item_auction_expired_after_days: p.get_int("AltItemAuctionExpiredAfter", 14),
            // Java parses seconds then converts to millis for the extend amount.
            alt_item_auction_time_extends_on_bid: p.get_int("AltItemAuctionTimeExtendsOnBid", 0)
                as i64
                * 1000,
            // Java's code defaults, not `d.*`: the derived `Default` would make
            // `world_chat_enabled` false, inverting the meaning (same trap as
            // `allow_water` above). Note Java defaults the min level to 95
            // while this dist ships 40 — the shipped value is the live one.
            world_chat_enabled: p.get_bool("WorldChatEnabled", true),
            world_chat_min_level: p.get_int("WorldChatMinLevel", 95),
            world_chat_points_per_day: p.get_int("WorldChatPointsPerDay", 10),
            world_chat_interval_secs: p.get_duration_secs("WorldChatInterval", 20),
            share_location_lcoin_cost: i64::from(p.get_int("ShareLocationLcoinCost", 50)),
            teleport_share_location_lcoin_cost: i64::from(
                p.get_int("TeleportShareLocationLcoinCost", 400),
            ),
            store_review_limit: p.get_int("PrivateStoreReviewLimit", 30),
            store_review_cache_time: p.get_int("PrivateStoreReviewCacheTime", 5000),
            log_chat: p.get_bool("LogChat", d.log_chat),
            log_items: p.get_bool("LogItems", d.log_items),
            log_items_small_log: p.get_bool("LogItemsSmallLog", d.log_items_small_log),
            log_items_ids_only: p.get_bool("LogItemsIdsOnly", d.log_items_ids_only),
            log_items_ids_list: p
                .get_string("LogItemsIdsList", "")
                .split(',')
                .filter_map(|s| s.trim().parse::<i32>().ok())
                .collect(),
            log_item_enchants: p.get_bool("LogItemEnchants", d.log_item_enchants),
            log_skill_enchants: p.get_bool("LogSkillEnchants", d.log_skill_enchants),
            gm_audit: p.get_bool("GMAudit", d.gm_audit),
            default_punish: crate::model::punishment::IllegalActionPunishment::find_by_name(
                &p.get_string("DefaultPunish", "KICK"),
            ),
            // Java: `0` means "one hundred years in seconds".
            default_punish_param: match p.get_int("DefaultPunishParam", 0) as i64 {
                0 => 3_155_695_200,
                v => v,
            },
        }
    }

    /// Java's `Item` gate, which is not a plain "is logging on" test: the small
    /// log and the id list are *overrides* that admit their own items even when
    /// the broad branch is off. Ported as one predicate so the four call sites
    /// cannot drift apart.
    pub fn should_log_item(&self, item_id: i32, equipable: bool) -> bool {
        const ADENA_ID: i32 = crate::data::item_data::ADENA_ID;
        (self.log_items && !self.log_items_small_log && !self.log_items_ids_only)
            || (self.log_items_small_log && (equipable || item_id == ADENA_ID))
            || (self.log_items_ids_only && self.log_items_ids_list.contains(&item_id))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The four keys row 14 wired last: the birthday trio and `CorrectPrices`.
    /// Their shipped values pick the gift and keep the price floor active, so a
    /// rename would go unnoticed without this.
    #[test]
    fn loads_the_birthday_block_and_correct_prices() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../dist/game/config/General.ini"
        );
        let g = GeneralConfig::from_parser(&PropertiesParser::load(path));
        assert_eq!(g.alt_birthday_gift, 72078, "AltBirthdayGift");
        assert_eq!(g.alt_birthday_mail_subject, "Happy Birthday!");
        assert!(
            g.alt_birthday_mail_text.starts_with("Hello Adventurer!!"),
            "the shipped body, which — despite the `$c1`/`$s1` the ini's own \
             comment documents — uses **neither** substitution: the mail goes \
             out impersonally unless an operator edits it"
        );
        assert!(g.correct_prices, "CorrectPrices=True");
    }

    /// Essence ships `HtmCache = False`: the lazy branch, which reads html
    /// from disk on first use.
    #[test]
    fn dist_loads_html_lazily() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../dist/game/config/General.ini"
        );
        let g = GeneralConfig::from_parser(&PropertiesParser::load(path));
        assert!(!g.htm_cache, "HtmCache=False");
    }

    /// The real dist `General.ini` values (the GM block near the top of the
    /// file). Guards the key names against a config rename.
    #[test]
    fn loads_dist_gm_startup_values() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../dist/game/config/General.ini"
        );
        let g = GeneralConfig::from_parser(&PropertiesParser::load(path));
        assert!(!g.gm_hero_aura, "GMHeroAura=False");
        assert!(g.gm_startup_builder_hide, "GMStartupBuilderHide=True");
        assert!(g.gm_startup_invulnerable, "GMStartupInvulnerable=True");
        assert!(g.gm_startup_invisible, "GMStartupInvisible=True");
        assert!(!g.gm_startup_silence, "GMStartupSilence=False");
        assert!(!g.gm_startup_auto_list, "GMStartupAutoList=False");
        assert!(!g.gm_startup_diet_mode, "GMStartupDietMode=False");
        assert!(!g.gm_give_special_skills, "GMGiveSpecialSkills=False");
        assert!(!g.allow_manor, "AllowManor=False on this dist");
        // Manor cutover times (guards the key names against a config rename).
        assert_eq!(g.alt_manor_refresh_time, 20, "AltManorRefreshTime=20");
        assert_eq!(g.alt_manor_refresh_min, 0, "AltManorRefreshMin=0");
        assert_eq!(g.alt_manor_maintenance_min, 6, "AltManorMaintenanceMin=6");
        assert_eq!(g.alt_manor_approve_time, 4, "AltManorApproveTime=4");
        assert_eq!(g.alt_manor_approve_min, 30, "AltManorApproveMin=30");
        assert!(!g.allow_race, "AllowRace=False on this dist");
        assert!(
            !g.alt_item_auction_enabled,
            "AltItemAuctionEnabled=False on this dist"
        );
    }

    /// The dist ground-item auto-destroy block: NPC drops decay after 600 s,
    /// but player drops are kept (`DestroyPlayerDroppedItem=False`).
    #[test]
    fn loads_dist_ground_item_autodestroy_values() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../dist/game/config/General.ini"
        );
        let g = GeneralConfig::from_parser(&PropertiesParser::load(path));
        assert_eq!(
            g.autodestroy_item_after, 600,
            "AutoDestroyDroppedItemAfter=600"
        );
        assert!(
            !g.destroy_dropped_player_item,
            "DestroyPlayerDroppedItem=False"
        );
        assert!(
            !g.destroy_equipable_player_item,
            "DestroyEquipableItem=False"
        );
        assert_eq!(g.protected_items, vec![0], "ListOfProtectedItems=0");
    }
}

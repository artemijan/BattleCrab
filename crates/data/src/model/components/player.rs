//! Per-player state with no system sweep of its own: the persisted variable
//! bag, client settings, UI layout, and the GM/admin flags.

use bevy_ecs::component::Component;
use commons::util::parsed_or;
use rustc_hash::FxHashMap;

/// The per-character key/value store (Java `PlayerVariables`, table
/// `character_variables`). Java's `AbstractVariables` is a `StatSet` with typed
/// getters and a dirty flag that `storeMe` consults; here the map is plain and
/// the memory-first autosave flushes it wholesale with the rest of the
/// character, so no dirty tracking is needed.
///
/// Only the keys a ported subsystem reads live here today —
/// [`VITALITY_ITEMS_USED`] and [`HAIR_ACCESSORY_ENABLED`]. The rest of Java's key set (instance origin/restore,
/// UI key mapping, ability points, auto-use settings, …) belongs to subsystems
/// that are not ported; they will land as their milestones do. Player-only.
#[derive(Component, Debug, Clone, Default)]
pub struct PlayerVariables(pub FxHashMap<String, String>);

/// Java `AccountVariables`: the account's `account_gsdata` rows, held by its
/// character in the world and written through on every change.
#[derive(Component, Debug, Clone, Default)]
pub struct AccountVariables(pub FxHashMap<String, String>);

/// `Player._handysBlockCheckerEventArena` while a Block Checker match holds
/// the player (Java's `-1` is the component's absence).
#[derive(Component, Debug, Clone, Copy)]
pub struct BlockCheckerPlayer {
    pub arena: usize,
}

impl PlayerVariables {
    /// Java `AbstractVariables.getBoolean(key, default)` — `"true"` in any
    /// case is true, anything else present is false.
    #[must_use]
    pub fn get_bool(&self, key: &str, default: bool) -> bool {
        self.0
            .get(key)
            .map_or(default, |v| v.eq_ignore_ascii_case("true"))
    }

    /// Java `AbstractVariables.set(key, boolean)`.
    pub fn set_bool(&mut self, key: &str, value: bool) {
        self.0.insert(key.to_string(), value.to_string());
    }

    /// Java `AbstractVariables.getInt(key, default)`.
    #[must_use]
    pub fn get_int(&self, key: &str, default: i32) -> i32 {
        parsed_or(&self.0, key, default)
    }

    /// Java `AbstractVariables.set(key, value)`.
    pub fn set_int(&mut self, key: &str, value: i32) {
        self.0.insert(key.to_string(), value.to_string());
    }

    /// Java `AbstractVariables.getLong(key, default)`.
    #[must_use]
    pub fn get_long(&self, key: &str, default: i64) -> i64 {
        parsed_or(&self.0, key, default)
    }

    /// Java `AbstractVariables.set(key, long)`.
    pub fn set_long(&mut self, key: &str, value: i64) {
        self.0.insert(key.to_string(), value.to_string());
    }

    /// Java `AbstractVariables.remove(key)`.
    pub fn remove(&mut self, key: &str) {
        self.0.remove(key);
    }

    /// Java `StatSet.getIntegerMap(key)`: `k-v` pairs joined by commas, in
    /// stored order. Java throws on a bad pair; the port skips it.
    #[must_use]
    pub fn get_int_map(&self, key: &str) -> Vec<(i32, i32)> {
        self.0.get(key).map_or_default(|v| {
            v.split(',')
                .filter_map(|pair| {
                    let (k, v) = pair.split_once('-')?;
                    Some((k.parse().ok()?, v.parse().ok()?))
                })
                .collect()
        })
    }

    /// Java `StatSet.setIntegerMap(key, map)`: an empty map removes the key.
    pub fn set_int_map(&mut self, key: &str, map: &[(i32, i32)]) {
        if map.is_empty() {
            self.0.remove(key);
            return;
        }
        let joined = map
            .iter()
            .map(|(k, v)| format!("{k}-{v}"))
            .collect::<Vec<_>>()
            .join(",");
        self.0.insert(key.to_string(), joined);
    }

    /// Java `StatSet.getIntegerList(key)`: the comma-joined ids, or empty.
    /// Java throws on a bad element; the port skips it.
    #[must_use]
    pub fn get_int_list(&self, key: &str) -> Vec<i32> {
        self.0
            .get(key)
            .map_or_default(|v| v.split(',').filter_map(|s| s.parse().ok()).collect())
    }

    /// Java `StatSet.setIntegerList(key, list)`: an empty list removes the key.
    pub fn set_int_list(&mut self, key: &str, list: &[i32]) {
        if list.is_empty() {
            self.0.remove(key);
            return;
        }
        let joined: Vec<String> = list.iter().map(i32::to_string).collect();
        self.0.insert(key.to_string(), joined.join(","));
    }
}

/// Java `DailyMissionStatus`, by client id.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MissionStatus {
    Available = 1,
    NotAvailable = 2,
    Completed = 3,
}

impl MissionStatus {
    #[must_use]
    pub fn client_id(self) -> i32 {
        self as i32
    }

    /// Java `DailyMissionStatus.valueOf(clientId)`. Java gets `null` for an
    /// unknown id; the port reads it as not available.
    #[must_use]
    pub fn from_client_id(id: i32) -> Self {
        match id {
            1 => Self::Available,
            3 => Self::Completed,
            _ => Self::NotAvailable,
        }
    }
}

/// Java `DailyMissionPlayerEntry`: one `character_daily_rewards` row, plus the
/// in-memory `recentlyCompleted` flag.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MissionEntry {
    pub status: MissionStatus,
    pub progress: i32,
    pub last_completed: i64,
    /// Set on a claim, never saved: a claimed one-time mission stays listed
    /// until the next login.
    pub recently_completed: bool,
}

impl Default for MissionEntry {
    fn default() -> Self {
        Self {
            status: MissionStatus::NotAvailable,
            progress: 0,
            last_completed: 0,
            recently_completed: false,
        }
    }
}

/// The player's daily mission entries by reward id. Java caches them per
/// handler and reads each from the DB on first use; the port loads the
/// character's rows with it.
#[derive(Component, Debug, Clone, Default)]
pub struct DailyMissionEntries(pub FxHashMap<i32, MissionEntry>);

/// `PlayerVariables.VITALITY_ITEMS_USED_VARIABLE_NAME` — how many
/// vitality-restoring items the character has consumed this week, capped by
/// `Config.VITALITY_MAX_ITEMS_ALLOWED` and reported by `ExVitalityEffectInfo`.
pub const VITALITY_ITEMS_USED: &str = "VITALITY_ITEMS_USED";

/// `PlayerVariables.HAIR_ACCESSORY_VARIABLE_NAME` — whether the hair
/// accessory is drawn (absent = shown). Read by `CharSelectionInfo`.
pub const HAIR_ACCESSORY_ENABLED: &str = "HAIR_ACCESSORY_ENABLED";

/// Java `Player._hasCharmOfCourage`: a Charm of Courage is held. Not
/// stored, as in Java; dying ends it.
#[derive(Component, Debug, Clone, Copy)]
pub struct CharmOfCourage;

/// Java `DoorRequestHolder` (`player.addScript`): the door a `DoorClick`
/// asked its clan-hall or fortress owner to open or close, until the
/// `DlgAnswer` takes it. Player-only.
#[derive(Component, Debug, Clone, Copy)]
pub struct DoorRequest(pub i32);

/// `//zone_build`'s working set: Java `ZoneBuildManager.PLAYER_LOCATIONS`
/// for this GM, plus `PlayerAction.ADMIN_SAVE_ZONE` while the "save the
/// zone?" dialog is open. Never stored.
#[derive(Component, Debug, Default)]
pub struct ZoneBuilder {
    pub points: Vec<(i32, i32, i32)>,
    pub save_pending: bool,
}

/// `Player.setVisualHair`/`setVisualHairColor`/`setVisualFace`: the Beauty
/// Shop's look, over the character's own while set.
pub const VISUAL_HAIR_ID: &str = "visualHairId";
pub const VISUAL_HAIR_COLOR_ID: &str = "visualHairColorId";
pub const VISUAL_FACE_ID: &str = "visualFaceId";

/// `PlayerVariables.ABILITY_POINTS_USED_MAIN_CLASS` /
/// `ABILITY_POINTS_USED_DUAL_CLASS`: the ability points spent, per class.
pub const ABILITY_POINTS_USED_MAIN_CLASS: &str = "ABILITY_POINTS_USED";
pub const ABILITY_POINTS_USED_DUAL_CLASS: &str = "ABILITY_POINTS_DUAL_CLASS_USED";

/// `PlayerVariables.UI_KEY_MAPPING` — the client's saved key layout, stored as
/// Java stores it: the raw bytes joined by tabs (`RequestSaveKeyMapping`'s
/// `SPLIT_VAR`), replayed verbatim by `ExUISetting`.
pub const UI_KEY_MAPPING: &str = "UI_KEY_MAPPING";

/// `PlayerVariables.WORLD_CHAT_VARIABLE_NAME` — how many world-chat lines the
/// character has spent today (Java `Player.getWorldChatUsed`/`setWorldChatUsed`).
///
/// Counts **up** toward the quota rather than down from it, which is why the
/// daily reset writes `0` and not the per-day allowance: the allowance is
/// config (`WorldChatPointsPerDay`) and can change under a stored value.
pub const WORLD_CHAT_USED: &str = "WORLD_CHAT_USED";

/// Java `AutoPlaySettings` + the auto-attack half of `AutoUseSettings` — the
/// `.play` panel's state. Persisted through `PlayerVariables` at logout
/// (`AUTO_USE_SETTINGS`, `AUTO_USE_ACTIONS`; `automation::play::on_logout`),
/// so the panel survives a relog; whether the *loop* restarts is
/// `ResumeAutoPlay`'s call.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "the switches of the client's auto play panel"
)]
pub struct AutoPlaySettings {
    /// The loop is running.
    pub active: bool,
    /// `AutoUseSettings.getAutoActions().contains(2)` — the auto-attack box.
    /// Java calls the inverse `isMageCaster`: with it off the loop acquires a
    /// target but never swings.
    pub auto_attack: bool,
    /// `doPickup()` — walk to and take nearby loot.
    pub pickup: bool,
    /// `isRespectfulHunting()` — skip a mob already fighting somebody else.
    pub respectful_hunting: bool,
    /// `isShortRange()` — 600 units instead of 1400.
    pub short_range: bool,
    /// 0 any / 1 monster / 2 characters / 3 npc.
    pub next_target_mode: i32,
    /// The HP percentage the auto-potion half drinks at (slice 2).
    pub potion_percent: i32,
    /// `AutoPlaySettingsHolder._options`: no packet sets it in this build; it
    /// is only read back from and written to `AUTO_USE_SETTINGS`.
    pub options: i32,
}

impl Default for AutoPlaySettings {
    fn default() -> Self {
        Self {
            active: false,
            // Java's auto actions start empty: the box is unticked until the
            // player ticks it. The rest are `AutoPlaySettingsHolder`'s
            // initial values.
            auto_attack: false,
            pickup: true,
            respectful_hunting: true,
            short_range: false,
            next_target_mode: 1,
            potion_percent: 50,
            options: 0,
        }
    }
}

/// Java `AutoUseSettings` — what the three sub-pages choose: buffs to keep up,
/// attack skills to fire, supply items to use, and the one healing potion.
/// Persisted alongside [`AutoPlaySettings`] so the panel survives a relog.
#[derive(Component, Debug, Clone, Default, PartialEq, Eq)]
pub struct AutoUseSettings {
    /// Skills without a negative effect, kept up outside a peace zone.
    pub buffs: Vec<i32>,
    /// Skills with a negative effect, fired in turn at the current target.
    pub skills: Vec<i32>,
    /// Java `_skillIndex`: the next entry of `skills` to try.
    pub skill_index: usize,
    /// Shots, scrolls and the like, used outside a peace zone.
    pub supply_items: Vec<i32>,
    /// The single healing potion slot (`0` = none).
    pub potion_item: i32,
}

/// Panel shortcuts (Java `Player._shortCuts`), keyed by
/// `slot + page * 12` — a `BTreeMap` so `ShortCutInit` order is stable.
/// Player-only; registry logic in `model/shortcut.rs`.
#[derive(Component, Debug, Clone, Default)]
pub struct Shortcuts(pub std::collections::BTreeMap<i32, crate::model::shortcut::Shortcut>);

/// Server-stored macros (Java `Player._macros`), insertion-ordered like
/// Java's `LinkedHashMap`. `next_id` is `MacroList._macroId` (starts at
/// 1000). Player-only; registry logic in `model/shortcut.rs`.
#[derive(Component, Debug, Clone)]
pub struct Macros {
    pub next_id: i32,
    pub entries: Vec<crate::model::shortcut::Macro>,
}

/// Abnormal visual effects a GM pinned on this creature with `//ave_abnormal`,
/// or a script on an NPC, independent of any buff. Java has no such component — it calls
/// `startAbnormalVisualEffect` directly, which mutates the same
/// `EffectList._abnormalVisualEffects` set the buffs feed. This port keeps the
/// buff-derived set computed (a fold, never stored), so the manual ones need
/// somewhere of their own to live.
#[derive(Component, Debug, Clone, Default)]
pub struct AdminVisuals(pub Vec<i16>);

/// Java `Player._inCrystallize`: a crystallization estimate is open. Set by
/// `RequestCrystallizeEstimate`, cleared by the crystallize itself or
/// `RequestCrystallizeItemCancel`; `RequestCrystallizeItem` needs it.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct InCrystallize;

/// GM-toggled state on a player (Java `Creature._isInvul`, `_isUndying`,
/// `Player.setInvisible`/`setSilenceMode`/`setDietMode`). Presence-based:
/// absent = every flag `false`, added on the first toggle or by the GM-startup
/// block at enter-world.
#[derive(Component, Debug, Clone, Copy, Default)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "independent GM toggles, one per `//` command"
)]
pub struct AdminFlags {
    /// `isInvul` — incoming damage is ignored entirely.
    pub invul: bool,
    /// `isUndying` — damage applies but HP never drops below 1 (no death).
    pub undying: bool,
    /// `isInvisible` — hidden from other players (`//hide`).
    pub hidden: bool,
    /// `Player._silenceMode` — set by `GMStartupSilence` and `//silence`. It
    /// affects whispers only: `ChatWhisper` answers the sender
    /// `THAT_PLAYER_IS_NOT_ONLINE`, as if the player were absent. It is **not**
    /// the block-all flag; that is [`Self::message_refusal`].
    pub silence: bool,
    /// `Player._messageRefusal` — `RequestBlock`'s ALLBLOCK/ALLUNBLOCK, the
    /// `isBlockAll()` half of `BlockList.isBlocked`. Read through
    /// `social::chat::block_list::is_blocked`, never directly.
    pub message_refusal: bool,
    /// `isInDietMode` — weight overload is ignored. Set by `GMStartupDietMode`
    /// and `//diet`; read by `game_loop::stats::weight`, which reports penalty
    /// level 0 and "not overloaded" for a dieting GM no matter what they carry.
    pub diet: bool,
    /// `//para`'s `setBlockActions(true)` + `startParalyze()` — `ORed` into
    /// `abnormal::is_action_blocked`/`is_movement_disabled` beside the buff
    /// flags. Attachable to NPCs too (Java paralyzes any creature target).
    pub paralyzed: bool,
    /// `//settargetable`'s `setTargetable(false)` — `handle_action` refuses to
    /// select this creature.
    pub untargetable: bool,
    /// A script's `npc.setTargetable(true)` on an NPC whose template says
    /// `targetable="false"`: Java copies the template flag into the instance
    /// and the setter overrides it, so the instance value wins.
    pub targetable_forced: bool,
}

/// The player's in-progress Monster Race bet (Java `Player._raceTickets[2]`,
/// G26.5): slot 0 = the chosen lane (1–8), slot 1 = the price tier (1–8) picked
/// through the `RaceManager` dialog before the ticket is bought. `0` = unset.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct RaceTicket(pub [i32; 2]);

/// Object id of the last NPC this player clicked/talked to (Java
/// `Player._lastFolkNpc`, set by `NpcAction.action`). Bare (non-`npc_`-
/// prefixed) HTML bypasses like `Script ClanMaster 9000-02.htm` resolve their
/// NPC through this — Java uses the `validateHtmlAction` origin id there,
/// which we don't port (see `game_loop/client/bypass.rs`); the distance re-check at
/// use time is the guard either way. Player-only.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct LastFolkNpc(pub i32);

/// Java `Player._questNpcObject`: the NPC of the last quest talk
/// (`Quest.notifyTalk`) or the last click on an NPC that starts a quest.
/// `processScriptEvent` falls back to it when the last folk NPC is out of
/// range. Player-only.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct LastQuestNpc(pub i32);

/// Java `Player._notMoveUntil` (epoch ms): after talking to an NPC or a
/// summon, `MoveToLocation` and `RequestMoveToLocationInVehicle` refuse a
/// walk until then while `NpcTalkBlockingTime` is above 0. Player-only;
/// absent = 0.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct NotMoveUntil(pub i64);

/// Java `Player._fishing` (G32): the active fishing session. `cast_seq`
/// invalidates stale scheduled reel/cast tasks — a fresh cast (or a stop) bumps
/// it, so an in-flight `FishingReel`/`FishingCast` from a superseded cast
/// no-ops. The bait location is where the bob landed, echoed in the fishing
/// packets.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct FishingSession {
    pub is_fishing: bool,
    pub cast_seq: u64,
    pub bait_x: i32,
    pub bait_y: i32,
    pub bait_z: i32,
    /// The wait before the next cast, rolled with the cast (Java
    /// `fishingWaitTime`, `Rnd.get(waitMin, waitMax)`).
    pub wait_ms: i32,
}

/// Present while a character trains in the Royal Training Camp
/// (`game_loop::character::training_camp`).
#[derive(Component, Debug, Clone, Copy)]
pub struct InTrainingCamp {
    /// Java `_lastLoc`: where the character entered from.
    pub return_pos: (i32, i32, i32),
}

/// Java `Player._observerMode` for the **plain** flavour — the Broadcasting
/// Tower's spectator seats (`bypasshandlers/Observation`). Present only while
/// observing; `return_pos` is Java's `_lastLoc`, where `leaveObserverMode` puts
/// the viewer back.
///
/// The Olympiad's spectator mode is [`OlympiadObserver`] and is deliberately a
/// different component: Java shares one flag but two enter/leave pairs and two
/// client packets, and answering the wrong one would strand a viewer.
#[derive(Component, Debug, Clone, Copy)]
pub struct Observing {
    pub return_pos: (i32, i32, i32),
}

/// Java `Player._observerMode` + `_lastLoc` — present while a player is watching
/// an Olympiad match. Holds the location to teleport back to on exit and the
/// arena being watched (`_olympiadGameId`).
#[derive(Component, Debug, Clone, Copy)]
pub struct OlympiadObserver {
    pub return_pos: (i32, i32, i32),
    pub arena: i32,
}

/// Marks an HQ flag planted by **skill 326 "Build Advanced Headquarters"**
/// (Java `SiegeFlag._isAdvanced`). Same NPC as the basic camp (35062); the
/// flag only changes how much damage the thing takes.
///
/// A Java bug fixed (plan F16). `SiegeFlagStatus.reduceHp` reads:
///
/// ```text
/// if (isAdvancedHeadquarter()) super.reduceHp(value / 2, …);
/// super.reduceHp(value, …);
/// ```
///
/// with no `else` and no `return`, so upstream an advanced HQ takes
/// `value/2 + value` — **1.5× damage**, making the noble-only skill strictly
/// worse than the basic one. This port halves, which is what the skill's name,
/// its `autoGet` place in the noble tree, and the obvious intent of that `if`
/// all say it should do.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct AdvancedHeadquarter;

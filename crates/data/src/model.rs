//! Inside `data` it may use the loaders, `config` and `enums`; it never names
//! `geo`, `db`, `network` or `gameserver`.

pub mod attributes;
pub mod boat;
pub mod brooch_jewel;
pub mod castle;
pub mod char_data;
pub mod clan;
pub mod clan_entry;
pub mod clan_hall;
pub mod class_names;
pub mod command_channel;
pub mod commission;
pub mod components;
pub mod cursed_weapon;
pub mod door;
pub mod enchant_bonus;
pub mod event;
pub mod formulas;
pub mod fort;
pub mod grand_boss;
pub mod instance;
pub mod inventory;
pub mod item_auction;
pub mod mail;
pub mod manor;
pub mod matching_room;
pub mod mentoring;
pub mod monster_race;
pub mod movement;
pub mod named;
pub mod npc;
pub mod olympiad;
pub mod party;
pub mod petition;
pub mod punishment;
pub mod quest;
pub mod region;
pub mod rows;
pub mod shortcut;
pub mod siege;
pub mod skill;
pub mod static_object;
pub mod stats;
pub mod ticks;

use crate::GameData;
use crate::admin_data::AccessLevel;
use commons::number::ToNumber;

pub const DEFAULT_NAME_COLOR: i32 = 0x00FF_FFFF;
pub const DEFAULT_TITLE_COLOR: i32 = 0x00FF_FF77;
/// A stored `title_color` equal to it is not restored: the access level's
/// colour stands.
pub const APPEARANCE_DEFAULT_TITLE_COLOR: i32 = 0x00EC_F9A2;

pub const DUAL_CLASS_SKILLS: [i32; 7] = [19222, 19223, 19224, 19225, 19226, 19229, 19290];

#[must_use]
pub fn player_title(value: &str) -> String {
    if value.encode_utf16().count() > 21 {
        String::from_utf16_lossy(&value.encode_utf16().take(20).collect::<Vec<u16>>())
    } else {
        value.to_string()
    }
}

pub const MAX_VITALITY_POINTS: i32 = 140_000;
pub const MIN_VITALITY_POINTS: i32 = 0;
use components::player::{Macros, Shortcuts};
use components::skills::{Buffs, Reuses, SkillBook};
use components::space::{Collision, Position, RegionCell};
use components::stats::{BaseStats, CombatStats, PlayerVitals, Speeds, StatModifiers, Vitals};
use inventory::Inventory;

pub mod armor_sets;
pub mod equip_conditions;
pub mod game_time;
pub mod max_vitals;
pub mod npc_stats;
pub mod player_buffs;
pub mod player_load;
pub mod player_stats;
pub mod stat_finalize;

/// The zero default means no id was handed out; ids start at 1.
fn alloc_id<T: Copy + Ord + From<u8> + std::ops::Add<Output = T>>(next: &mut T) -> T {
    let id = (*next).max(T::from(1));
    *next = id + T::from(1);
    id
}

#[derive(Debug, Clone)]
pub struct CastState {
    pub skill_id: i32,
    pub skill_level: i32,
    pub skill_sub_level: i32,
    pub target_object_id: i32,
    pub seq: u64,
    pub launched: bool,
    pub cancel_ms: i32,
    pub cool_ms: i32,
    /// The item instance to spend when the cast lands (a
    /// `SKILL_REDUCE_ON_SKILL_SUCCESS` item); 0 otherwise.
    pub trigger_item_object_id: i32,
    pub item_potion: bool,
    pub targets: Option<Vec<i32>>,
    pub shift: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlayerIntent {
    Attack {
        target_object_id: i32,
    },
    Cast {
        skill_id: i32,
        skill_level: i32,
        skill_sub_level: i32,
        ctrl: bool,
        shift: bool,
        target_object_id: i32,
    },
    Interact {
        target_object_id: i32,
    },
    PickUp {
        item_object_id: i32,
    },
    Follow {
        target_object_id: i32,
    },
}

#[derive(Debug, Clone, Copy)]
pub struct SkillReuse {
    pub skill_level: i32,
    pub until_tick: u64,
    pub total_ms: i32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ReviveRequest {
    pub reviver: i32,
    pub restore_percent: f64,
    pub hp_percent: i32,
    pub mp_percent: i32,
    pub cp_percent: i32,
    pub is_pet: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SummonRequest {
    pub summoner_object_id: i32,
    /// Where the summoner stood when the prompt was sent, not where they are
    /// now.
    pub x: i32,
    pub y: i32,
    pub z: i32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SubClass {
    pub class_id: i32,
    /// 1..=`MaxSubclass`; 0 is reserved for the base class.
    pub class_index: i32,
    pub level: i32,
    pub exp: i64,
    pub sp: i64,
    pub vitality_points: i32,
    /// A dual slot is not held to `MaxSubclassLevel`.
    pub dual: bool,
}

pub const ORIGINAL_CLASS_VAR: &str = "OriginalClass";

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TeleportBookmark {
    pub id: i32,
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub icon: i32,
    pub tag: String,
    pub name: String,
}

#[derive(Debug, Clone, bevy_ecs::component::Component)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "the independent boolean fields of Java's `Player`"
)]
pub struct Player {
    pub object_id: i32,
    pub name: String,
    pub account: String,
    pub title: String,

    pub access_level: i32,
    /// A level-0 player keeps the client defaults, not the datapack's `User`
    /// title colour.
    pub name_color: i32,
    pub title_color: i32,
    pub hero_aura: bool,
    pub is_noble: bool,
    pub is_exalted: bool,
    pub is_good: bool,
    pub is_evil: bool,
    pub class_index: i32,
    /// Holds only the inactive slots; the active one's progress lives in
    /// `level`/`exp`/`sp`.
    pub subclasses: Vec<SubClass>,
    pub skills_by_index: rustc_hash::FxHashMap<i32, Vec<(i32, i32, i32)>>,
    pub team: u8,
    pub on_event: bool,
    pub on_solo_event: bool,
    pub registered_on_event: bool,
    /// Read it through `character::requests::active_requester`, which drops an
    /// expired request.
    pub active_request: Option<components::social::ActiveRequest>,
    pub request_expire_tick: u64,
    pub hennas_by_index: rustc_hash::FxHashMap<i32, Vec<(i32, i32)>>,
    pub shortcuts_by_index: rustc_hash::FxHashMap<i32, Vec<shortcut::Shortcut>>,
    pub base_level: i32,
    pub base_exp: i64,
    pub base_sp: i64,
    pub base_vitality_points: i32,
    pub original_class_id: Option<i32>,
    /// Set once from the login class; no class change resets it.
    pub fists_class_id: i32,
    pub is_hero: bool,
    pub true_hero: bool,
    pub visible_name: Option<String>,
    pub tele_mode: crate::enums::AdminTeleportType,
    /// Skips the next out-of-sync snap once, so a `FlyToLocation` slide is not
    /// reverted by the client's old position.
    pub blink_active: bool,
    pub last_server_position: (i32, i32, i32),
    pub cursor_key_movement: bool,
    /// Position reports are ignored until this tick; 0 = not falling.
    pub falling_until_tick: u64,

    pub level: i32,
    pub class_id: i32,
    pub base_class_id: i32,
    pub race: i32,
    pub is_female: bool,

    pub exp: i64,
    pub sp: i64,
    pub reputation: i32,
    pub pk_kills: i32,
    pub pvp_kills: i32,
    pub raidboss_points: i32,
    pub cursed_weapon_equipped_id: i32,
    /// Until set, the maximum talisman, brooch-jewel and agathion slots are
    /// reported (6/6/5).
    pub entered_world: bool,
    pub charges: i32,
    /// The scheduler cannot cancel, so each gain or spend bumps this and a
    /// decay task with an older value does nothing.
    pub charges_seq: u64,
    pub souls: i32,
    pub souls_seq: u64,
    pub vitality_points: i32,
    pub pccafe_points: i32,
    pub bookmark_slot: i32,
    pub bookmarks: std::collections::BTreeMap<i32, TeleportBookmark>,
    pub prime_points: i32,
    pub fame: i32,
    pub rec_have: i32,
    pub rec_left: i32,
    pub reco_two_hours_given: bool,
    pub reco_give_seq: u64,
    pub pc_cafe_seq: u64,

    pub clan_id: i32,
    pub clan_privs: i32,
    pub clan_leader: bool,
    /// A copy of the clan's data for packet builders; recompute it with
    /// `clan_leader` on every membership or level change.
    pub pledge_class: u8,
    pub clan_create_expiry_time: i64,
    pub clan_join_expiry_time: i64,
    pub create_date: String,
    pub power_grade: i32,
    pub ally_id: i32,
    /// 1 attacker, 2 defender, 0 uninvolved. Holds world-wide while the siege
    /// runs, not only inside the siege zone.
    pub siege_state: u8,
    pub siege_side: i32,
    /// 0 main pledge, -1 academy, 100/200 royal guard, 1001/1002/2001/2002
    /// knight order.
    pub pledge_type: i32,
    /// The joining level, not the current one; above 0 is what makes an academy
    /// member.
    pub lvl_joined_academy: i32,
    pub apprentice: i32,
    pub sponsor: i32,
    pub clan_crest_id: i32,
    pub clan_crest_large_id: i32,
    pub ally_crest_id: i32,

    pub face: i32,
    pub hair_style: i32,
    pub hair_color: i32,

    /// Must survive across casts: a scheduled cast task whose seq no longer
    /// matches does nothing.
    pub cast_seq: u64,

    pub pending_revive: bool,
    pub lost_exp_on_death: i64,
    pub online_time: i64,
    pub online_begin_ms: i64,
    pub last_access: i64,
    pub revive_request: Option<ReviveRequest>,
    pub summon_request: Option<SummonRequest>,
    /// Taken, not copied, by the summon effect, so a stale collar cannot summon
    /// a second pet.
    pub pending_pet_collar: Option<i32>,
    /// Object id, not item id: the answer destroys that exact stack.
    pub pending_mercenary_ticket: Option<i32>,
    pub teleporting: bool,
    pub jailed: bool,
    /// Sitting down flips it at once; standing up clears it only after the
    /// animation, so "seated" and "can act" differ.
    pub sitting: bool,
    /// Uses the `PACKAGE_SELL` store type, with its own list and bypasses.
    pub selling_buffs: bool,
    pub sell_buff_list: Vec<(i32, i64)>,
    pub last_petition_gm_name: Option<String>,
    pub snoop_listeners: Vec<i32>,
    pub snooped: Vec<i32>,
    pub gm_hidden: bool,
    pub quest_zone_id: i32,

    pub charged_shots: u8,
    pub auto_shots: Vec<i32>,

    pub mount_type: u8,
    pub mount_npc_id: i32,
    pub mount_level: i32,
    pub mount_feed: i32,
    pub mount_collar_object_id: i32,
    /// The tick of the next feed; 0 when no chain runs. A `MountFeedTick` that
    /// does not match is stale.
    pub mount_feed_due: u64,
    pub mount_uses_food: bool,
    pub char_info_pending: bool,
    pub known_relations: rustc_hash::FxHashMap<i32, (i32, bool)>,

    pub trade_refusal: bool,
    pub transform_id: i32,
    pub transform_display_id: i32,
    pub transform_flying: bool,

    pub agathion_id: i32,

    pub store_type: u8,

    /// Absolute world tick, 0 = not protected. Aggressive monsters ignore the
    /// player; this is not invulnerability.
    pub spawn_protect_end_tick: u64,
    /// Absolute world tick, 0 = none. Real invulnerability while it lasts.
    pub teleport_protect_end_tick: u64,
}

/// The mask is `1 << ordinal`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShotType {
    Soulshots = 0,
    Spiritshots = 1,
    BlessedSpiritshots = 3,
    FishSoulshots = 4,
    GoldFishSoulshots = 5,
}

impl ShotType {
    #[must_use]
    pub fn mask(self) -> u8 {
        1 << (self as u8)
    }
}

impl Player {
    #[must_use]
    pub fn base_template_class(&self) -> i32 {
        self.original_class_id.unwrap_or(self.base_class_id)
    }

    #[must_use]
    pub fn fists_item_id(&self) -> i32 {
        crate::ItemData::fists_item_id(self.fists_class_id)
    }

    #[must_use]
    pub fn is_subclass_active(&self) -> bool {
        self.class_index > 0
    }

    #[must_use]
    pub fn ability_points(&self) -> i32 {
        (self.level - 84).max(0)
    }

    #[must_use]
    pub fn is_dual_class_active(&self) -> bool {
        self.class_index > 0
            && self
                .subclasses
                .iter()
                .any(|s| s.class_index == self.class_index && s.dual)
    }

    #[must_use]
    pub fn has_dual_class(&self) -> bool {
        self.subclasses.iter().any(|s| s.dual)
    }

    #[must_use]
    pub fn dual_class(&self) -> Option<SubClass> {
        self.live_subclasses().into_iter().find(|s| s.dual)
    }

    #[must_use]
    pub fn live_subclasses(&self) -> Vec<SubClass> {
        self.subclasses
            .iter()
            .map(|s| {
                if s.class_index == self.class_index {
                    SubClass {
                        class_id: self.class_id,
                        level: self.level,
                        exp: self.exp,
                        sp: self.sp,
                        vitality_points: self.vitality_points,
                        ..*s
                    }
                } else {
                    *s
                }
            })
            .collect()
    }

    #[must_use]
    pub fn shown_name(&self) -> &str {
        self.visible_name.as_deref().unwrap_or(&self.name)
    }

    #[must_use]
    pub fn hides_clan(&self) -> bool {
        self.cursed_weapon_equipped_id != 0 || self.visible_name.is_some()
    }

    fn unless_hidden(&self, id: i32) -> i32 {
        if self.hides_clan() { 0 } else { id }
    }

    /// While a cursed weapon is held the wielder shows no pledge at all.
    #[must_use]
    pub fn visible_clan_id(&self) -> i32 {
        self.unless_hidden(self.clan_id)
    }

    #[must_use]
    pub fn visible_clan_crest_id(&self) -> i32 {
        self.unless_hidden(self.clan_crest_id)
    }

    #[must_use]
    pub fn visible_ally_id(&self) -> i32 {
        self.unless_hidden(self.ally_id)
    }

    #[must_use]
    pub fn visible_ally_crest_id(&self) -> i32 {
        self.unless_hidden(self.ally_crest_id)
    }

    #[must_use]
    pub fn is_registered_on_event(&self) -> bool {
        self.registered_on_event || self.on_event
    }

    #[must_use]
    pub fn is_gm(&self, data: &GameData) -> bool {
        data.admin.is_gm(self.access_level)
    }

    #[must_use]
    pub fn access_level_def<'a>(&self, data: &'a GameData) -> &'a AccessLevel {
        data.admin.access_level(self.access_level)
    }

    #[must_use]
    pub fn is_charged_shot(&self, shot: ShotType) -> bool {
        (self.charged_shots & shot.mask()) != 0
    }

    pub fn charge_shot(&mut self, shot: ShotType) -> bool {
        let was = self.is_charged_shot(shot);
        self.charged_shots |= shot.mask();
        !was
    }

    pub fn uncharge_shot(&mut self, shot: ShotType) -> bool {
        let was = self.is_charged_shot(shot);
        self.charged_shots &= !shot.mask();
        was
    }

    #[must_use]
    pub fn is_mounted(&self) -> bool {
        self.mount_type != 0
    }

    #[must_use]
    pub fn is_flying(&self) -> bool {
        self.mount_type == 2 || self.transform_flying
    }
}

#[derive(Debug, Clone)]
pub struct PlayerData {
    pub player: Player,
    pub position: Position,
    pub region: RegionCell,
    pub vitals: Vitals,
    pub player_vitals: PlayerVitals,
    pub base_stats: BaseStats,
    pub speeds: Speeds,
    pub collision: Collision,
    pub combat: CombatStats,
    pub buffs: Buffs,
    pub stat_modifiers: StatModifiers,
    pub inventory: Inventory,
    pub warehouse: inventory::Warehouse,
    pub freight: inventory::Freight,
    pub skills: SkillBook,
    pub skill_enchants: components::skills::SkillEnchants,
    pub henna: components::skills::HennaSlots,
    pub recipe_book: components::commerce::RecipeBook,
    pub class_bank: components::skills::ClassBank,
    pub variables: components::player::PlayerVariables,
    pub daily_missions: components::player::DailyMissionEntries,
    pub account_variables: components::player::AccountVariables,
    pub pets: components::summons::PlayerPets,
    pub summons: components::summons::PlayerSummons,
    pub summon_effects: components::summons::StoredSummonEffects,
    pub pet_inventory: inventory::PetInventory,
    pub shortcuts: Shortcuts,
    pub macros: Macros,
    pub friends: components::social::Friends,
    pub friend_memos: components::social::FriendMemos,
    pub contacts: components::social::Contacts,
    pub premium_items: components::social::PremiumItems,
    pub quests: components::social::Quests,
    pub reuses: Reuses,
    pub item_reuses: components::skills::ItemReuses,
    /// Not a component: a buff can only be applied once the character is in the
    /// world, so enter-world takes these before `spawn_into`.
    pub pending_buffs: Vec<rows::SkillBuffRow>,
    /// Filled whether or not `SkillCheckRemove` removed them; the login path
    /// reports them.
    pub illegal_skills: Vec<(i32, i32)>,
    pub expertise_penalty: components::stats::ExpertisePenalty,
    pub weight_penalty: components::stats::WeightPenalty,
}

pub struct PlayerView<'a> {
    pub p: &'a Player,
    pub pos: &'a Position,
    pub vitals: &'a Vitals,
    pub pvitals: &'a PlayerVitals,
    pub base: &'a BaseStats,
    pub speeds: &'a Speeds,
    pub collision: &'a Collision,
    pub combat: &'a CombatStats,
    pub inventory: &'a Inventory,
    pub pvp_flag: u8,
    pub in_matching_room: bool,
    pub mods: &'a StatModifiers,
    pub skills: &'a SkillBook,
    pub cursed_weapon_level: u8,
    /// `false` from [`Self::of`], which cannot see zones, so packet builders
    /// must use `game_loop::character::player_info::player_view`.
    pub in_water: bool,
    pub variables: Option<&'a components::player::PlayerVariables>,
    pub vehicle: Option<&'a boat::InVehicle>,
    pub invisible: bool,
    /// 0 unless the clan owns a castle or clan hall; 0 from [`Self::of`].
    pub clan_crest_large_id: i32,
}

impl<'a> PlayerView<'a> {
    #[must_use]
    pub fn ability_points_used(&self) -> i32 {
        let key = if self.p.is_dual_class_active() {
            components::player::ABILITY_POINTS_USED_DUAL_CLASS
        } else {
            components::player::ABILITY_POINTS_USED_MAIN_CLASS
        };
        self.variables.map_or(0, |v| v.get_int(key, 0))
    }

    pub fn of(objects: &'a crate::store::EntityStore, object_id: i32) -> Option<Self> {
        Some(Self {
            p: objects.get_component::<Player>(&object_id)?,
            pos: objects.get_component::<Position>(&object_id)?,
            vitals: objects.get_component::<Vitals>(&object_id)?,
            pvitals: objects.get_component::<PlayerVitals>(&object_id)?,
            base: objects.get_component::<BaseStats>(&object_id)?,
            speeds: objects.get_component::<Speeds>(&object_id)?,
            collision: objects.get_component::<Collision>(&object_id)?,
            combat: objects.get_component::<CombatStats>(&object_id)?,
            inventory: objects.get_component::<Inventory>(&object_id)?,
            pvp_flag: objects
                .get_component::<components::combat::PvpState>(&object_id)
                .map_or(0, |s| s.flag),
            in_matching_room: objects
                .has_component::<components::social::InMatchingRoom>(&object_id),
            in_water: false,
            mods: objects.get_component::<StatModifiers>(&object_id)?,
            skills: objects.get_component::<SkillBook>(&object_id)?,
            cursed_weapon_level: 0,
            variables: objects.get_component::<components::player::PlayerVariables>(&object_id),
            vehicle: objects.get_component::<boat::InVehicle>(&object_id),
            invisible: objects
                .get_component::<components::player::AdminFlags>(&object_id)
                .is_some_and(|f| f.hidden),
            clan_crest_large_id: 0,
        })
    }
}

impl PlayerData {
    #[must_use]
    pub fn view(&self) -> PlayerView<'_> {
        PlayerView {
            p: &self.player,
            pos: &self.position,
            vitals: &self.vitals,
            pvitals: &self.player_vitals,
            base: &self.base_stats,
            speeds: &self.speeds,
            collision: &self.collision,
            combat: &self.combat,
            inventory: &self.inventory,
            pvp_flag: 0,
            in_matching_room: false,
            in_water: false,
            mods: &self.stat_modifiers,
            skills: &self.skills,
            cursed_weapon_level: 0,
            variables: Some(&self.variables),
            vehicle: None,
            invisible: false,
            clan_crest_large_id: 0,
        }
    }
}

impl Player {
    /// Divided in `f32`, then widened, so the wire carries float precision.
    #[must_use]
    pub fn exp_percent(&self, data: &GameData) -> f64 {
        let base = data.experience.exp_for_level(self.level);
        let next = data.experience.exp_for_level(self.level + 1);
        if next - base <= 0 {
            0.0
        } else {
            f64::from((self.exp - base).to_f32() / (next - base).to_f32())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::clan::ClanWarState;
    use super::item_auction::AuctionState;
    use super::party::LootRule;
    use super::siege::SiegeClanType;
    use std::fmt::Debug;

    fn assert_ids<T: Copy + PartialEq + Debug, I: Copy + PartialEq + Debug>(
        id_of: impl Fn(T) -> I,
        from_id: impl Fn(I) -> Option<T>,
        ids: &[(T, I)],
        strangers: &[I],
    ) {
        for &(value, id) in ids {
            assert_eq!(id_of(value), id, "{value:?}");
            assert_eq!(from_id(id), Some(value));
        }
        for &id in strangers {
            assert_eq!(
                from_id(id),
                None,
                "{id:?} is no {}",
                std::any::type_name::<T>()
            );
        }
    }

    #[test]
    fn stored_ids_match_java_and_round_trip() {
        // `OWNER` is -1, not an ordinal.
        assert_ids(
            |kind: SiegeClanType| kind.as_db(),
            SiegeClanType::from_db,
            &[
                (SiegeClanType::Owner, -1),
                (SiegeClanType::Defender, 0),
                (SiegeClanType::Attacker, 1),
                (SiegeClanType::DefenderPending, 2),
            ],
            &[i32::MIN, -2, 3, i32::MAX],
        );
        assert_ids(
            |rule: LootRule| rule.id(),
            LootRule::from_id,
            &[
                (LootRule::FindersKeepers, 0),
                (LootRule::Random, 1),
                (LootRule::RandomIncludingSpoil, 2),
                (LootRule::ByTurn, 3),
                (LootRule::ByTurnIncludingSpoil, 4),
            ],
            &[i32::MIN, -1, 5, i32::MAX],
        );
        assert_ids(
            |state: AuctionState| state.state_id(),
            AuctionState::from_state_id,
            &[
                (AuctionState::Created, 0),
                (AuctionState::Started, 1),
                (AuctionState::Finished, 2),
            ],
            &[i8::MIN, -1, 3, i8::MAX],
        );
        assert_ids(
            |state: ClanWarState| state.id(),
            |id| Some(ClanWarState::from_i32(id)),
            &[
                (ClanWarState::Declaration, 0),
                (ClanWarState::BloodDeclaration, 1),
                (ClanWarState::Mutual, 2),
                (ClanWarState::Win, 3),
                (ClanWarState::Loss, 4),
                (ClanWarState::Tie, 5),
            ],
            &[],
        );
        for id in [i32::MIN, -1, 6, i32::MAX] {
            let state = ClanWarState::from_i32(id);
            assert_eq!(state, ClanWarState::Declaration, "an unknown state, {id}");
        }
    }
}

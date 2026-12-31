use crate::GameData;
use crate::model::region::region_of;
use crate::npc_data::NpcTemplate;

/// Tests change templates after a spawn, so there the facts are read from the
/// template. Benches have `test-support` too and must take the production path.
const FACTS_FROM_TEMPLATE: bool = cfg!(all(
    any(test, feature = "test-support"),
    not(feature = "bench-api")
));

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum NpcIntention {
    #[default]
    Active,
    Attack,
    /// The AI does not think in this state until arrival, which keeps a `Fear`
    /// flight from being turned back into a chase.
    MoveTo,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct AggroInfo {
    pub hate: f64,
    pub damage: f64,
}

#[derive(Debug, Clone, bevy_ecs::component::Component)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "the independent boolean fields of Java's `Npc` and `Attackable`"
)]
pub struct Npc {
    pub object_id: i32,
    pub npc_id: i32,
    pub respawn_secs: i32,
    pub respawn_random_secs: i32,
    pub spawn_loc: (i32, i32, i32),
    pub spawn_ref: (usize, usize, usize),
    /// 0 = none. Copied, not read through `spawn_ref`: runtime spawns carry a
    /// placeholder `(0, 0, 0)`.
    pub chase_range: i32,
    pub script_value: i32,
    pub vars: rustc_hash::FxHashMap<String, i32>,
    /// Wins over the template's title and over the level and aggression
    /// decoration.
    pub title_override: Option<String>,
    /// The client's own strings shown in place of the name and title, `$s1`
    /// being the title; 0 = none.
    pub name_string: i32,
    pub title_string: i32,
    pub rhand_override: Option<i32>,
    pub lhand_override: Option<i32>,
    pub show_summon_animation: bool,
    /// Set by a successful unlock. It picks the drop table: a chest beaten open
    /// rolls another npc id's list.
    pub special_drop: bool,
    /// Cleared by an unlock: the chest gives loot but no exp/sp.
    pub must_reward_exp_sp: bool,
    /// The clan whose crest a tax zone NPC wears; 0 = none.
    pub crest_clan_id: i32,
    /// The player a clone looks like (`NpcInfo` CLONE block); 0 for any other
    /// NPC.
    pub clone_object_id: i32,
    pub pvp_flag: u8,
    /// Only a fake player's ever changes: it drops for killing an unflagged
    /// player, which makes it a free kill.
    pub reputation: i32,
    /// 0 = not spoiled.
    pub spoiler_object_id: i32,
    /// `(item id, count)` rolled at death. `None` before that and once handed
    /// out; `Some` = sweep is active.
    pub sweep_items: Option<Vec<(i32, i64)>>,
    /// `Plunder` rolled the sweep loot on the live mob, so death must not roll
    /// it again.
    pub plundered: bool,
    /// `seeder_object_id` 0 = unsown.
    pub seed_id: i32,
    pub seeder_object_id: i32,
    pub seeded: bool,
    pub harvest_item: Option<(i32, i64)>,
    /// Only the glow of the weapon in hand, rolled once per life.
    pub enchant_effect: i32,
    pub team: u8,
    pub display_effect: i32,
    pub champion: bool,
    pub attackable_ai: bool,
    pub friendly_ai: bool,
    pub is_guard: bool,
    pub is_defender: bool,
    pub random_animation: bool,
    pub attackable: bool,
    /// Tick the corpse decays, for the old-corpse check on sweep; 0 = no corpse
    /// pending.
    pub decay_at_tick: u64,
    pub soulshot_amount: i32,
    pub spiritshot_amount: i32,
    pub transform_id: i32,
    pub transform_display_id: i32,
    pub transform_flying: bool,
}

/// `respawn_secs` 0 = never comes back; else it is placed again that long after
/// its corpse decays.
#[derive(Debug, Clone, Copy, PartialEq, Eq, bevy_ecs::component::Component)]
pub struct RuntimeSpawn {
    pub npc_id: i32,
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub heading: i32,
    pub respawn_secs: i32,
    /// Written to the `Others` spawn file, so a deletion takes its line out
    /// again.
    pub permanent: bool,
}

#[derive(Debug, Clone, Copy, bevy_ecs::component::Component)]
pub struct NpcAi {
    pub intention: NpcIntention,
    /// Starts at -10 and climbs as it thinks; aggro range scans act only from
    /// 0.
    pub global_aggro: i32,
    pub attack_timeout_tick: u64,
    pub next_animation_tick: Option<u64>,
    /// All social broadcasts share a 6 s floor.
    pub last_social_tick: u64,
    /// A cast task carrying a stale seq was aborted or superseded and does
    /// nothing.
    pub cast_seq: u64,
    pub chaos_time: i32,
    /// 0 = none. A plain `moveTo` keeps it.
    pub target: i32,
    /// The offset of the last `moveToPawn`, never below 10; 0 after a plain
    /// `moveTo` or on a geodata route.
    pub pawn_offset: i32,
    /// Set while the think runs, so an arrival raised inside it does not think
    /// again.
    pub thinking: bool,
}

impl Default for NpcAi {
    fn default() -> Self {
        Self {
            intention: NpcIntention::Active,
            global_aggro: -10,
            attack_timeout_tick: 0,
            next_animation_tick: None,
            last_social_tick: 0,
            cast_seq: 0,
            chaos_time: 0,
            target: 0,
            pawn_offset: 0,
            thinking: false,
        }
    }
}

/// Absent = the template's `talkable` decides.
#[derive(Debug, Clone, Copy, bevy_ecs::component::Component)]
pub struct Talkable(pub bool);

/// Keep a deterministic hasher: `most_hated` breaks ties by iteration order,
/// which must be the same on every run.
#[derive(Debug, Clone, Default, bevy_ecs::component::Component)]
pub struct AggroList(pub rustc_hash::FxHashMap<i32, AggroInfo>);

impl AggroList {
    /// Does not check that the entry is alive; callers do.
    #[must_use]
    pub fn most_hated(&self) -> Option<i32> {
        self.0
            .iter()
            .filter(|(_, info)| info.hate > 0.0)
            .max_by(|a, b| {
                a.1.hate
                    .partial_cmp(&b.1.hate)
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
            .map(|(&id, _)| id)
    }
}

#[expect(
    clippy::struct_excessive_bools,
    reason = "the flags the NPC packets write"
)]
pub struct NpcView<'a> {
    pub npc: &'a Npc,
    pub pos: &'a crate::model::components::space::Position,
    pub vitals: &'a crate::model::components::stats::Vitals,
    pub speeds: &'a crate::model::components::stats::Speeds,
    pub untargetable: bool,
    pub in_combat: bool,
    pub invisible: bool,
    /// [`NpcView::of`] leaves this false: the `NpcInfo` builders fill it with
    /// `visibility::in_water_zone`.
    pub in_water: bool,
    pub team: u8,
    pub pacified: bool,
    /// `None` only for a bare test object, which falls back to the template.
    pub combat: Option<&'a crate::model::components::stats::CombatStats>,
}

impl<'a> NpcView<'a> {
    pub fn of(objects: &'a crate::store::EntityStore, object_id: i32) -> Option<Self> {
        let npc = objects.get_component::<Npc>(&object_id)?;
        let team = match objects
            .get_component::<crate::model::components::summons::Doppelganger>(&object_id)
        {
            Some(d) => objects
                .get_component::<crate::model::Player>(&d.owner)
                .map_or(0, |p| p.team),
            None => npc.team,
        };
        Some(Self {
            npc,
            team,
            pos: objects.get_component::<crate::model::components::space::Position>(&object_id)?,
            vitals: objects.get_component::<crate::model::components::stats::Vitals>(&object_id)?,
            speeds: objects.get_component::<crate::model::components::stats::Speeds>(&object_id)?,
            untargetable: objects
                .get_component::<crate::model::components::player::AdminFlags>(&object_id)
                .is_some_and(|f| f.untargetable),
            in_combat: objects
                .get_component::<crate::model::components::combat::AttackState>(&object_id)
                .is_some_and(|a| a.auto_attacking),
            invisible: objects
                .has_component::<crate::model::components::space::HiddenNpc>(&object_id),
            in_water: false,
            pacified: objects
                .get_component::<crate::model::components::skills::Buffs>(&object_id)
                .is_some_and(|b| {
                    b.0.iter()
                        .any(|x| x.effect_flags & crate::model::skill::effect_flag::PASSIVE != 0)
                }),
            combat: objects
                .get_component::<crate::model::components::stats::CombatStats>(&object_id),
        })
    }
}

pub type NpcExtra = (
    crate::model::components::space::Position,
    crate::model::components::space::RegionCell,
    crate::model::components::stats::Vitals,
    crate::model::components::stats::Speeds,
    crate::model::components::space::Collision,
    crate::model::components::combat::AttackState,
    NpcAi,
    AggroList,
    crate::model::components::skills::Buffs,
);

impl Npc {
    #[must_use]
    pub fn template<'a>(&self, data: &'a GameData) -> Option<&'a NpcTemplate> {
        data.npc_data.get(self.npc_id)
    }

    pub fn attackable_ai(&self, data: &GameData) -> bool {
        if FACTS_FROM_TEMPLATE {
            self.template(data)
                .is_some_and(NpcTemplate::runs_attackable_ai)
        } else {
            self.attackable_ai
        }
    }

    #[must_use]
    pub fn friendly_ai(&self, data: &GameData) -> bool {
        if FACTS_FROM_TEMPLATE {
            self.template(data)
                .is_some_and(|t| t.type_name == "FriendlyNpc")
        } else {
            self.friendly_ai
        }
    }

    #[must_use]
    pub fn is_guard(&self, data: &GameData) -> bool {
        if FACTS_FROM_TEMPLATE {
            self.template(data)
                .is_some_and(super::super::npc_data::NpcTemplate::is_guard)
        } else {
            self.is_guard
        }
    }

    #[must_use]
    pub fn is_defender(&self, data: &GameData) -> bool {
        if FACTS_FROM_TEMPLATE {
            self.template(data)
                .is_some_and(|t| is_defender_type(&t.type_name))
        } else {
            self.is_defender
        }
    }

    #[must_use]
    pub fn random_animation(&self, data: &GameData) -> bool {
        if FACTS_FROM_TEMPLATE {
            self.template(data)
                .is_some_and(|t| t.random_animation && !never_animates(&t.type_name))
        } else {
            self.random_animation
        }
    }

    #[must_use]
    pub fn attackable(&self, data: &GameData) -> bool {
        if FACTS_FROM_TEMPLATE {
            self.template(data).is_some_and(|t| t.attackable)
        } else {
            self.attackable
        }
    }

    #[doc(hidden)]
    #[must_use]
    pub fn for_test(
        object_id: i32,
        npc_id: i32,
        x: i32,
        y: i32,
        z: i32,
        max_hp: i32,
        max_mana: i32,
    ) -> (Self, NpcExtra) {
        use crate::model::components::combat::AttackState;
        use crate::model::components::space::{Collision, Position, RegionCell};
        use crate::model::components::stats::{Speeds, Vitals};
        let npc = Self {
            object_id,
            npc_id,
            respawn_secs: 0,
            respawn_random_secs: 0,
            spawn_loc: (x, y, z),
            spawn_ref: (0, 0, 0),
            chase_range: 0,
            script_value: 0,
            vars: rustc_hash::FxHashMap::default(),
            title_override: None,
            name_string: 0,
            title_string: 0,
            rhand_override: None,
            lhand_override: None,
            show_summon_animation: false,
            special_drop: false,
            must_reward_exp_sp: true,
            spoiler_object_id: 0,
            decay_at_tick: 0,
            crest_clan_id: 0,
            clone_object_id: 0,
            pvp_flag: 0,
            reputation: 0,
            sweep_items: None,
            plundered: false,
            seed_id: 0,
            seeder_object_id: 0,
            seeded: false,
            harvest_item: None,
            enchant_effect: 0,
            team: 0,
            display_effect: 0,
            champion: false,
            attackable_ai: false,
            friendly_ai: false,
            is_guard: false,
            is_defender: false,
            random_animation: false,
            attackable: false,
            soulshot_amount: 0,
            spiritshot_amount: 0,
            transform_id: 0,
            transform_display_id: 0,
            transform_flying: false,
        };
        let extra = (
            Position {
                x,
                y,
                z,
                heading: 0,
            },
            RegionCell(region_of(x, y, z)),
            Vitals::hp_full(max_hp, max_mana),
            Speeds {
                run_spd: 120.0,
                walk_spd: 60.0,
                swim_run_spd: 0.0,
                swim_walk_spd: 0.0,
                move_multiplier: 1.0,
                base_run_spd: 120.0,
                base_walk_spd: 60.0,
                base_swim_run_spd: 0.0,
                base_swim_walk_spd: 0.0,
                running: false,
                swimming: false,
                swamp_multiplier: 1.0,
            },
            Collision {
                radius: 8.0,
                height: 15.0,
            },
            AttackState::default(),
            NpcAi::default(),
            AggroList::default(),
            crate::model::components::skills::Buffs::default(),
        );
        (npc, extra)
    }
}

#[must_use]
pub fn is_defender_type(type_name: &str) -> bool {
    matches!(type_name, "Defender" | "FortCommander")
}

#[must_use]
pub fn never_animates(type_name: &str) -> bool {
    matches!(
        type_name,
        "Chest" | "Defender" | "FortCommander" | "FortLogistics"
    )
}

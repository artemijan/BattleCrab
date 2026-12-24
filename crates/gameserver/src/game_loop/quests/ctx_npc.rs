//! `QuestCtx` NPC manipulation: spawn/despawn, casts, retargeting, NPC
//! variables/say and quest timers.

use super::QuestCtx;
use super::load_quest_html;
use crate::game_loop::helpers::client_for_player;
use crate::game_loop::helpers::hp_fraction;
use crate::game_loop::net::broadcast;
use crate::game_loop::npc::cast;
use crate::game_loop::space::position::maybe_position;
use crate::game_loop::space::position::pos_of;
use crate::model::components::social::QuestTimerSeqs;
use crate::model::components::social::Quests;
use crate::model::inventory::Inventory;
use crate::model::quest::state;
use crate::network::server_packets;
use crate::scheduler::ScheduledTask;
use crate::scheduler::ms_to_ticks;
use crate::world::World;

impl<'w> QuestCtx<'w> {
    /// `Attackable.isSpoiled()` — whether a Spoil landed on the involved NPC.
    /// Quest 417 (the Scavenger path) pays out only on spoiled corpses.
    pub fn npc_is_spoiled(&self) -> bool {
        self.world
            .objects
            .get_component::<crate::model::npc::Npc>(&self.npc)
            .is_some_and(|n| n.spoiler_object_id != 0)
    }

    /// `Attackable.getSpoilerObjectId()`.
    pub fn npc_spoiler_object_id(&self) -> i32 {
        self.world
            .objects
            .get_component::<crate::model::npc::Npc>(&self.npc)
            .map(|n| n.spoiler_object_id)
            .unwrap_or(0)
    }

    /// `npc.deleteMe()` — remove the involved NPC from the world.
    pub fn delete_npc(&mut self) {
        self.delete_npc_of(self.npc);
    }

    /// `npc.deleteMe()` on any NPC: a leader's escort goes with it, then
    /// `onDecay`, so a spawn-list NPC comes back
    /// after its line's respawn time (`Spawn.decreaseCount`), as in Java.
    pub fn delete_npc_of(&mut self, npc: i32) {
        if self.simulated {
            return;
        }
        crate::game_loop::npc::delete_me(self.world, npc);
    }

    /// `addSpawn(npcId, npc, randomOffset, 0, …)` followed by
    /// `addAttackPlayerDesire(spawned, player)` — the quest-ambush primitive.
    /// Spawns beside the NPC the player is talking to and sets the newcomer on
    /// them.
    ///
    /// `random_offset` reproduces Java's `Rnd.get(50, 100)` per axis with an
    /// independent sign, so a group of ambushers doesn't stack on one point.
    pub fn spawn_attacker(&mut self, npc_id: i32, random_offset: bool) -> Option<i32> {
        let target = self.player;
        self.spawn_attacker_on(npc_id, random_offset, target)
    }

    /// As [`spawn_attacker`](Self::spawn_attacker) but aims the newcomer at a
    /// specific playable — `addAttackPlayerDesire(spawned, attacker)` where
    /// Java picked the summon over its owner.
    pub fn spawn_attacker_on(
        &mut self,
        npc_id: i32,
        random_offset: bool,
        target_oid: i32,
    ) -> Option<i32> {
        let spawned = self.spawn_near_npc(npc_id, random_offset)?;
        crate::game_loop::ai::seed_attack(self.world, spawned, target_oid);
        Some(spawned)
    }

    /// `player.getAnyServitor()` — the acting player's summoned servitor, `None`
    /// if none is out. The counterpart to [`attack_is_summon`], for the
    /// servitor-duel quests (230) that pit a summon against a rival NPC.
    ///
    /// [`attack_is_summon`]: Self::attack_is_summon
    pub fn owner_servitor(&self) -> Option<i32> {
        crate::game_loop::servitor::first_servitor(self.world, self.player)
    }

    /// `player.getPet()` → its `getControlObjectId()`: the object id of the
    /// collar (a Dragonflute, in quest 421) that summoned the pet, or `None`
    /// when no *pet* is out. A servitor is not a pet — this is the
    /// item-summoned companion only, whose identity quest 421 binds its
    /// hatchling to (`summon.getControlObjectId() == fluteObjectId`).
    pub fn pet_control_object_id(&self) -> Option<i32> {
        let pet = crate::game_loop::servitor::pet_of(self.world, self.player)?;
        self.world
            .objects
            .get_component::<crate::model::components::summons::PetOf>(&pet)
            .map(|p| p.collar_object_id)
    }

    /// Java's `isSummon ? killer.getServitors()…orElse(getPet()) : killer` —
    /// the **Playable** that actually landed the blow, which is what the
    /// ambush scripts set their spawn on. Falls back to the player when the
    /// summon has already gone (Java's `orElse` chain can yield null; a null
    /// target there simply means no desire is set).
    pub fn killing_playable(&self) -> i32 {
        if !self.attack_is_summon {
            return self.player;
        }
        crate::game_loop::servitor::first_servitor(self.world, self.player)
            .or_else(|| crate::game_loop::servitor::pet_of(self.world, self.player))
            .unwrap_or(self.player)
    }

    /// `player.hasSummon()` — a pet or a servitor is out.
    pub fn has_summon(&self) -> bool {
        crate::game_loop::servitor::pet_of(self.world, self.player).is_some()
            || crate::game_loop::servitor::first_servitor(self.world, self.player).is_some()
    }

    /// `player.getInventory().getItemByItemId(id).getObjectId()` — the object id
    /// of the first inventory item of `item_id`, `None` if absent.
    pub fn item_object_id(&self, item_id: i32) -> Option<i32> {
        self.world
            .objects
            .get_component::<Inventory>(&self.player)
            .and_then(|inv| inv.first_of_item(item_id).map(|i| i.object_id))
    }

    /// `getItemByItemId(id).getEnchantLevel()` — the enchant level of the first
    /// inventory item of `item_id`, `None` if absent. Quest 421 reads a
    /// Dragonflute's enchant level as its hatchling's level.
    pub fn item_enchant_level(&self, item_id: i32) -> Option<i32> {
        self.world
            .objects
            .get_component::<Inventory>(&self.player)
            .and_then(|inv| inv.first_of_item(item_id).map(|i| i.enchant_level))
    }

    /// `startQuestTimer("DESPAWN…", delay, npc, null)` for a **spawned** NPC:
    /// schedule its deletion `delay_ms` from now. Unlike [`start_quest_timer`],
    /// which fires `on_timer` carrying the in-context NPC, this deletes an
    /// arbitrary spawned actor with no script round-trip — quest 421's Soul of
    /// Tree Guardian ambush arms one per guardian.
    ///
    /// [`start_quest_timer`]: Self::start_quest_timer
    /// Java `LocationUtil.checkIfInRange(range, npc, player, includeZ)`:
    /// both in the same instance, and the distance measured centre to centre
    /// within `range` plus both collision radii. Scripts whose Java calls
    /// `checkIfInRange` use this; [`Self::in_range_of_npc`] is the plain
    /// `isInsideRadius2D/3D` distance.
    pub fn check_if_in_range(&self, other_oid: i32, range: i32, include_z: bool) -> bool {
        use crate::game_loop::helpers::instance_of;
        use crate::model::components::space::Collision;
        if instance_of(self.world, self.npc) != instance_of(self.world, other_oid) {
            return false;
        }
        let radius = |oid: i32| {
            self.world
                .objects
                .get_component::<Collision>(&oid)
                .map_or(0.0, |c| c.radius)
        };
        let reach = f64::from(range) + radius(self.npc) + radius(other_oid);
        self.within(other_oid, reach, include_z)
    }

    /// Java `isInsideRadius2D/3D(npc, range)` for the quest ctx's own pair
    /// (centre to centre, no radii, any instance) — the guard most `onKill`
    /// bodies open with, so a party member farming on the other side of the
    /// map does not collect. `include_z` picks 3D. Scripts whose Java calls
    /// `checkIfInRange` use [`Self::check_if_in_range`].
    pub fn in_range_of_npc(&self, other_oid: i32, range: i32, include_z: bool) -> bool {
        self.within(other_oid, f64::from(range), include_z)
    }

    fn within(&self, other_oid: i32, range: f64, include_z: bool) -> bool {
        let pos = |oid: i32| {
            self.world
                .objects
                .get_component::<crate::model::components::space::Position>(&oid)
                .map(|p| (p.x as f64, p.y as f64, p.z as f64))
        };
        let (Some(a), Some(b)) = (pos(self.npc), pos(other_oid)) else {
            // A dead or despawned actor is not "in range" — refusing is the
            // safe answer for a reward gate.
            return false;
        };
        let (dx, dy) = (a.0 - b.0, a.1 - b.1);
        let d2 = dx * dx + dy * dy + if include_z { (a.2 - b.2).powi(2) } else { 0.0 };
        d2 <= range * range
    }

    /// `World.getVisibleObjectsInRange(npc, Npc.class, range)` filtered to one
    /// NPC id: the living NPCs of `npc_id` within `range` of the involved NPC,
    /// measured as [`Self::in_range_of_npc`] does, with z.
    pub fn npcs_near(&self, npc_id: i32, range: i32) -> Vec<i32> {
        self.world
            .npcs_by_id
            .get(&npc_id)
            .into_iter()
            .flatten()
            .copied()
            .filter(|&oid| {
                oid != self.npc
                    && !crate::game_loop::helpers::is_dead(self.world, oid)
                    && self.in_range_of_npc(oid, range, true)
            })
            .collect()
    }

    pub fn schedule_despawn(&mut self, npc_oid: i32, delay_ms: u64) {
        if self.simulated {
            return;
        }
        let fire_at = self.world.tick + ms_to_ticks(delay_ms);
        self.world
            .scheduler
            .schedule(fire_at, ScheduledTask::DespawnNpc { npc_oid });
    }

    /// `addAttackPlayerDesire(npc, target)` on the **in-context NPC** — send it
    /// after `target_oid` (a servitor, in quest 230's arcana duels), the mirror
    /// of [`spawn_attacker`](Self::spawn_attacker) which seeds a *spawned* NPC.
    pub fn make_npc_attack(&mut self, target_oid: i32) {
        if self.simulated {
            return;
        }
        crate::game_loop::ai::seed_attack(self.world, self.npc, target_oid);
    }

    /// `npc.broadcastSay(NPC_GENERAL, text)` — a literal-text chat bubble from
    /// the in-context NPC (e.g. the Saga finale boss's retreat cry).
    pub fn npc_say_text(&self, text: &str) {
        if self.simulated {
            return;
        }
        crate::game_loop::npc::say::npc_say_text(self.world, self.npc, text);
    }

    /// The same literal-text bubble, but from an *arbitrary* npc — a spawned
    /// finale actor rather than the in-context one.
    pub fn broadcast_npc_text(&self, npc_oid: i32, text: &str) {
        if self.simulated {
            return;
        }
        crate::game_loop::npc::say::npc_say_text(self.world, npc_oid, text);
    }

    /// Seed aggro from an arbitrary npc onto a target (npc-vs-npc), for the Saga
    /// finale where the companion and boss duel each other.
    pub fn seed_npc_attack(&mut self, npc_oid: i32, target_oid: i32) {
        if self.simulated {
            return;
        }
        crate::game_loop::ai::seed_attack(self.world, npc_oid, target_oid);
    }

    /// `npc.getCurrentHp() / npc.getMaxHp()` for the in-context NPC, as a
    /// fraction in `0.0..=1.0`. A missing or zero-max target reads as full
    /// health, so an HP *threshold* test fails closed rather than firing on
    /// every NPC the script cannot see.
    pub fn npc_hp_ratio(&self) -> f64 {
        hp_fraction(self.world, self.npc).unwrap_or(1.0)
    }

    /// `npc.setTarget(target); npc.doCast(skill)` — a **real** cast by an NPC,
    /// with the skill's effects, not just its animation.
    ///
    /// The counterpart to [`cast_visual_at`], and the difference is the whole
    /// point: `cast_visual_at` broadcasts a `MagicSkillUse` and nothing
    /// happens, while this routes through the same `npc_cast::start_cast` the
    /// boss AIs use, so the target really is rooted / poisoned / cursed. Reach
    /// for the visual one only where Java's call is a bare `broadcastPacket`.
    ///
    /// Returns whether the cast started. It will not when the skill id is
    /// absent from the datapack or `check_use_conditions` refuses — Java's
    /// `doCast` runs its own checks and quietly does nothing on failure, so a
    /// caller that ignores the result matches it.
    ///
    /// [`cast_visual_at`]: QuestCtx::cast_visual_at
    pub fn npc_cast(
        &mut self,
        caster_oid: i32,
        target_oid: i32,
        skill_id: i32,
        level: i32,
    ) -> bool {
        !self.simulated && cast::cast_skill(self.world, caster_oid, target_oid, skill_id, level)
    }

    /// `npc.isSkillDisabled(skill)`: a lock or a live reuse on that skill (an
    /// unknown skill counts as disabled — Java's holder would be null).
    pub fn npc_skill_disabled(&self, npc: i32, skill_id: i32, level: i32) -> bool {
        crate::game_loop::skills::skill_by_id(self.world, skill_id, level).is_none_or(|skill| {
            crate::game_loop::skills::cast::is_skill_disabled(self.world, npc, &skill)
        })
    }

    /// `<caster>.broadcastPacket(new MagicSkillUse(caster, target, skillId,
    /// level, hitTime, reuse))` — one visual cast from `caster_oid` aimed at
    /// `target_oid`, shown to everyone nearby.
    ///
    /// Distinct from [`cast_visual`], which emits *two* self-casts (one on the
    /// player, one on the in-context NPC). Java's quest scripts mostly want
    /// this shape instead: quest 125's Ulu Kaimu casts at the player
    /// (`npc → player`), quest 235's mixing flash is the player on themselves
    /// (`player → player`). Passing the same oid twice gives the self-cast.
    ///
    /// `reuse_delay` is Java's sixth argument (0 for most scripts, 1 for the
    /// Saving Santa and Sanctum of the Lords of Dawn casts); it goes on the
    /// wire as the packet's reuse delay.
    ///
    /// [`cast_visual`]: QuestCtx::cast_visual
    pub fn cast_visual_at(
        &self,
        caster_oid: i32,
        target_oid: i32,
        skill_id: i32,
        level: i32,
        hit_time: i32,
        reuse_delay: i32,
    ) {
        if self.simulated {
            return;
        }
        let at = |oid: i32| {
            self.world
                .objects
                .get_component::<crate::model::components::space::Position>(&oid)
                .map(|p| (oid, p.x, p.y, p.z))
        };
        let (Some(caster), Some(target)) = (at(caster_oid), at(target_oid)) else {
            return;
        };
        let pkt = server_packets::magic_skill_use_raw(
            caster,
            target,
            skill_id,
            level,
            hit_time,
            reuse_delay,
            crate::game_loop::skills::cast::skill_world_position(self.world, caster_oid),
        );
        broadcast::broadcast_from(self.world, caster_oid, &pkt);
    }

    /// L2J's `Cast(npc, player, skillId, level)` — a purely visual self-cast
    /// `MagicSkillUse` shown on **both** the in-context NPC and the player, to
    /// everyone nearby. The Saga rite uses it for the tablet progression glow
    /// (4546) and the final transform flash (4339).
    pub fn cast_visual(&self, skill_id: i32, level: i32) {
        if self.simulated {
            return;
        }
        for oid in [self.player, self.npc] {
            let pos = maybe_position(self.world, oid);
            if let Some(pos) = pos {
                let pkt = server_packets::magic_skill_use_raw(
                    (oid, pos.x, pos.y, pos.z),
                    (oid, pos.x, pos.y, pos.z),
                    skill_id,
                    level,
                    6000,
                    0,
                    crate::game_loop::skills::cast::skill_world_position(self.world, oid),
                );
                broadcast::broadcast_from(self.world, oid, &pkt);
            }
        }
    }

    /// Whether the object `oid` is dead (or gone). Used by the arcana-duel
    /// `KILLED_ATTACKER` timer to tell whether the challenger's servitor fell.
    pub fn is_oid_dead(&self, oid: i32) -> bool {
        self.world
            .objects
            .get_component::<crate::model::components::stats::Vitals>(&oid)
            .is_none_or(|v| v.dead)
    }

    /// `addSpawn(npcId, x, y, z, …)` + `addAttackPlayerDesire` — a hostile spawn
    /// at a **fixed world position** rather than beside the in-context NPC (which
    /// is what [`spawn_attacker`](Self::spawn_attacker) does). Quest 231's
    /// teleport ambush conjures its King Bugbears at the arrival spot.
    pub fn spawn_attacker_at(&mut self, npc_id: i32, x: i32, y: i32, z: i32) -> Option<i32> {
        if self.simulated {
            return None;
        }
        let spawned = spawn_world_npc(self.world, npc_id, x, y, z, -1)?;
        self.link_summoned(spawned);
        crate::game_loop::ai::seed_attack(self.world, spawned, self.player);
        Some(spawned)
    }

    /// `addSpawn(npcId, npc, randomOffset, 0, …)` **without**
    /// `addAttackPlayerDesire` — the newcomer appears and is left alone.
    /// Quest 416 spawns its Durka Spirit this way: Java conjures it beside the
    /// dead spider and does *not* set it on the player, unlike quest 414's
    /// Kuruka. Keep the two apart; aggroing here would be an invention.
    pub fn spawn_near_npc(&mut self, npc_id: i32, random_offset: bool) -> Option<i32> {
        if self.simulated {
            return None;
        }
        let (mut x, mut y, z) = pos_of(self.world, self.npc)?;
        // `pos.getHeading()`: the newcomer faces the way the NPC does.
        let heading = self.npc_heading(self.npc);
        if random_offset {
            let (dx, dy) = crate::game_loop::npc::random_spawn_offset(self.world);
            (x, y) = (x + dx, y + dy);
        }
        let spawned = spawn_world_npc(self.world, npc_id, x, y, z, heading)?;
        self.link_summoned(spawned);
        Some(spawned)
    }

    /// `addSpawn(npcId, x, y, z, heading, randomOffset, despawnDelay, false,
    /// instanceId)`: the offset is ±50..100 per axis, a delay of 0 never
    /// despawns, and instance 0 is the open world.
    pub fn add_spawn(
        &mut self,
        npc_id: i32,
        (mut x, mut y, z, heading): (i32, i32, i32, i32),
        random_offset: bool,
        despawn_ms: u64,
        instance_id: i32,
    ) -> Option<i32> {
        // Java refuses `(0, 0)` as "invalid spawn coordinates".
        if self.simulated || (x == 0 && y == 0) {
            return None;
        }
        if random_offset {
            let (dx, dy) = crate::game_loop::npc::random_spawn_offset(self.world);
            (x, y) = (x + dx, y + dy);
        }
        let spawned = if instance_id > 0 {
            crate::game_loop::space::instances::spawn_npc(
                self.world,
                instance_id,
                npc_id,
                x,
                y,
                z,
                heading,
            )?
        } else {
            spawn_world_npc(self.world, npc_id, x, y, z, heading)?
        };
        if despawn_ms > 0 {
            self.schedule_despawn(spawned, despawn_ms);
        }
        Some(spawned)
    }

    /// `npc.getSpawn()`'s place.
    pub fn npc_spawn_point(&self, npc: i32) -> Option<(i32, i32, i32)> {
        self.world
            .objects
            .get_component::<crate::model::npc::Npc>(&npc)
            .map(|npc| npc.spawn_loc)
    }

    /// An NPC's `Location` (x, y, z, heading), `None` once it has left the
    /// world.
    pub fn npc_location(&self, npc: i32) -> Option<(i32, i32, i32, i32)> {
        let (x, y, z) = pos_of(self.world, npc)?;
        Some((x, y, z, self.npc_heading(npc)))
    }

    /// `npc.setSummoner(player)`.
    pub fn set_npc_summoner(&mut self, npc: i32, summoner: i32) {
        if self.simulated {
            return;
        }
        self.world.objects.add_components(
            &npc,
            crate::model::components::summons::SummonerRef(summoner),
        );
    }

    /// `npc.getParameters().getString(name)`: the NPC's spawn line's
    /// own `<parameters>` over its template's, as Java merges them.
    ///
    /// A runtime spawn carries the placeholder `spawn_ref` (0, 0, 0), so the
    /// line counts only when it names this NPC's id and spawn point (x and
    /// y: a fixed point's z may be settled on the ground).
    pub fn npc_param(&self, npc: i32, name: &str) -> Option<String> {
        let n = self
            .world
            .objects
            .get_component::<crate::model::npc::Npc>(&npc)?;
        let (t, g, l) = n.spawn_ref;
        let line = self
            .world
            .data
            .spawn_data
            .spawns
            .get(t)
            .and_then(|t| t.groups.get(g))
            .and_then(|g| g.npcs.get(l))
            .filter(|d| {
                d.npc_id == n.npc_id
                    && d.loc
                        .is_none_or(|p| (p.x, p.y) == (n.spawn_loc.0, n.spawn_loc.1))
            });
        let instance_line = || {
            let spawn = self
                .world
                .objects
                .get_component::<crate::model::components::space::InstanceSpawn>(&npc)?;
            let instance = crate::game_loop::helpers::instance_of(self.world, npc);
            let template = self.world.instances.get(instance)?.template_id;
            self.world
                .data
                .instance_templates
                .get(template)?
                .groups
                .get(spawn.group_idx)?
                .npcs
                .get(spawn.npc_idx)?
                .parameters
                .get(name)
        };
        line.and_then(|d| d.parameters.get(name))
            .or_else(instance_line)
            .or_else(|| {
                self.world
                    .data
                    .npc_data
                    .get(n.npc_id)
                    .and_then(|t| t.ai_params.get(name))
            })
            .cloned()
    }

    /// `npc.getParameters().getInt(name, default)`.
    pub fn npc_param_int(&self, npc: i32, name: &str, default: i32) -> i32 {
        self.npc_param(npc, name)
            .and_then(|v| v.parse().ok())
            .unwrap_or(default)
    }

    /// `npc.setRHandId(itemId)`.
    pub fn npc_set_rhand(&mut self, npc: i32, item_id: i32) {
        if self.simulated {
            return;
        }
        if let Some(n) = self
            .world
            .objects
            .get_component_mut::<crate::model::npc::Npc>(&npc)
        {
            n.rhand_override = Some(item_id);
        }
        crate::game_loop::npc::introduce_npc(self.world, npc);
    }

    /// `npc.setLHandId(itemId)`.
    pub fn npc_set_lhand(&mut self, npc: i32, item_id: i32) {
        if self.simulated {
            return;
        }
        if let Some(n) = self
            .world
            .objects
            .get_component_mut::<crate::model::npc::Npc>(&npc)
        {
            n.lhand_override = Some(item_id);
        }
        crate::game_loop::npc::introduce_npc(self.world, npc);
    }

    /// `npc.getSummoner()`'s object id, 0 for none.
    pub fn npc_summoner(&self, npc: i32) -> i32 {
        self.world
            .objects
            .get_component::<crate::model::components::summons::SummonerRef>(&npc)
            .map_or(0, |s| s.0)
    }

    /// The title [`Self::set_npc_title`] gave the NPC; empty with its own.
    pub fn npc_title(&self, npc: i32) -> String {
        self.world
            .objects
            .get_component::<crate::model::npc::Npc>(&npc)
            .and_then(|n| n.title_override.clone())
            .unwrap_or_default()
    }

    /// `npc.setNameString`, `setTitleString` and `setTitle` (`None` for its
    /// own), shown to all around.
    pub fn npc_set_strings(&mut self, npc: i32, name: i32, title: i32, text: Option<String>) {
        if self.simulated {
            return;
        }
        if let Some(n) = self
            .world
            .objects
            .get_component_mut::<crate::model::npc::Npc>(&npc)
        {
            n.name_string = name;
            n.title_string = title;
            n.title_override = text;
        }
        self.npc_broadcast_info(npc);
    }

    /// `npc.setTitle(title)`; [`Self::npc_broadcast_info`] shows it.
    pub fn set_npc_title(&mut self, npc: i32, title: String) {
        if self.simulated {
            return;
        }
        crate::game_loop::npc::set_npc_title(self.world, npc, title);
    }

    /// Java `getRandomPartyMemberState(player, condition, playerChance, npc)`
    /// / `getRandomPartyMember(player, cond)` — re-target this ctx at a random
    /// qualifying party member and return whether one was found:
    /// `condition == -1` means "any STARTED state", otherwise the member must
    /// be exactly on that cond; the original player is weighted
    /// `player_chance`× (retail kill credit favours the killer 2-3×); and the
    /// pick must stand within `AltPartyRange` of the involved NPC. Solo, the
    /// player is the only candidate. On success `ctx.player`/`ctx.client_id`
    /// point at the pick, so every later give/set lands on them, like Java's
    /// returned `QuestState`.
    pub fn retarget_random_party_member(&mut self, condition: i32, player_chance: i32) -> bool {
        let name = self.script.name();
        let qualifies = |world: &World, oid: i32| {
            world
                .objects
                .get_component::<Quests>(&oid)
                .and_then(|q| q.0.get(name))
                .is_some_and(|qs| {
                    if condition == -1 {
                        qs.state == state::STARTED
                    } else {
                        qs.state == state::STARTED && qs.cond() == condition
                    }
                })
        };
        let killer = self.player;
        let members: Vec<i32> =
            crate::game_loop::party::party_members(self.world, killer).unwrap_or_default();
        // `checkDistanceToTarget`: `checkIfInRange(AltPartyRange, player,
        // npc, true)`, the same instance and both collision radii added.
        let in_range = |world: &World, oid: i32, npc: i32| {
            use crate::game_loop::helpers::instance_of;
            npc == 0
                || (instance_of(world, oid) == instance_of(world, npc)
                    && crate::geo::distance::within_3d_collision(
                        world,
                        oid,
                        npc,
                        f64::from(world.cfg.character.alt_party_range),
                    ))
        };
        if members.is_empty() {
            // Java's solo arm range-checks too.
            return qualifies(self.world, killer) && in_range(self.world, killer, self.npc);
        }
        let mut candidates: Vec<i32> = Vec::new();
        if qualifies(self.world, killer) {
            for _ in 0..player_chance.max(1) {
                candidates.push(killer);
            }
        }
        for &m in &members {
            if m != killer && qualifies(self.world, m) {
                candidates.push(m);
            }
        }
        if candidates.is_empty() {
            return false;
        }
        let pick = candidates[self.world.roll(candidates.len() as i32) as usize];
        if !in_range(self.world, pick, self.npc) {
            return false;
        }
        self.retarget(pick);
        true
    }

    /// Java `getRandomPartyMember(player, cond)` (its `"cond"` variable
    /// form) — re-target this ctx at the pick and return whether there was
    /// one. Unlike [`Self::retarget_random_party_member`] (Java's
    /// `getRandomPartyMemberState`), it weights nobody and filters before it
    /// picks: solo, the player qualifies on the cond alone, with no range
    /// check; in a party, the candidates are the members on that cond, in
    /// the player's instance and within `AltPartyRange` (3D) of the player's
    /// target (the player itself without one), and the pick is uniform among
    /// them, so a member who stands too far away never costs the drop.
    pub fn retarget_random_party_member_on_cond(&mut self, cond: i32) -> bool {
        let name = self.script.name();
        let on_cond = |world: &World, oid: i32| {
            world
                .objects
                .get_component::<Quests>(&oid)
                .and_then(|q| q.0.get(name))
                .is_some_and(|qs| qs.state == state::STARTED && qs.cond() == cond)
        };
        let player = self.player;
        let members: Vec<i32> =
            crate::game_loop::party::party_members(self.world, player).unwrap_or_default();
        if members.is_empty() {
            return on_cond(self.world, player);
        }
        let target = crate::game_loop::combat::target::current(self.world, player)
            .filter(|&t| maybe_position(self.world, t).is_some())
            .unwrap_or(player);
        let instance = crate::game_loop::helpers::instance_of(self.world, player);
        let range = f64::from(self.world.cfg.character.alt_party_range);
        let candidates: Vec<i32> = members
            .into_iter()
            .filter(|&m| {
                on_cond(self.world, m)
                    && crate::game_loop::helpers::instance_of(self.world, m) == instance
                    && crate::geo::distance::within_3d(self.world, m, target, range)
            })
            .collect();
        if candidates.is_empty() {
            return false;
        }
        let pick = candidates[self.world.roll(candidates.len() as i32) as usize];
        self.retarget(pick);
        true
    }

    /// Point this ctx at another player, so every later give/set lands on
    /// them: for scripts that pick a party member their own way.
    pub fn retarget(&mut self, player: i32) {
        self.player = player;
        self.client_id = client_for_player(self.world, player).unwrap_or(0);
    }

    /// `addSpawn(npcId, x, y, z, heading, false, 0)` **without** any attack
    /// desire — a fixed-spot bystander. Quest 227's staged duels spawn the
    /// decoy Ol Mahum Pilgrim (and its attacker) this way; the aggro is
    /// seeded separately, at the decoy, not the player.
    pub fn spawn_bystander_at(&mut self, npc_id: i32, x: i32, y: i32, z: i32) -> Option<i32> {
        if self.simulated {
            return None;
        }
        let spawned = spawn_world_npc(self.world, npc_id, x, y, z, 0)?;
        self.link_summoned(spawned);
        Some(spawned)
    }

    /// `summoner.addSummonedNpc(npc)` — record that the *talking* NPC spawned
    /// this one, so [`summoned_npc_count`](Self::summoned_npc_count) can cap
    /// repeat spawns.
    ///
    /// [`Self::summoned_npc_count`]: Self::summoned_npc_count
    fn link_summoned(&mut self, spawned: i32) {
        use crate::model::components::summons::SummonedNpcs;
        let npc = self.npc;
        match self.world.objects.get_component_mut::<SummonedNpcs>(&npc) {
            Some(list) => list.0.push(spawned),
            None => self
                .world
                .objects
                .add_components(&npc, SummonedNpcs(vec![spawned])),
        }
    }

    /// Java `npc.getSummonedNpcCount()` — how many of the NPCs this one spawned
    /// are still in the world. Scripts gate re-spawns on it (`< 1`, `< 5`,
    /// `< 10`, …) so a repeatedly-clicked dialog doesn't flood the map.
    ///
    /// Dead-but-undecayed children still count: Java unlinks at `onDecay`, and
    /// a corpse is still an object here too.
    pub fn summoned_npc_count(&self) -> usize {
        use crate::model::components::summons::SummonedNpcs;
        self.world
            .objects
            .get_component::<SummonedNpcs>(&self.npc)
            .map(|l| {
                l.0.iter()
                    .filter(|oid| {
                        self.world
                            .objects
                            .has_component::<crate::model::npc::Npc>(oid)
                    })
                    .count()
            })
            .unwrap_or(0)
    }

    /// `npc.getVariables().getInt(key)` — 0 when unset, as in Java.
    pub fn npc_var_int(&self, key: &str) -> i32 {
        self.world
            .objects
            .get_component::<crate::model::npc::Npc>(&self.npc)
            .and_then(|n| n.vars.get(key).copied())
            .unwrap_or(0)
    }

    /// `npc.getVariables().set(key, value)`.
    pub fn set_npc_var_int(&mut self, key: &str, value: i32) {
        self.set_npc_var_int_of(self.npc, key, value);
    }

    /// [`Self::npc_var_int`] of another NPC.
    pub fn npc_var_int_of(&self, npc: i32, key: &str) -> i32 {
        self.world
            .objects
            .get_component::<crate::model::npc::Npc>(&npc)
            .and_then(|n| n.vars.get(key).copied())
            .unwrap_or(0)
    }

    /// [`Self::set_npc_var_int`] on another NPC.
    pub fn set_npc_var_int_of(&mut self, npc: i32, key: &str, value: i32) {
        if self.simulated {
            return;
        }
        if let Some(n) = self
            .world
            .objects
            .get_component_mut::<crate::model::npc::Npc>(&npc)
        {
            n.vars.insert(key.to_string(), value);
        }
    }

    /// `player.getActiveWeaponInstance()`'s item id, or 0 when bare-handed.
    pub fn equipped_weapon_id(&self) -> i32 {
        self.world
            .objects
            .get_component::<Inventory>(&self.player)
            .map(|inv| inv.paperdoll_item_id(crate::model::inventory::PaperdollSlot::RHand))
            .unwrap_or(0)
    }

    /// Quest 415's `checkWeapon`: **bare hands or a fist weapon**
    /// (`weapon == null || FIST || DUALFIST`). Note this is the *inverse*
    /// shape of quests 401/403, which demand one specific weapon id — an Orc
    /// Monk fights unarmed, so "no weapon" is the pass case here, not the
    /// fail case.
    pub fn is_bare_or_fist_handed(&self) -> bool {
        let weapon = self.equipped_weapon_id();
        if weapon == 0 {
            return true;
        }
        matches!(
            self.world.data.item_data.weapon_type(weapon),
            crate::data::item_data::kinds::WeaponType::Fist
                | crate::data::item_data::kinds::WeaponType::DualFist
        )
    }

    /// `npc.broadcastSay(NPC_GENERAL, npcStringId)` — the known players within
    /// 1250. (The Java sites that `broadcastPacket(new NpcSay(…))` reach every
    /// known player instead: [`Self::npc_say_known_of`].)
    pub fn npc_say(&mut self, npc_string_id: i32) {
        self.npc_say_of(self.npc, npc_string_id);
    }

    /// `npc.broadcastPacket(new NpcSay(npc, NPC_GENERAL, npcStringId))` from
    /// any NPC: every known player, no radius.
    pub fn npc_say_known_of(&mut self, npc: i32, npc_string_id: i32) {
        if self.simulated {
            return;
        }
        crate::game_loop::npc::say::npc_say_known(self.world, npc, npc_string_id);
    }

    /// `npc.broadcastSay(NPC_GENERAL, npcStringId)` from any NPC.
    pub fn npc_say_of(&mut self, npc: i32, npc_string_id: i32) {
        if self.simulated {
            return;
        }
        crate::game_loop::npc::say::npc_say(self.world, npc, npc_string_id);
    }

    /// `npc.broadcastPacket(new CreatureSay(npc, NPC_GENERAL, npcStringId))`
    /// with its string parameters (see [`crate::game_loop::npc::say::npc_creature_say`]).
    pub fn npc_creature_say(&mut self, npc_string_id: i32, params: &[&str]) {
        if self.simulated {
            return;
        }
        crate::game_loop::npc::say::npc_creature_say(
            self.world,
            self.npc,
            crate::enums::ChatType::NpcGeneral,
            npc_string_id,
            params,
        );
    }

    /// `npc.broadcastSay(chatType, npcStringId)`; `chat_type` is the
    /// `ChatType` client id.
    pub fn npc_say_typed(&mut self, npc: i32, chat_type: i32, npc_string_id: i32) {
        if self.simulated {
            return;
        }
        crate::game_loop::npc::say::npc_say_typed(self.world, npc, chat_type, npc_string_id);
    }

    /// `isOverhit` with `getOverhitDamage()`: the excess of the killing blow,
    /// if it was an over-hit. Known in `on_kill` only.
    pub fn npc_overhit_damage(&self) -> Option<f64> {
        self.world
            .objects
            .get_component::<crate::model::components::combat::Overhit>(&self.npc)
            .map(|o| o.damage)
    }

    /// The players on the NPC's `getAggroList()`.
    pub fn npc_attackers(&self) -> Vec<i32> {
        let Some(list) = self
            .world
            .objects
            .get_component::<crate::model::npc::AggroList>(&self.npc)
        else {
            return Vec::new();
        };
        list.0
            .keys()
            .copied()
            .filter(|oid| {
                self.world
                    .objects
                    .get_component::<crate::model::Player>(oid)
                    .is_some()
            })
            .collect()
    }

    /// `npc.broadcastSay(NPC_GENERAL, npcStringId, params…)`.
    pub fn npc_say_params(&mut self, npc_string_id: i32, params: &[&str]) {
        if self.simulated {
            return;
        }
        let Some(npc_id) = crate::game_loop::npc::say::display_id(self.world, self.npc) else {
            return;
        };
        let pkt = server_packets::npc_say_params(self.npc, npc_id, npc_string_id, params);
        crate::game_loop::npc::say::broadcast_say(self.world, self.npc, 22, &pkt);
    }

    /// `attacker.sendPacket(new NpcSay(npc, NPC_GENERAL, npcStringId))` — the
    /// same line as [`Self::npc_say`] but delivered to the acting player only.
    /// Quest 403's Cat's Eye Bandit taunts its attacker this way while its
    /// death line broadcasts, so the two are not interchangeable.
    pub fn npc_say_to_player(&mut self, npc_string_id: i32) {
        let Some(npc_id) = crate::game_loop::npc::say::display_id(self.world, self.npc) else {
            return;
        };
        let pkt = server_packets::npc_say(self.npc, npc_id, npc_string_id);
        self.send(pkt);
    }

    /// `player.sendPacket(new NpcSay(npc, chatType, npcStringId))`: the
    /// in-context NPC's line in another `ChatType`, to the acting player only
    /// (the Proclaimers' `WHISPER`).
    pub fn npc_say_typed_to_player(&mut self, chat_type: i32, npc_string_id: i32) {
        let Some(npc_id) = crate::game_loop::npc::say::display_id(self.world, self.npc) else {
            return;
        };
        let pkt = server_packets::npc_say_typed(self.npc, npc_id, chat_type, npc_string_id);
        self.send(pkt);
    }

    /// `Quest.getNoQuestLevelRewardMsg` (`data/html/noquestlevelreward.html`):
    /// the player fell below the quest's level before claiming the reward.
    pub fn no_quest_level_reward_html(&self) -> String {
        crate::data::htm_cache::read_htm_for(
            self.world,
            self.player,
            format!("{}data/html/noquestlevelreward.html", self.world.data.root),
        )
        .unwrap_or_else(|| {
            "<html><body>You cannot receive quest rewards as your character's level is lower than the minimum required for the quest.</body></html>".to_string()
        })
    }

    /// `Quest.getAlreadyCompletedMsg` (`data/html/alreadyCompleted.html`).
    pub fn already_completed_html(&self) -> String {
        crate::data::htm_cache::read_htm_for(
            self.world,
            self.player,
            format!("{}data/html/alreadyCompleted.html", self.world.data.root),
        )
        .unwrap_or_else(|| {
            "<html><body>This quest has already been completed.</body></html>".to_string()
        })
    }

    /// `Quest.getAlreadyCompletedMsg(player, DAILY)`
    /// (`data/html/alreadyCompletedDaily.html`): done for today.
    pub fn already_completed_daily_html(&self) -> String {
        crate::data::htm_cache::read_htm_for(
            self.world,
            self.player,
            format!(
                "{}data/html/alreadyCompletedDaily.html",
                self.world.data.root
            ),
        )
        .unwrap_or_else(|| self.already_completed_html())
    }

    /// `Quest.getHtm(player, filename)` — the raw html content of one of the
    /// script's files, for scripts that must substitute a placeholder before
    /// returning it (e.g. quest 234's `%weaponname%`). Returning the result to
    /// the framework sends it inline (`showResult`'s `<html>` branch). Empty
    /// string if the file is missing, matching Java's null collapsing to "".
    pub fn get_htm(&self, filename: &str) -> String {
        load_quest_html(self.world, self.player, &self.script, filename).unwrap_or_default()
    }

    /// `npc.getName()` — the in-context NPC's template name, empty without
    /// one.
    pub fn npc_name(&self) -> String {
        crate::game_loop::npc::npc_template(self.world, self.npc)
            .map(|t| t.name.clone())
            .unwrap_or_default()
    }

    /// `ItemData.getInstance().getTemplate(id).getName()` — an item's display
    /// name, empty if the id is unknown.
    pub fn item_name(&self, item_id: i32) -> String {
        self.world
            .data
            .item_data
            .get(item_id)
            .map(|t| t.name.clone())
            .unwrap_or_default()
    }

    /// `Quest.startQuestTimer(name, time, npc, player)` — non-repeating
    /// only. A timer of the same name still pending for this player is kept
    /// and the new one refused, as Java's `getQuestTimer(...) == null` guard
    /// does: a script that restarts a timer on every hit (Den of Evil's
    /// low-HP reward) fires it once, counted from the first call, not from
    /// the last. A fired or cancelled timer leaves the map, so the name is
    /// free again.
    pub fn start_quest_timer(&mut self, name: &str, delay_ms: u64) {
        self.start_quest_timer_on(name, delay_ms, self.npc);
    }

    /// [`Self::start_quest_timer`] carrying another NPC (0 for Java's
    /// `null`). The key stays `(quest, name)` per player, so a script whose
    /// Java timers differ only by NPC puts the NPC in the name. A timer bound
    /// to an NPC is stopped when that NPC decays.
    pub fn start_quest_timer_on(&mut self, name: &str, delay_ms: u64, npc: i32) {
        if self.simulated {
            return;
        }
        let quest = self.script.name();
        // A pending timer whose NPC has decayed was stopped with it, so its
        // name is free again.
        if self
            .world
            .objects
            .get_component::<QuestTimerSeqs>(&self.player)
            .and_then(|t| t.0.get(&(quest, name.to_string())).copied())
            .is_some_and(|(_, bound)| bound == 0 || self.world.objects.contains_id(&bound))
        {
            return;
        }
        let seq = self.world.next_request_seq();
        {
            let timers = self
                .world
                .objects
                .get_component_mut::<QuestTimerSeqs>(&self.player);
            match timers {
                Some(t) => {
                    t.0.insert((quest, name.to_string()), (seq, npc));
                }
                None => {
                    let mut map = QuestTimerSeqs::default();
                    map.0.insert((quest, name.to_string()), (seq, npc));
                    self.world.objects.add_components(&self.player, map);
                }
            }
        }
        let fire_at = self.world.tick + ms_to_ticks(delay_ms);
        self.world.scheduler.schedule(
            fire_at,
            ScheduledTask::QuestTimer {
                quest,
                name: name.to_string(),
                player: self.player,
                npc,
                seq,
            },
        );
    }

    /// `QuestTimer.cancel`: forget the pending timer, so its scheduled task
    /// no-ops and the name can be started again.
    pub fn cancel_quest_timer(&mut self, name: &str) {
        if let Some(t) = self
            .world
            .objects
            .get_component_mut::<QuestTimerSeqs>(&self.player)
        {
            t.0.remove(&(self.script.name(), name.to_string()));
        }
    }
}

/// `Spawn.doSpawn` for a script's open-world `addSpawn`: the NPC appears to
/// those around, walks its route when it stands on a route's spawn point
/// (`WalkingManager.onSpawn`, 10742's Ricky) and brings its escort
/// (`Spawn.initializeNpc`'s minions), whichever helper the script spawned it
/// through.
fn spawn_world_npc(
    world: &mut World,
    npc_id: i32,
    x: i32,
    y: i32,
    z: i32,
    heading: i32,
) -> Option<i32> {
    let oid = crate::game_loop::npc::spawn_npc_at(world, npc_id, x, y, z, heading)?;
    crate::game_loop::npc::introduce_npc(world, oid);
    crate::game_loop::walkers::on_npc_spawn(world, oid, npc_id);
    crate::game_loop::npc::minions::spawn_minions(world, oid);
    Some(oid)
}

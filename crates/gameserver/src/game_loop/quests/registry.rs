//! The quest registry: script list plus the per-event npc-id indices.

use super::QuestScript;
use rustc_hash::FxHashMap;
use std::sync::Arc;
/// Java `QuestManager` + the per-`NpcTemplate` listener containers, built
/// once at boot: name lookup plus npc-id → script indexes for the
/// start/talk/kill event routes.
pub struct QuestRegistry {
    scripts: Vec<Arc<dyn QuestScript>>,
    by_name: FxHashMap<&'static str, usize>,
    start: FxHashMap<i32, Vec<usize>>,
    talk: FxHashMap<i32, Vec<usize>>,
    kill: FxHashMap<i32, Vec<usize>>,
    attack: FxHashMap<i32, Vec<usize>>,
    spawn: FxHashMap<i32, Vec<usize>>,
    skill_see: FxHashMap<i32, Vec<usize>>,
    aggro_enter: FxHashMap<i32, Vec<usize>>,
    npc_hate: FxHashMap<i32, Vec<usize>>,
    summon_spawn: FxHashMap<i32, Vec<usize>>,
    spell_finished: FxHashMap<i32, Vec<usize>>,
    creature_see: FxHashMap<i32, Vec<usize>>,
    move_finished: FxHashMap<i32, Vec<usize>>,
    traps: FxHashMap<i32, Vec<usize>>,
    node_arrived: FxHashMap<i32, Vec<usize>>,
    route_finished: FxHashMap<i32, Vec<usize>>,
    menu_select: FxHashMap<i32, Vec<usize>>,
    enter_zone: FxHashMap<i32, Vec<usize>>,
    exit_zone: FxHashMap<i32, Vec<usize>>,
    /// Zones a script with `zone_hears_npcs()` listens on.
    npc_zone: rustc_hash::FxHashSet<i32>,
    creature_death: FxHashMap<i32, Vec<usize>>,
    damage_received: FxHashMap<i32, Vec<usize>>,
    instance_enter: FxHashMap<i32, Vec<usize>>,
    first_talk: FxHashMap<i32, Vec<usize>>,
    item_talk: FxHashMap<i32, Vec<usize>>,
    /// `ON_PLAYER_ITEM_ADD` listeners, by item template.
    item_add: FxHashMap<i32, Vec<usize>>,
    /// `ON_ITEM_CREATE` listeners, by item template.
    item_create: FxHashMap<i32, Vec<usize>>,
    /// Scripts with `handles_global_events()` (login / tutorial-mark /
    /// item-pickup listeners).
    global_events: Vec<usize>,
    /// Scripts with `handles_olympiad_results()`.
    olympiad_results: Vec<usize>,
    /// Scripts with `handles_ceremony_results()`.
    ceremony_results: Vec<usize>,
}

impl QuestRegistry {
    pub fn new(scripts: Vec<Arc<dyn QuestScript>>) -> Self {
        let mut by_name = FxHashMap::default();
        let mut start: FxHashMap<i32, Vec<usize>> = FxHashMap::default();
        let mut talk: FxHashMap<i32, Vec<usize>> = FxHashMap::default();
        let mut kill: FxHashMap<i32, Vec<usize>> = FxHashMap::default();
        let mut attack: FxHashMap<i32, Vec<usize>> = FxHashMap::default();
        let mut spawn: FxHashMap<i32, Vec<usize>> = FxHashMap::default();
        let mut skill_see: FxHashMap<i32, Vec<usize>> = FxHashMap::default();
        let mut aggro_enter: FxHashMap<i32, Vec<usize>> = FxHashMap::default();
        let mut npc_hate: FxHashMap<i32, Vec<usize>> = FxHashMap::default();
        let mut summon_spawn: FxHashMap<i32, Vec<usize>> = FxHashMap::default();
        let mut spell_finished: FxHashMap<i32, Vec<usize>> = FxHashMap::default();
        let mut creature_see: FxHashMap<i32, Vec<usize>> = FxHashMap::default();
        let mut move_finished: FxHashMap<i32, Vec<usize>> = FxHashMap::default();
        let mut traps: FxHashMap<i32, Vec<usize>> = FxHashMap::default();
        let mut node_arrived: FxHashMap<i32, Vec<usize>> = FxHashMap::default();
        let mut route_finished: FxHashMap<i32, Vec<usize>> = FxHashMap::default();
        let mut menu_select: FxHashMap<i32, Vec<usize>> = FxHashMap::default();
        let mut enter_zone: FxHashMap<i32, Vec<usize>> = FxHashMap::default();
        let mut exit_zone: FxHashMap<i32, Vec<usize>> = FxHashMap::default();
        let mut npc_zone = rustc_hash::FxHashSet::default();
        let mut creature_death: FxHashMap<i32, Vec<usize>> = FxHashMap::default();
        let mut damage_received: FxHashMap<i32, Vec<usize>> = FxHashMap::default();
        let mut instance_enter: FxHashMap<i32, Vec<usize>> = FxHashMap::default();
        // Java notifies every `ON_NPC_FIRST_TALK` listener; each shows its own
        // page. Only the Mysterious Wizard (33980) has two (its AI and
        // `ChamberOfProphecies`), whose pages never apply at the same time.
        let mut first_talk: FxHashMap<i32, Vec<usize>> = FxHashMap::default();
        let mut item_talk: FxHashMap<i32, Vec<usize>> = FxHashMap::default();
        let mut item_add: FxHashMap<i32, Vec<usize>> = FxHashMap::default();
        let mut item_create: FxHashMap<i32, Vec<usize>> = FxHashMap::default();
        let mut global_events: Vec<usize> = Vec::new();
        let mut olympiad_results: Vec<usize> = Vec::new();
        let mut ceremony_results: Vec<usize> = Vec::new();
        for (idx, s) in scripts.iter().enumerate() {
            by_name.insert(s.name(), idx);
            if s.handles_global_events() {
                global_events.push(idx);
            }
            if s.handles_olympiad_results() {
                olympiad_results.push(idx);
            }
            if s.handles_ceremony_results() {
                ceremony_results.push(idx);
            }
            for &id in s.start_npcs() {
                start.entry(id).or_default().push(idx);
            }
            for &id in s.talk_npcs() {
                talk.entry(id).or_default().push(idx);
            }
            for &id in s.kill_npcs() {
                kill.entry(id).or_default().push(idx);
            }
            for &id in s.attack_npcs() {
                attack.entry(id).or_default().push(idx);
            }
            for &id in s.spawn_npcs() {
                spawn.entry(id).or_default().push(idx);
            }
            for &id in s.skill_see_npcs() {
                skill_see.entry(id).or_default().push(idx);
            }
            for &id in s.aggro_enter_npcs() {
                aggro_enter.entry(id).or_default().push(idx);
            }
            for &id in s.npc_hate_npcs() {
                npc_hate.entry(id).or_default().push(idx);
            }
            for &id in s.summon_spawn_npcs() {
                summon_spawn.entry(id).or_default().push(idx);
            }
            for &id in s.spell_finished_npcs() {
                spell_finished.entry(id).or_default().push(idx);
            }
            for &id in s.creature_see_npcs() {
                creature_see.entry(id).or_default().push(idx);
            }
            for &id in s.trap_npcs() {
                traps.entry(id).or_default().push(idx);
            }
            for &id in s.move_finished_npcs() {
                move_finished.entry(id).or_default().push(idx);
            }
            for &id in s.node_arrived_npcs() {
                node_arrived.entry(id).or_default().push(idx);
            }
            for &id in s.route_finished_npcs() {
                route_finished.entry(id).or_default().push(idx);
            }
            for &id in s.menu_select_npcs() {
                menu_select.entry(id).or_default().push(idx);
            }
            for &id in s.enter_zone_ids() {
                enter_zone.entry(id).or_default().push(idx);
            }
            for &id in s.exit_zone_ids() {
                exit_zone.entry(id).or_default().push(idx);
            }
            if s.zone_hears_npcs() {
                npc_zone.extend(s.enter_zone_ids().iter().chain(s.exit_zone_ids()));
            }
            for &id in s.creature_death_npcs() {
                creature_death.entry(id).or_default().push(idx);
            }
            for &id in s.first_talk_npcs() {
                first_talk.entry(id).or_default().push(idx);
            }
            for &id in s.item_talk_items() {
                item_talk.entry(id).or_default().push(idx);
            }
            for &id in s.item_add_items() {
                item_add.entry(id).or_default().push(idx);
            }
            for &id in s.item_create_items() {
                item_create.entry(id).or_default().push(idx);
            }
            for &id in s.damage_received_npcs() {
                damage_received.entry(id).or_default().push(idx);
            }
            for &id in s.instance_templates() {
                instance_enter.entry(id).or_default().push(idx);
            }
        }
        Self {
            scripts,
            by_name,
            start,
            talk,
            kill,
            attack,
            spawn,
            skill_see,
            aggro_enter,
            npc_hate,
            summon_spawn,
            creature_see,
            move_finished,
            traps,
            node_arrived,
            route_finished,
            menu_select,
            enter_zone,
            npc_zone,
            exit_zone,
            creature_death,
            damage_received,
            instance_enter,
            spell_finished,
            first_talk,
            item_talk,
            item_add,
            item_create,
            global_events,
            olympiad_results,
            ceremony_results,
        }
    }

    /// Scripts listening to Olympiad match results.
    pub fn olympiad_result_quests(&self) -> Vec<Arc<dyn QuestScript>> {
        self.olympiad_results
            .iter()
            .map(|&i| self.scripts[i].clone())
            .collect()
    }

    /// Scripts listening to Ceremony of Chaos match results.
    pub fn ceremony_result_quests(&self) -> Vec<Arc<dyn QuestScript>> {
        self.ceremony_results
            .iter()
            .map(|&i| self.scripts[i].clone())
            .collect()
    }

    /// Scripts subscribed to the GLOBAL_PLAYERS event stream.
    pub fn global_event_quests(&self) -> Vec<Arc<dyn QuestScript>> {
        self.global_events
            .iter()
            .map(|&i| self.scripts[i].clone())
            .collect()
    }

    /// The script owning `npc_id`'s chat window, if any (Java
    /// `npc.hasListener(ON_NPC_FIRST_TALK)` + the listener itself).
    pub fn first_talk_quests(&self, npc_id: i32) -> Vec<Arc<dyn QuestScript>> {
        self.first_talk
            .get(&npc_id)
            .map(|v| v.iter().map(|&i| self.scripts[i].clone()).collect())
            .unwrap_or_default()
    }

    /// Scripts with an `ON_PLAYER_ITEM_ADD` listener on item `id`.
    pub fn item_add_quests(&self, id: i32) -> Vec<Arc<dyn QuestScript>> {
        self.item_add
            .get(&id)
            .map(|v| v.iter().map(|&i| self.scripts[i].clone()).collect())
            .unwrap_or_default()
    }

    /// Scripts with an `ON_ITEM_CREATE` listener on item `id`.
    pub fn item_create_quests(&self, id: i32) -> Vec<Arc<dyn QuestScript>> {
        self.item_create
            .get(&id)
            .map(|v| v.iter().map(|&i| self.scripts[i].clone()).collect())
            .unwrap_or_default()
    }

    /// Java `hasListener(ON_PLAYER_ITEM_ADD | ON_ITEM_CREATE, template)`.
    pub fn has_item_listener(&self, id: i32) -> bool {
        self.item_add.contains_key(&id) || self.item_create.contains_key(&id)
    }

    /// Scripts with an `ON_ITEM_TALK` listener on item `id`.
    pub fn item_talk_quests(&self, id: i32) -> Vec<Arc<dyn QuestScript>> {
        self.item_talk
            .get(&id)
            .map(|v| v.iter().map(|&i| self.scripts[i].clone()).collect())
            .unwrap_or_default()
    }

    pub fn by_name(&self, name: &str) -> Option<Arc<dyn QuestScript>> {
        self.by_name.get(name).map(|&i| self.scripts[i].clone())
    }

    /// The scripts that register any hook on `npc_id`, sorted and deduped —
    /// `//show_quests`' listing for an NPC target. Java gets the same set by
    /// walking every `EventType`'s listeners on the spawned NPC and collecting
    /// their owning quests into a `TreeSet` (alphabetical, one entry per
    /// quest however many hooks it registers).
    pub fn scripts_for_npc(&self, npc_id: i32) -> Vec<&'static str> {
        let mut v: Vec<&'static str> = self
            .scripts
            .iter()
            .filter(|s| {
                super::npc_listeners(s.as_ref())
                    .iter()
                    .any(|(_, ids)| ids.contains(&npc_id))
            })
            .map(|s| s.name())
            .collect();
        v.sort_unstable();
        v.dedup();
        v
    }

    /// Every registered script's name, sorted — the `//quest_info` listing.
    pub fn names(&self) -> Vec<&'static str> {
        let mut v: Vec<&'static str> = self.scripts.iter().map(|s| s.name()).collect();
        v.sort_unstable();
        v
    }

    pub fn by_id(&self, quest_id: i32) -> Option<Arc<dyn QuestScript>> {
        self.scripts.iter().find(|s| s.id() == quest_id).cloned()
    }

    pub fn quest_id(&self, name: &str) -> Option<i32> {
        self.by_name.get(name).map(|&i| self.scripts[i].id())
    }

    /// Scripts listing `npc_id` as a talk NPC (the quest-window set).
    pub fn talk_quests(&self, npc_id: i32) -> Vec<Arc<dyn QuestScript>> {
        self.talk
            .get(&npc_id)
            .map(|v| v.iter().map(|&i| self.scripts[i].clone()).collect())
            .unwrap_or_default()
    }

    /// Scripts listing `npc_id` as a kill NPC.
    pub fn kill_quests(&self, npc_id: i32) -> Vec<Arc<dyn QuestScript>> {
        self.kill
            .get(&npc_id)
            .map(|v| v.iter().map(|&i| self.scripts[i].clone()).collect())
            .unwrap_or_default()
    }

    /// Scripts listing `npc_id` as an attack NPC.
    pub fn attack_quests(&self, npc_id: i32) -> Vec<Arc<dyn QuestScript>> {
        self.attack
            .get(&npc_id)
            .map(|v| v.iter().map(|&i| self.scripts[i].clone()).collect())
            .unwrap_or_default()
    }

    /// Scripts listing `npc_id` as a skill-see NPC.
    pub fn skill_see_quests(&self, npc_id: i32) -> Vec<Arc<dyn QuestScript>> {
        self.skill_see
            .get(&npc_id)
            .map(|v| v.iter().map(|&i| self.scripts[i].clone()).collect())
            .unwrap_or_default()
    }

    /// Scripts listing `npc_id` as an aggro-range-enter NPC.
    pub fn aggro_enter_quests(&self, npc_id: i32) -> Vec<Arc<dyn QuestScript>> {
        self.aggro_enter
            .get(&npc_id)
            .map(|v| v.iter().map(|&i| self.scripts[i].clone()).collect())
            .unwrap_or_default()
    }

    /// Scripts listing `npc_id` as an `onNpcHate` NPC.
    pub fn npc_hate_quests(&self, npc_id: i32) -> Vec<Arc<dyn QuestScript>> {
        self.npc_hate
            .get(&npc_id)
            .map(|v| v.iter().map(|&i| self.scripts[i].clone()).collect())
            .unwrap_or_default()
    }

    /// Scripts listing `npc_id` as an `onSummonSpawn` summon.
    pub fn summon_spawn_quests(&self, npc_id: i32) -> Vec<Arc<dyn QuestScript>> {
        self.summon_spawn
            .get(&npc_id)
            .map(|v| v.iter().map(|&i| self.scripts[i].clone()).collect())
            .unwrap_or_default()
    }

    /// Scripts listing `npc_id` as a spell-finished NPC.
    pub fn spell_finished_quests(&self, npc_id: i32) -> Vec<Arc<dyn QuestScript>> {
        self.spell_finished
            .get(&npc_id)
            .map(|v| v.iter().map(|&i| self.scripts[i].clone()).collect())
            .unwrap_or_default()
    }

    /// Scripts listing `npc_id` as a creature-see NPC.
    pub fn creature_see_quests(&self, npc_id: i32) -> Vec<Arc<dyn QuestScript>> {
        self.creature_see
            .get(&npc_id)
            .map(|v| v.iter().map(|&i| self.scripts[i].clone()).collect())
            .unwrap_or_default()
    }

    /// Scripts listing `npc_id` as a move-finished NPC.
    pub fn trap_quests(&self, id: i32) -> Vec<Arc<dyn QuestScript>> {
        self.traps
            .get(&id)
            .map(|v| v.iter().map(|&i| self.scripts[i].clone()).collect())
            .unwrap_or_default()
    }

    pub fn move_finished_quests(&self, id: i32) -> Vec<Arc<dyn QuestScript>> {
        self.move_finished
            .get(&id)
            .map(|v| v.iter().map(|&i| self.scripts[i].clone()).collect())
            .unwrap_or_default()
    }

    /// Scripts listing `npc_id` as a node-arrived NPC.
    pub fn node_arrived_quests(&self, id: i32) -> Vec<Arc<dyn QuestScript>> {
        self.node_arrived
            .get(&id)
            .map(|v| v.iter().map(|&i| self.scripts[i].clone()).collect())
            .unwrap_or_default()
    }

    /// Scripts listing `npc_id` as a route-finished NPC.
    pub fn route_finished_quests(&self, id: i32) -> Vec<Arc<dyn QuestScript>> {
        self.route_finished
            .get(&id)
            .map(|v| v.iter().map(|&i| self.scripts[i].clone()).collect())
            .unwrap_or_default()
    }

    /// Scripts with an `ON_NPC_MENU_SELECT` listener on NPC `id`.
    pub fn menu_select_quests(&self, id: i32) -> Vec<Arc<dyn QuestScript>> {
        self.menu_select
            .get(&id)
            .map(|v| v.iter().map(|&i| self.scripts[i].clone()).collect())
            .unwrap_or_default()
    }

    /// Scripts listening for entry into zone `id`.
    pub fn enter_zone_quests(&self, id: i32) -> Vec<Arc<dyn QuestScript>> {
        self.enter_zone
            .get(&id)
            .map(|v| v.iter().map(|&i| self.scripts[i].clone()).collect())
            .unwrap_or_default()
    }

    /// Scripts listening for exit from zone `id`.
    pub fn exit_zone_quests(&self, id: i32) -> Vec<Arc<dyn QuestScript>> {
        self.exit_zone
            .get(&id)
            .map(|v| v.iter().map(|&i| self.scripts[i].clone()).collect())
            .unwrap_or_default()
    }

    /// Scripts with an `ON_CREATURE_DAMAGE_RECEIVED` listener on `npc_id`.
    pub fn damage_received_quests(&self, id: i32) -> Vec<Arc<dyn QuestScript>> {
        self.damage_received
            .get(&id)
            .map(|v| v.iter().map(|&i| self.scripts[i].clone()).collect())
            .unwrap_or_default()
    }

    /// Scripts whose `InstanceScript.onEnter` serves template `id`.
    pub fn instance_enter_quests(&self, id: i32) -> Vec<Arc<dyn QuestScript>> {
        self.instance_enter
            .get(&id)
            .map(|v| v.iter().map(|&i| self.scripts[i].clone()).collect())
            .unwrap_or_default()
    }

    /// Scripts with an `ON_CREATURE_DEATH` listener on `npc_id`.
    pub fn creature_death_quests(&self, id: i32) -> Vec<Arc<dyn QuestScript>> {
        self.creature_death
            .get(&id)
            .map(|v| v.iter().map(|&i| self.scripts[i].clone()).collect())
            .unwrap_or_default()
    }

    /// Whether any script listens for entry into or exit from zone `id`.
    pub fn has_zone_listener(&self, id: i32) -> bool {
        self.enter_zone.contains_key(&id) || self.exit_zone.contains_key(&id)
    }

    /// Whether a script whose zone hooks hear NPCs listens on zone `id`.
    pub fn has_npc_zone_listener(&self, id: i32) -> bool {
        self.npc_zone.contains(&id)
    }

    /// Whether any script's zone hooks hear NPCs at all.
    pub fn any_npc_zone_listener(&self) -> bool {
        !self.npc_zone.is_empty()
    }

    /// Whether any script watches `npc_id` for creatures entering sight.
    pub fn has_creature_see(&self, npc_id: i32) -> bool {
        self.creature_see.contains_key(&npc_id)
    }

    /// Scripts listing `npc_id` as a spawn NPC.
    pub fn spawn_quests(&self, npc_id: i32) -> Vec<Arc<dyn QuestScript>> {
        self.spawn
            .get(&npc_id)
            .map(|v| v.iter().map(|&i| self.scripts[i].clone()).collect())
            .unwrap_or_default()
    }

    /// Whether `npc_id` is a start NPC of the named script (the
    /// `ON_NPC_QUEST_START` owner check in `notifyTalk`).
    pub fn is_start_npc(&self, name: &str, npc_id: i32) -> bool {
        self.start
            .get(&npc_id)
            .is_some_and(|v| v.iter().any(|&i| self.scripts[i].name() == name))
    }

    /// Whether `npc_id` is one the named script talks through: a start, talk
    /// or first-talk NPC of it.
    pub fn speaks_through(&self, name: &str, npc_id: i32) -> bool {
        self.by_name(name).is_some_and(|script| {
            [
                script.start_npcs(),
                script.talk_npcs(),
                script.first_talk_npcs(),
            ]
            .iter()
            .any(|ids| ids.contains(&npc_id))
        })
    }

    /// Whether any script starts a quest at `npc_id` (`npc.hasListener(
    /// ON_NPC_QUEST_START)`).
    pub fn has_start_npc(&self, npc_id: i32) -> bool {
        self.start.contains_key(&npc_id)
    }

    pub fn len(&self) -> usize {
        self.scripts.len()
    }

    pub fn is_empty(&self) -> bool {
        self.scripts.is_empty()
    }
}

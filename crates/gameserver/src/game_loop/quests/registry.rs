//! The quest registry: script list plus the per-event npc-id indices.

use super::QuestScript;
use rustc_hash::FxHashMap;
use std::sync::Arc;

/// The scripts that listen on an id (of an npc, an item, a zone or an instance
/// template), as indexes into the script list, in registration order.
type Listeners = FxHashMap<i32, Vec<usize>>;

/// Puts script `idx` down as a listener on each of `ids`.
fn listen(listeners: &mut Listeners, ids: &[i32], idx: usize) {
    for &id in ids {
        listeners.entry(id).or_default().push(idx);
    }
}

/// Java `QuestManager` + the per-`NpcTemplate` listener containers, built
/// once at boot: name lookup plus npc-id → script indexes for the
/// start/talk/kill event routes.
#[derive(Default)]
pub struct QuestRegistry {
    scripts: Vec<Arc<dyn QuestScript>>,
    by_name: FxHashMap<&'static str, usize>,
    start: Listeners,
    talk: Listeners,
    kill: Listeners,
    attack: Listeners,
    spawn: Listeners,
    skill_see: Listeners,
    aggro_enter: Listeners,
    npc_hate: Listeners,
    summon_spawn: Listeners,
    spell_finished: Listeners,
    creature_see: Listeners,
    move_finished: Listeners,
    traps: Listeners,
    node_arrived: Listeners,
    route_finished: Listeners,
    menu_select: Listeners,
    enter_zone: Listeners,
    exit_zone: Listeners,
    /// Zones a script with `zone_hears_npcs()` listens on.
    npc_zone: rustc_hash::FxHashSet<i32>,
    creature_death: Listeners,
    damage_received: Listeners,
    instance_enter: Listeners,
    /// Java notifies every `ON_NPC_FIRST_TALK` listener; each shows its own
    /// page. Only the Mysterious Wizard (33980) has two (its AI and
    /// `ChamberOfProphecies`), whose pages never apply at the same time.
    first_talk: Listeners,
    item_talk: Listeners,
    /// `ON_PLAYER_ITEM_ADD` listeners, by item template.
    item_add: Listeners,
    /// `ON_ITEM_CREATE` listeners, by item template.
    item_create: Listeners,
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
        let mut index = Self::default();
        for (idx, s) in scripts.iter().enumerate() {
            index.by_name.insert(s.name(), idx);
            if s.handles_global_events() {
                index.global_events.push(idx);
            }
            if s.handles_olympiad_results() {
                index.olympiad_results.push(idx);
            }
            if s.handles_ceremony_results() {
                index.ceremony_results.push(idx);
            }
            listen(&mut index.start, s.start_npcs(), idx);
            listen(&mut index.talk, s.talk_npcs(), idx);
            listen(&mut index.kill, s.kill_npcs(), idx);
            listen(&mut index.attack, s.attack_npcs(), idx);
            listen(&mut index.spawn, s.spawn_npcs(), idx);
            listen(&mut index.skill_see, s.skill_see_npcs(), idx);
            listen(&mut index.aggro_enter, s.aggro_enter_npcs(), idx);
            listen(&mut index.npc_hate, s.npc_hate_npcs(), idx);
            listen(&mut index.summon_spawn, s.summon_spawn_npcs(), idx);
            listen(&mut index.spell_finished, s.spell_finished_npcs(), idx);
            listen(&mut index.creature_see, s.creature_see_npcs(), idx);
            listen(&mut index.traps, s.trap_npcs(), idx);
            listen(&mut index.move_finished, s.move_finished_npcs(), idx);
            listen(&mut index.node_arrived, s.node_arrived_npcs(), idx);
            listen(&mut index.route_finished, s.route_finished_npcs(), idx);
            listen(&mut index.menu_select, s.menu_select_npcs(), idx);
            listen(&mut index.enter_zone, s.enter_zone_ids(), idx);
            listen(&mut index.exit_zone, s.exit_zone_ids(), idx);
            if s.zone_hears_npcs() {
                index
                    .npc_zone
                    .extend(s.enter_zone_ids().iter().chain(s.exit_zone_ids()));
            }
            listen(&mut index.creature_death, s.creature_death_npcs(), idx);
            listen(&mut index.first_talk, s.first_talk_npcs(), idx);
            listen(&mut index.item_talk, s.item_talk_items(), idx);
            listen(&mut index.item_add, s.item_add_items(), idx);
            listen(&mut index.item_create, s.item_create_items(), idx);
            listen(&mut index.damage_received, s.damage_received_npcs(), idx);
            listen(&mut index.instance_enter, s.instance_templates(), idx);
        }
        index.scripts = scripts;
        index
    }

    /// The same registry with the scripts called `names` left out.
    pub fn without(&self, names: &[&str]) -> Self {
        let kept = |script: &&Arc<dyn QuestScript>| !names.contains(&script.name());
        Self::new(self.scripts.iter().filter(kept).cloned().collect())
    }

    fn scripts_of(&self, indexes: &[usize]) -> Vec<Arc<dyn QuestScript>> {
        let script = |&i: &usize| self.scripts[i].clone();
        indexes.iter().map(script).collect()
    }

    /// The scripts that `map` lists under `id`, in registration order.
    fn listed(&self, map: &Listeners, id: i32) -> Vec<Arc<dyn QuestScript>> {
        map.get(&id).map_or_else(Vec::new, |v| self.scripts_of(v))
    }

    /// Scripts listening to Olympiad match results.
    pub fn olympiad_result_quests(&self) -> Vec<Arc<dyn QuestScript>> {
        self.scripts_of(&self.olympiad_results)
    }

    /// Scripts listening to Ceremony of Chaos match results.
    pub fn ceremony_result_quests(&self) -> Vec<Arc<dyn QuestScript>> {
        self.scripts_of(&self.ceremony_results)
    }

    /// Scripts subscribed to the `GLOBAL_PLAYERS` event stream.
    pub fn global_event_quests(&self) -> Vec<Arc<dyn QuestScript>> {
        self.scripts_of(&self.global_events)
    }

    /// The script owning `npc_id`'s chat window, if any (Java
    /// `npc.hasListener(ON_NPC_FIRST_TALK)` + the listener itself).
    pub fn first_talk_quests(&self, npc_id: i32) -> Vec<Arc<dyn QuestScript>> {
        self.listed(&self.first_talk, npc_id)
    }

    /// Scripts with an `ON_PLAYER_ITEM_ADD` listener on item `id`.
    pub fn item_add_quests(&self, id: i32) -> Vec<Arc<dyn QuestScript>> {
        self.listed(&self.item_add, id)
    }

    /// Scripts with an `ON_ITEM_CREATE` listener on item `id`.
    pub fn item_create_quests(&self, id: i32) -> Vec<Arc<dyn QuestScript>> {
        self.listed(&self.item_create, id)
    }

    /// Java `hasListener(ON_PLAYER_ITEM_ADD | ON_ITEM_CREATE, template)`.
    pub fn has_item_listener(&self, id: i32) -> bool {
        self.item_add.contains_key(&id) || self.item_create.contains_key(&id)
    }

    /// Scripts with an `ON_ITEM_TALK` listener on item `id`.
    pub fn item_talk_quests(&self, id: i32) -> Vec<Arc<dyn QuestScript>> {
        self.listed(&self.item_talk, id)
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
        self.listed(&self.talk, npc_id)
    }

    /// Scripts listing `npc_id` as a kill NPC.
    pub fn kill_quests(&self, npc_id: i32) -> Vec<Arc<dyn QuestScript>> {
        self.listed(&self.kill, npc_id)
    }

    /// Scripts listing `npc_id` as an attack NPC.
    pub fn attack_quests(&self, npc_id: i32) -> Vec<Arc<dyn QuestScript>> {
        self.listed(&self.attack, npc_id)
    }

    /// Scripts listing `npc_id` as a skill-see NPC.
    pub fn skill_see_quests(&self, npc_id: i32) -> Vec<Arc<dyn QuestScript>> {
        self.listed(&self.skill_see, npc_id)
    }

    /// Scripts listing `npc_id` as an aggro-range-enter NPC.
    pub fn aggro_enter_quests(&self, npc_id: i32) -> Vec<Arc<dyn QuestScript>> {
        self.listed(&self.aggro_enter, npc_id)
    }

    /// Scripts listing `npc_id` as an `onNpcHate` NPC.
    pub fn npc_hate_quests(&self, npc_id: i32) -> Vec<Arc<dyn QuestScript>> {
        self.listed(&self.npc_hate, npc_id)
    }

    /// Scripts listing `npc_id` as an `onSummonSpawn` summon.
    pub fn summon_spawn_quests(&self, npc_id: i32) -> Vec<Arc<dyn QuestScript>> {
        self.listed(&self.summon_spawn, npc_id)
    }

    /// Scripts listing `npc_id` as a spell-finished NPC.
    pub fn spell_finished_quests(&self, npc_id: i32) -> Vec<Arc<dyn QuestScript>> {
        self.listed(&self.spell_finished, npc_id)
    }

    /// Scripts listing `npc_id` as a creature-see NPC.
    pub fn creature_see_quests(&self, npc_id: i32) -> Vec<Arc<dyn QuestScript>> {
        self.listed(&self.creature_see, npc_id)
    }

    /// Scripts listing `npc_id` as a move-finished NPC.
    pub fn trap_quests(&self, id: i32) -> Vec<Arc<dyn QuestScript>> {
        self.listed(&self.traps, id)
    }

    pub fn move_finished_quests(&self, id: i32) -> Vec<Arc<dyn QuestScript>> {
        self.listed(&self.move_finished, id)
    }

    /// Scripts listing `npc_id` as a node-arrived NPC.
    pub fn node_arrived_quests(&self, id: i32) -> Vec<Arc<dyn QuestScript>> {
        self.listed(&self.node_arrived, id)
    }

    /// Scripts listing `npc_id` as a route-finished NPC.
    pub fn route_finished_quests(&self, id: i32) -> Vec<Arc<dyn QuestScript>> {
        self.listed(&self.route_finished, id)
    }

    /// Scripts with an `ON_NPC_MENU_SELECT` listener on NPC `id`.
    pub fn menu_select_quests(&self, id: i32) -> Vec<Arc<dyn QuestScript>> {
        self.listed(&self.menu_select, id)
    }

    /// Scripts listening for entry into zone `id`.
    pub fn enter_zone_quests(&self, id: i32) -> Vec<Arc<dyn QuestScript>> {
        self.listed(&self.enter_zone, id)
    }

    /// Scripts listening for exit from zone `id`.
    pub fn exit_zone_quests(&self, id: i32) -> Vec<Arc<dyn QuestScript>> {
        self.listed(&self.exit_zone, id)
    }

    /// Scripts with an `ON_CREATURE_DAMAGE_RECEIVED` listener on `npc_id`.
    pub fn damage_received_quests(&self, id: i32) -> Vec<Arc<dyn QuestScript>> {
        self.listed(&self.damage_received, id)
    }

    /// Scripts whose `InstanceScript.onEnter` serves template `id`.
    pub fn instance_enter_quests(&self, id: i32) -> Vec<Arc<dyn QuestScript>> {
        self.listed(&self.instance_enter, id)
    }

    /// Scripts with an `ON_CREATURE_DEATH` listener on `npc_id`.
    pub fn creature_death_quests(&self, id: i32) -> Vec<Arc<dyn QuestScript>> {
        self.listed(&self.creature_death, id)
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
        self.listed(&self.spawn, npc_id)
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

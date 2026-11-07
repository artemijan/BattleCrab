//! The quest registry: script list plus the per-event npc-id indices.

use super::QuestScript;
use std::collections::HashMap;
use std::sync::Arc;
/// The village-master `onEvent` tail: a dialog page of one of `npcs`
/// (`<npcId>-xx.htm`) coming back through a `Quest <name> <page>` bypass,
/// which the script simply echoes for [`show_result`] to render. `None` for
/// anything else, so the caller can fall through to its own handling.
pub fn echoed_page(event: &str, npcs: &[i32]) -> Option<String> {
    let own_page =
        event.ends_with(".htm") && npcs.iter().any(|id| event.starts_with(&id.to_string()));
    own_page.then(|| event.to_string())
}

/// Java `QuestManager` + the per-`NpcTemplate` listener containers, built
/// once at boot: name lookup plus npc-id → script indexes for the
/// start/talk/kill event routes.
pub struct QuestRegistry {
    scripts: Vec<Arc<dyn QuestScript>>,
    by_name: HashMap<&'static str, usize>,
    start: HashMap<i32, Vec<usize>>,
    talk: HashMap<i32, Vec<usize>>,
    kill: HashMap<i32, Vec<usize>>,
    attack: HashMap<i32, Vec<usize>>,
    spawn: HashMap<i32, Vec<usize>>,
    /// Summon NPC id → scripts with it in `summon_spawn_npcs`
    /// (`addSummonSpawnId`).
    summon_spawn: HashMap<i32, Vec<usize>>,
    skill_see: HashMap<i32, Vec<usize>>,
    aggro_enter: HashMap<i32, Vec<usize>>,
    spell_finished: HashMap<i32, Vec<usize>>,
    creature_see: HashMap<i32, Vec<usize>>,
    move_finished: HashMap<i32, Vec<usize>>,
    /// NPC id → scripts with it in `despawn_npcs` (`addDespawnId`).
    despawn: HashMap<i32, Vec<usize>>,
    enter_zone: HashMap<i32, Vec<usize>>,
    /// `enter_zone` for zones named by [`QuestScript::enter_zone_names`].
    enter_zone_name: HashMap<&'static str, Vec<usize>>,
    exit_zone: HashMap<i32, Vec<usize>>,
    creature_death: HashMap<i32, Vec<usize>>,
    first_talk: HashMap<i32, Vec<usize>>,
    item_add: HashMap<i32, Vec<usize>>,
    instance: HashMap<i32, Vec<usize>>,
    /// Scripts with `handles_global_events()` (login / tutorial-mark /
    /// item-pickup listeners).
    global_events: Vec<usize>,
}

impl QuestRegistry {
    pub fn new(scripts: Vec<Arc<dyn QuestScript>>) -> Self {
        let mut by_name = HashMap::new();
        let mut start: HashMap<i32, Vec<usize>> = HashMap::new();
        let mut talk: HashMap<i32, Vec<usize>> = HashMap::new();
        let mut kill: HashMap<i32, Vec<usize>> = HashMap::new();
        let mut attack: HashMap<i32, Vec<usize>> = HashMap::new();
        let mut spawn: HashMap<i32, Vec<usize>> = HashMap::new();
        let mut summon_spawn: HashMap<i32, Vec<usize>> = HashMap::new();
        let mut skill_see: HashMap<i32, Vec<usize>> = HashMap::new();
        let mut aggro_enter: HashMap<i32, Vec<usize>> = HashMap::new();
        let mut spell_finished: HashMap<i32, Vec<usize>> = HashMap::new();
        let mut creature_see: HashMap<i32, Vec<usize>> = HashMap::new();
        let mut move_finished: HashMap<i32, Vec<usize>> = HashMap::new();
        let mut despawn: HashMap<i32, Vec<usize>> = HashMap::new();
        let mut enter_zone: HashMap<i32, Vec<usize>> = HashMap::new();
        let mut enter_zone_name: HashMap<&'static str, Vec<usize>> = HashMap::new();
        let mut exit_zone: HashMap<i32, Vec<usize>> = HashMap::new();
        let mut creature_death: HashMap<i32, Vec<usize>> = HashMap::new();
        // Java notifies every `ON_NPC_FIRST_TALK` listener; each shows its own
        // page.
        let mut first_talk: HashMap<i32, Vec<usize>> = HashMap::new();
        let mut item_add: HashMap<i32, Vec<usize>> = HashMap::new();
        let mut instance: HashMap<i32, Vec<usize>> = HashMap::new();
        let mut global_events: Vec<usize> = Vec::new();
        for (idx, s) in scripts.iter().enumerate() {
            by_name.insert(s.name(), idx);
            if s.handles_global_events() {
                global_events.push(idx);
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
            for &id in s.summon_spawn_npcs() {
                summon_spawn.entry(id).or_default().push(idx);
            }
            for &id in s.skill_see_npcs() {
                skill_see.entry(id).or_default().push(idx);
            }
            for &id in s.aggro_enter_npcs() {
                aggro_enter.entry(id).or_default().push(idx);
            }
            for &id in s.spell_finished_npcs() {
                spell_finished.entry(id).or_default().push(idx);
            }
            for &id in s.creature_see_npcs() {
                creature_see.entry(id).or_default().push(idx);
            }
            for &id in s.despawn_npcs() {
                despawn.entry(id).or_default().push(idx);
            }
            for &id in s.move_finished_npcs() {
                move_finished.entry(id).or_default().push(idx);
            }
            for &id in s.enter_zone_ids() {
                enter_zone.entry(id).or_default().push(idx);
            }
            for &name in s.enter_zone_names() {
                enter_zone_name.entry(name).or_default().push(idx);
            }
            for &id in s.exit_zone_ids() {
                exit_zone.entry(id).or_default().push(idx);
            }
            for &id in s.creature_death_npcs() {
                creature_death.entry(id).or_default().push(idx);
            }
            for &id in s.first_talk_npcs() {
                first_talk.entry(id).or_default().push(idx);
            }
            for &id in s.item_add_ids() {
                item_add.entry(id).or_default().push(idx);
            }
            for &id in s.instance_template_ids() {
                instance.entry(id).or_default().push(idx);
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
            summon_spawn,
            skill_see,
            aggro_enter,
            creature_see,
            move_finished,
            despawn,
            enter_zone,
            enter_zone_name,
            exit_zone,
            creature_death,
            spell_finished,
            first_talk,
            item_add,
            instance,
            global_events,
        }
    }

    /// The listeners the `Quest` constructor adds from a quest's
    /// `NewQuestData` entry: for type 1, first talk on the start NPC and on a
    /// different end NPC. (Type 4's item talk has no data on this dist.)
    pub fn add_new_quest_hooks(&mut self, data: &crate::data::new_quest_data::NewQuestData) {
        for (idx, s) in self.scripts.iter().enumerate() {
            let Some(quest) = data.get(s.id()) else {
                continue;
            };
            if quest.quest_type != 1 {
                continue;
            }
            let mut npcs = vec![quest.start_npc_id];
            if quest.end_npc_id != quest.start_npc_id {
                npcs.push(quest.end_npc_id);
            }
            for npc in npcs.into_iter().filter(|&id| id > 0) {
                let v = self.first_talk.entry(npc).or_default();
                if !v.contains(&idx) {
                    v.push(idx);
                }
            }
        }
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

    /// Scripts listening for `item_id` arriving in an inventory.
    pub fn item_add_quests(&self, item_id: i32) -> Vec<Arc<dyn QuestScript>> {
        self.item_add
            .get(&item_id)
            .map(|v| v.iter().map(|&i| self.scripts[i].clone()).collect())
            .unwrap_or_default()
    }

    pub fn by_name(&self, name: &str) -> Option<Arc<dyn QuestScript>> {
        self.by_name.get(name).map(|&i| self.scripts[i].clone())
    }

    /// Every NPC id script `idx` registers a listener on (Java
    /// `getRegisteredIds(ListenerRegisterType.NPC)`), sorted: the `addXId`
    /// hooks registered per NPC template, plus the first-talk NPCs the
    /// `NewQuestData` entry adds.
    fn npc_ids(&self, idx: usize) -> std::collections::BTreeSet<i32> {
        let s = &self.scripts[idx];
        let mut ids: std::collections::BTreeSet<i32> = [
            s.aggro_enter_npcs(),
            s.attack_npcs(),
            s.kill_npcs(),
            s.creature_death_npcs(),
            s.creature_see_npcs(),
            s.move_finished_npcs(),
            s.start_npcs(),
            s.spell_finished_npcs(),
            s.skill_see_npcs(),
            s.spawn_npcs(),
            s.talk_npcs(),
            s.despawn_npcs(),
            s.summon_spawn_npcs(),
        ]
        .into_iter()
        .flatten()
        .copied()
        .collect();
        ids.extend(
            self.first_talk
                .iter()
                .filter(|(_, v)| v.contains(&idx))
                .map(|(&npc, _)| npc),
        );
        ids
    }

    /// The scripts that register any hook on `npc_id`, sorted and deduped —
    /// `//show_quests`' listing for an NPC target. Java gets the same set by
    /// walking every `EventType`'s listeners on the spawned NPC and collecting
    /// their owning quests into a `TreeSet` (alphabetical, one entry per
    /// quest however many hooks it registers).
    pub fn scripts_for_npc(&self, npc_id: i32) -> Vec<&'static str> {
        let mut v: Vec<&'static str> = (0..self.scripts.len())
            .filter(|&idx| self.npc_ids(idx).contains(&npc_id))
            .map(|idx| self.scripts[idx].name())
            .collect();
        v.sort_unstable();
        v.dedup();
        v
    }

    /// The scripts with player-wide listeners (`Containers.Players()`), sorted
    /// — `//show_quests`' listing for a player target.
    pub fn global_player_scripts(&self) -> Vec<&'static str> {
        let mut v: Vec<&'static str> = self
            .global_events
            .iter()
            .map(|&i| self.scripts[i].name())
            .collect();
        v.sort_unstable();
        v.dedup();
        v
    }

    /// `//quest_info`'s view of script `name`: its listener `EventType`s in
    /// `EventType` order, and its NPC ids (see [`Self::npc_ids`]). The event
    /// types are the ones the registry can tell from the hook lists; the
    /// per-script global and instance listeners carry no type here.
    pub fn listener_info(&self, name: &str) -> Option<(Vec<&'static str>, Vec<i32>)> {
        let &idx = self.by_name.get(name)?;
        let s = &self.scripts[idx];
        let first_talk = self.first_talk.values().any(|v| v.contains(&idx));
        let types = [
            (
                "ON_ATTACKABLE_AGGRO_RANGE_ENTER",
                !s.aggro_enter_npcs().is_empty(),
            ),
            ("ON_ATTACKABLE_ATTACK", !s.attack_npcs().is_empty()),
            ("ON_ATTACKABLE_KILL", !s.kill_npcs().is_empty()),
            ("ON_CREATURE_DEATH", !s.creature_death_npcs().is_empty()),
            ("ON_CREATURE_SEE", !s.creature_see_npcs().is_empty()),
            (
                "ON_CREATURE_ZONE_ENTER",
                !s.enter_zone_ids().is_empty() || !s.enter_zone_names().is_empty(),
            ),
            ("ON_CREATURE_ZONE_EXIT", !s.exit_zone_ids().is_empty()),
            ("ON_NPC_FIRST_TALK", first_talk),
            ("ON_NPC_MOVE_FINISHED", !s.move_finished_npcs().is_empty()),
            ("ON_NPC_QUEST_START", !s.start_npcs().is_empty()),
            ("ON_NPC_SKILL_FINISHED", !s.spell_finished_npcs().is_empty()),
            ("ON_NPC_SKILL_SEE", !s.skill_see_npcs().is_empty()),
            ("ON_NPC_SPAWN", !s.spawn_npcs().is_empty()),
            ("ON_NPC_TALK", !s.talk_npcs().is_empty()),
            ("ON_NPC_DESPAWN", !s.despawn_npcs().is_empty()),
            ("ON_PLAYER_ITEM_ADD", !s.item_add_ids().is_empty()),
            ("ON_PLAYER_SUMMON_SPAWN", !s.summon_spawn_npcs().is_empty()),
        ]
        .into_iter()
        .filter(|&(_, has)| has)
        .map(|(t, _)| t)
        .collect();
        Some((types, self.npc_ids(idx).into_iter().collect()))
    }

    /// Java `ScriptManager.removeScript` plus `unregisterMe` on every listener
    /// of `name`: the registry rebuilt without it.
    pub fn without(
        &self,
        name: &str,
        new_quests: &crate::data::new_quest_data::NewQuestData,
    ) -> Self {
        let scripts = self
            .scripts
            .iter()
            .filter(|s| s.name() != name)
            .cloned()
            .collect();
        let mut r = Self::new(scripts);
        r.add_new_quest_hooks(new_quests);
        r
    }

    /// The registry rebuilt with `script` registered last, as a script the
    /// engine executes again registers after the others.
    pub fn with(
        &self,
        script: Arc<dyn QuestScript>,
        new_quests: &crate::data::new_quest_data::NewQuestData,
    ) -> Self {
        let mut scripts = self.scripts.clone();
        scripts.push(script);
        let mut r = Self::new(scripts);
        r.add_new_quest_hooks(new_quests);
        r
    }

    /// Every registered script's name, sorted — the `//quest_info` listing.
    pub fn names(&self) -> Vec<&'static str> {
        let mut v: Vec<&'static str> = self.scripts.iter().map(|s| s.name()).collect();
        v.sort_unstable();
        v
    }

    /// Every registered script, in registration order.
    pub fn all(&self) -> Vec<Arc<dyn QuestScript>> {
        self.scripts.clone()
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

    /// Scripts listing `npc_id` as a despawn NPC.
    pub fn despawn_quests(&self, npc_id: i32) -> Vec<Arc<dyn QuestScript>> {
        self.despawn
            .get(&npc_id)
            .map(|v| v.iter().map(|&i| self.scripts[i].clone()).collect())
            .unwrap_or_default()
    }

    /// Scripts listing `npc_id` as a move-finished NPC.
    pub fn move_finished_quests(&self, id: i32) -> Vec<Arc<dyn QuestScript>> {
        self.move_finished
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

    /// Scripts listening for entry into the zone named `name`.
    pub fn enter_zone_name_quests(&self, name: &str) -> Vec<Arc<dyn QuestScript>> {
        self.enter_zone_name
            .get(name)
            .map(|v| v.iter().map(|&i| self.scripts[i].clone()).collect())
            .unwrap_or_default()
    }

    /// Scripts listening to instances of template `id`.
    pub fn instance_quests(&self, id: i32) -> Vec<Arc<dyn QuestScript>> {
        self.instance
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

    /// Whether any script listens for entry into the zone named `name`.
    pub fn has_zone_name_listener(&self, name: &str) -> bool {
        self.enter_zone_name.contains_key(name)
    }

    /// Whether any script watches `npc_id` for creatures entering sight.
    pub fn has_creature_see(&self, npc_id: i32) -> bool {
        self.creature_see.contains_key(&npc_id)
    }

    /// Scripts listing `npc_id` as a summon spawn NPC.
    pub fn summon_spawn_quests(&self, npc_id: i32) -> Vec<Arc<dyn QuestScript>> {
        self.summon_spawn
            .get(&npc_id)
            .map(|v| v.iter().map(|&i| self.scripts[i].clone()).collect())
            .unwrap_or_default()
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

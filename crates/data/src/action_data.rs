use crate::xml;
use quick_xml::events::Event;
use rustc_hash::FxHashMap;
use tracing::info;

pub const ACTION_DATA_FILE: &str = "data/ActionData.xml";

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct ActionRow {
    /// Empty for rows that name no handler: the client resolves those itself.
    pub handler: String,
    /// Absent means 0; the meaning is the handler's (social id, skill id, store
    /// type).
    pub option: i32,
}

#[derive(Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct ActionData {
    action_ids: Vec<i32>,
    rows: FxHashMap<i32, ActionRow>,
    /// Skill id to action id; a later row for the same skill wins.
    #[serde(default)]
    skill_actions: FxHashMap<i32, i32>,
}

impl ActionData {
    #[must_use]
    pub fn load() -> Self {
        Self::load_from("")
    }
    pub fn load_from(file_path: &str) -> Self {
        let mut action_ids = Vec::new();
        let mut rows: FxHashMap<i32, ActionRow> = FxHashMap::default();
        let mut skill_actions: FxHashMap<i32, i32> = FxHashMap::default();
        let content = xml::read_required("ActionData", file_path, ACTION_DATA_FILE);
        for event in xml::events(&content) {
            match event {
                Event::Start(e) | Event::Empty(e) if e.name().as_ref() == "action" => {
                    let attr = |key: &str| xml::attr_str(&e, key);
                    let Some(id) = attr("id").and_then(|v| v.parse::<i32>().ok()) else {
                        continue;
                    };
                    action_ids.push(id);
                    let handler = attr("handler").unwrap_or_default();
                    let option = attr("option")
                        .and_then(|v| v.parse::<i32>().ok())
                        .unwrap_or(0);
                    if handler == "PetSkillUse" || handler == "ServitorSkillUse" {
                        skill_actions.insert(option, id);
                    }
                    rows.insert(id, ActionRow { handler, option });
                }
                _ => {}
            }
        }

        info!(
            "ActionData: Loaded {} action ids ({} servitor skills).",
            action_ids.len(),
            rows.values()
                .filter(|r| r.handler == "ServitorSkillUse")
                .count()
        );
        Self {
            action_ids,
            rows,
            skill_actions,
        }
    }

    #[must_use]
    pub fn action_ids(&self) -> &[i32] {
        &self.action_ids
    }

    #[must_use]
    pub fn row(&self, action_id: i32) -> Option<&ActionRow> {
        self.rows.get(&action_id)
    }

    #[doc(hidden)]
    #[must_use]
    pub fn empty() -> Self {
        Self::default()
    }

    /// The summon action-bar button that casts `skill_id`, or `-1`. Sent in the
    /// summon's `MagicSkillUse` so the client greys the button for the reuse.
    #[must_use]
    pub fn skill_action_id(&self, skill_id: i32) -> i32 {
        self.skill_actions.get(&skill_id).copied().unwrap_or(-1)
    }

    fn bound_skill(&self, action_id: i32, handler: &str) -> Option<i32> {
        let row = self.row(action_id)?;
        (row.handler == handler).then_some(row.option)
    }

    #[must_use]
    pub fn servitor_skill(&self, action_id: i32) -> Option<i32> {
        self.bound_skill(action_id, "ServitorSkillUse")
    }

    /// The option is a skill id; its level comes from the pet's `PetData`.
    #[must_use]
    pub fn pet_skill(&self, action_id: i32) -> Option<i32> {
        self.bound_skill(action_id, "PetSkillUse")
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn insert_row_for_test(&mut self, action_id: i32, handler: &str, option: i32) {
        self.action_ids.push(action_id);
        if handler == "PetSkillUse" || handler == "ServitorSkillUse" {
            self.skill_actions.insert(option, action_id);
        }
        self.rows.insert(
            action_id,
            ActionRow {
                handler: handler.to_string(),
                option,
            },
        );
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn insert_servitor_skill_for_test(&mut self, action_id: i32, skill_id: i32) {
        self.insert_row_for_test(action_id, "ServitorSkillUse", skill_id);
    }
}

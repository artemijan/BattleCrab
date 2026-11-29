//! Port of `data/xml/MableGameData`'s file half — `data/MableGameData.xml`,
//! the mable board game (`game_loop::character::mable_game`). Off in this
//! dist (`<list enabled="false">`), in which case nothing else is read.
//!
//! Java quirks kept: a cell with an empty `params` has one param, 0; a cell
//! of an unknown colour is dropped with a warning, and the board's last cell
//! is the cell count, not the highest id.

use crate::data::xml;
use quick_xml::events::Event;
use tracing::{info, warn};

pub const MABLE_GAME_FILE: &str = "data/MableGameData.xml";

/// `MableGameCellColor`, by client id.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum CellColor {
    LightBlue,
    Yellow,
    Purple,
    Red,
    DarkRed,
    Green,
    BurningRed,
    DarkPurple,
}

impl CellColor {
    /// `getByClientId`.
    pub fn from_client_id(id: i32) -> Option<Self> {
        Some(match id {
            1 => Self::LightBlue,
            2 => Self::Yellow,
            3 => Self::Purple,
            4 => Self::Red,
            5 => Self::DarkRed,
            7 => Self::Green,
            8 => Self::BurningRed,
            9 => Self::DarkPurple,
            _ => return None,
        })
    }

    /// `getClientId`.
    pub fn client_id(self) -> i32 {
        match self {
            Self::LightBlue => 1,
            Self::Yellow => 2,
            Self::Purple => 3,
            Self::Red => 4,
            Self::DarkRed => 5,
            Self::Green => 7,
            Self::BurningRed => 8,
            Self::DarkPurple => 9,
        }
    }
}

/// `MableGameCell`.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct MableCell {
    pub id: i32,
    pub color: CellColor,
    pub name: String,
    pub params: Vec<i32>,
    /// `(item id, count)`.
    pub rewards: Vec<(i32, i64)>,
}

#[derive(Debug, Default, Clone, serde::Serialize, serde::Deserialize)]
pub struct MableGameData {
    pub enabled: bool,
    pub daily_available_rounds: i32,
    pub common_dice_limit: i32,
    /// `roundReward`, `(item id, count)`.
    pub round_reward: Option<(i32, i64)>,
    /// `resetItems`, `(item id, count)`.
    pub reset_items: Vec<(i32, i64)>,
    cells: std::collections::HashMap<i32, MableCell>,
}

impl MableGameData {
    pub fn load_from(file_path: &str) -> Self {
        let mut data = Self::default();
        if let Ok(content) = std::fs::read_to_string(format!("{file_path}{MABLE_GAME_FILE}")) {
            data.parse(&content);
        }
        if data.enabled {
            info!("MableGameData: Loaded ({} cells)", data.cells.len());
        } else {
            info!("MableGameData: Disabled");
        }
        data
    }

    fn parse(&mut self, content: &str) {
        // The element whose text is being read, and the cell being built.
        let mut text_of: Option<&'static str> = None;
        let mut cell: Option<PendingCell> = None;
        let mut in_reset_items = false;
        for event in xml::events(content) {
            let (e, empty) = match &event {
                Event::Start(e) => (e, false),
                Event::Empty(e) => (e, true),
                Event::Text(t) => {
                    if let Some(which) = text_of.take()
                        && let Ok(v) = AsRef::<str>::as_ref(t).trim().parse::<i32>()
                    {
                        match which {
                            "rounds" => self.daily_available_rounds = v,
                            _ => self.common_dice_limit = v,
                        }
                    }
                    continue;
                }
                Event::End(e) => {
                    match e.name().as_ref() {
                        "resetItems" => in_reset_items = false,
                        "cell" => self.finish_cell(cell.take()),
                        _ => {}
                    }
                    continue;
                }
                _ => continue,
            };
            match e.name().as_ref() {
                "list" => {
                    self.enabled = xml::attr_str(e, "enabled").is_some_and(|v| v == "true");
                    if !self.enabled {
                        self.daily_available_rounds = 0;
                        self.common_dice_limit = 0;
                        return;
                    }
                }
                "dailyAvailableRounds" => text_of = Some("rounds"),
                "commonDiceLimit" => text_of = Some("dice"),
                "roundReward" => {
                    let id = xml::attr_i32(e, "id").unwrap_or(0);
                    let count = xml::attr_i32(e, "count").unwrap_or(0);
                    self.round_reward = Some((id, i64::from(count)));
                }
                "resetItems" => in_reset_items = !empty,
                "cell" => {
                    let raw = xml::attr_str(e, "params").unwrap_or_default();
                    let params: Vec<i32> = if raw.trim().is_empty() {
                        vec![0]
                    } else {
                        raw.split(';')
                            .map(|p| p.trim().parse().unwrap_or(0))
                            .collect()
                    };
                    let pending = PendingCell {
                        id: xml::attr_i32(e, "id").unwrap_or(0),
                        color: xml::attr_i32(e, "color").unwrap_or(0),
                        name: xml::attr_str(e, "name").unwrap_or_default(),
                        params,
                        rewards: Vec::new(),
                    };
                    if empty {
                        self.finish_cell(Some(pending));
                    } else {
                        cell = Some(pending);
                    }
                }
                "item" => {
                    let id = xml::attr_i32(e, "id").unwrap_or(0);
                    let count = i64::from(xml::attr_i32(e, "count").unwrap_or(0));
                    if let Some(c) = cell.as_mut() {
                        c.rewards.push((id, count));
                    } else if in_reset_items {
                        self.reset_items.push((id, count));
                    }
                }
                _ => {}
            }
        }
    }

    fn finish_cell(&mut self, cell: Option<PendingCell>) {
        let Some(c) = cell else {
            return;
        };
        let Some(color) = CellColor::from_client_id(c.color) else {
            warn!(
                "MableGameData: Missing color: {} for cell id: {}",
                c.color, c.id
            );
            return;
        };
        self.cells.insert(
            c.id,
            MableCell {
                id: c.id,
                color,
                name: c.name,
                params: c.params,
                rewards: c.rewards,
            },
        );
    }

    /// `getHighestCellId()`: the number of cells.
    pub fn highest_cell_id(&self) -> i32 {
        self.cells.len() as i32
    }

    /// `getCellById`.
    pub fn cell(&self, id: i32) -> Option<&MableCell> {
        self.cells.get(&id)
    }

    #[cfg(test)]
    pub fn parse_for_test(content: &str) -> Self {
        let mut data = Self::default();
        data.parse(content);
        data
    }
}

/// A `<cell>` while its rewards are read.
struct PendingCell {
    id: i32,
    color: i32,
    name: String,
    params: Vec<i32>,
    rewards: Vec<(i32, i64)>,
}

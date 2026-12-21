//! The halls of the eight powers (instance templates 272–279) and Faeron
//! Village (280) — port of
//! `dist/game/data/scripts/instances/BalthusKnights/PowerOf*/` and
//! `FaeronVillage/`: where a Balthus Knight takes back one of the third
//! classes, by what they are (10556, 10557).
//!

use crate::game_loop::quests::{QuestCtx, QuestScript};

const FORGOTTEN_POWER: &str = "Q10556_ForgottenPowerStartOfFate";
const WINDS_OF_FATE: &str = "Q10557_NewPowerWindsOfFate";

const HUMAN: i32 = 0;
const ELF: i32 = 1;
const DARK_ELF: i32 = 2;
const ORC: i32 = 3;
const DWARF: i32 = 4;
const KAMAEL: i32 = 5;

/// Its name, directory, template, who stands there, the page for each race
/// and the pages chosen from those.
#[derive(Clone, Copy)]
pub struct PowerHall {
    name: &'static str,
    dir: &'static str,
    template: i32,
    npc: [i32; 1],
    races: &'static [(i32, &'static str)],
    chosen: &'static [&'static str],
}

const DUMMY_HUMAN: &str = "human_select_dummy.htm";
const DUMMY_ORC: &str = "orc_select_dummy.htm";

#[rustfmt::skip]
pub const HALLS: [PowerHall; 8] = [
    PowerHall {
        name: "PowerOfAbelius", dir: "instances/BalthusKnights/PowerOfAbelius", template: 272, npc: [34386],
        races: &[(HUMAN, DUMMY_HUMAN), (ELF, "awakening_symbol1150.htm"), (DARK_ELF, "awakening_symbol1151.htm")],
        chosen: &["awakening_symbol1148.htm", "awakening_symbol1149.htm"],
    },
    PowerHall {
        name: "PowerOfSapyros", dir: "instances/BalthusKnights/PowerOfSapyros", template: 273, npc: [34387],
        races: &[(HUMAN, DUMMY_HUMAN), (ORC, DUMMY_ORC), (DWARF, "awakening_symbol2156.htm"), (KAMAEL, "awakening_symbol2157.htm")],
        chosen: &["awakening_symbol2152.htm", "awakening_symbol2153.htm", "awakening_symbol2154.htm", "awakening_symbol2155.htm"],
    },
    PowerHall {
        name: "PowerOfKashnaga", dir: "instances/BalthusKnights/PowerOfKashnaga", template: 274, npc: [34388],
        races: &[(HUMAN, "awakening_symbol3158.htm"), (ELF, "awakening_symbol3159.htm"), (DARK_ELF, "awakening_symbol3160.htm"), (DWARF, "awakening_symbol3161.htm")],
        chosen: &[],
    },
    PowerHall {
        name: "PowerOfCranigg", dir: "instances/BalthusKnights/PowerOfCranigg", template: 275, npc: [34389],
        races: &[(HUMAN, "awakening_symbol4162.htm"), (ELF, "awakening_symbol4163.htm"), (DARK_ELF, "awakening_symbol4164.htm"), (KAMAEL, "awakening_symbol4165.htm")],
        chosen: &[],
    },
    PowerHall {
        name: "PowerOfNaviarope", dir: "instances/BalthusKnights/PowerOfNaviarope", template: 276, npc: [34392],
        races: &[(HUMAN, "awakening_symbol7176.htm"), (ELF, "awakening_symbol7177.htm"), (DARK_ELF, "awakening_symbol7178.htm")],
        chosen: &[],
    },
    PowerHall {
        name: "PowerOfRaister", dir: "instances/BalthusKnights/PowerOfRaister", template: 277, npc: [34391],
        races: &[(HUMAN, "awakening_symbol6171.htm"), (ELF, "awakening_symbol6172.htm"), (DARK_ELF, "awakening_symbol6173.htm"), (ORC, DUMMY_ORC)],
        chosen: &["awakening_symbol6174.htm", "awakening_symbol6175.htm"],
    },
    PowerHall {
        name: "PowerOfSoltkreig", dir: "instances/BalthusKnights/PowerOfSoltkreig", template: 278, npc: [34390],
        races: &[(HUMAN, DUMMY_HUMAN), (ELF, "awakening_symbol5168.htm"), (DARK_ELF, "awakening_symbol5169.htm"), (KAMAEL, "awakening_symbol5170.htm")],
        chosen: &["awakening_symbol5166.htm", "awakening_symbol5167.htm"],
    },
    PowerHall {
        name: "PowerOfLakcis", dir: "instances/BalthusKnights/PowerOfLakcis", template: 279, npc: [34393],
        races: &[(HUMAN, "awakening_symbol8179.htm"), (ELF, "awakening_symbol8180.htm"), (DARK_ELF, "awakening_symbol8181.htm")],
        chosen: &[],
    },
];

impl QuestScript for PowerHall {
    fn id(&self) -> i32 {
        -1
    }

    fn name(&self) -> &'static str {
        self.name
    }

    fn html_dir(&self) -> &'static str {
        self.dir
    }

    fn start_npcs(&self) -> &[i32] {
        &self.npc
    }

    fn talk_npcs(&self) -> &[i32] {
        &[]
    }

    fn first_talk_npcs(&self) -> &[i32] {
        &self.npc
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        let race = ctx.player_race();
        self.races
            .iter()
            .find(|(r, _)| *r == race && ctx.npc_instance() > 0)
            .map(|(_, page)| page.to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if event == "enterInstance" {
            if ctx.with_other_quest(FORGOTTEN_POWER, |q| q.is_started()) == Some(true) {
                ctx.enter_instance(self.template);
            }
            return None;
        }
        self.chosen
            .iter()
            .find(|page| **page == event)
            .map(|page| page.to_string())
    }
}

pub struct FaeronVillage;

impl QuestScript for FaeronVillage {
    fn id(&self) -> i32 {
        -1
    }

    fn name(&self) -> &'static str {
        "FaeronVillage"
    }

    fn html_dir(&self) -> &'static str {
        "instances/BalthusKnights/FaeronVillage"
    }

    fn start_npcs(&self) -> &[i32] {
        &[34394]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[]
    }

    fn first_talk_npcs(&self) -> &[i32] {
        &[34394]
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        let page = match ctx.player_class_id() {
            190 => "serenia002.htm",
            191 => "serenia001.htm",
            _ => return None,
        };
        (ctx.npc_instance() > 0).then(|| page.to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if event == "enterInstance"
            && ctx.with_other_quest(WINDS_OF_FATE, |q| q.is_started()) == Some(true)
        {
            ctx.enter_instance(280);
        }
        None
    }
}

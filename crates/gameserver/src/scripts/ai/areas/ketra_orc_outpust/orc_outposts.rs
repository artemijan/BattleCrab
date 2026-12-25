//! Those who serve the allies of the Ketra Orcs and of the Varka Silenos —
//! port of `ai/areas/KetraOrcOutpust/KetraOrcSupport` and
//! `ai/areas/VarkaSilenosBarracks/VarkaSilenosSupport`. One file for both,
//! filed under the Ketra one.
//!
//! F256: the gatekeepers asked for the teleport lists of levels 4 and 5 by
//! those numbers. The lists are called 1 and 2, so nobody ever got one.

use crate::game_loop::npc::teleporter::show_teleport_list;
use crate::game_loop::quests::{QuestCtx, QuestScript};
use data::model::components::stats::Vitals;

/// Focus, Death Whisper, Might, Acumen, Berserker, Vampiric Rage, Empower and
/// Haste, and what each costs.
const BUFFS: [(i32, i64); 8] = [
    (4359, 2),
    (4360, 2),
    (4345, 3),
    (4355, 3),
    (4352, 3),
    (4354, 3),
    (4356, 6),
    (4357, 6),
];

/// The page of each by the alliance's level, from none to the fifth.
const FRIEND: [&str; 6] = ["no", "friend", "friend", "friend", "friend", "friend"];
const BUFFER: [&str; 6] = ["03", "01", "01", "04", "04", "04"];
const WAREHOUSE: [&str; 6] = ["no", "01", "02", "02", "02", "02"];
const TRADER: [&str; 6] = ["no", "01", "01", "02", "02", "03"];
const GATEKEEPER: [&str; 6] = ["no", "01", "01", "01", "02", "03"];
/// Hierarch, messenger, soul guide, grocer, warehouse keeper, trader and
/// gatekeeper.
const PAGES: [[&str; 6]; 7] = [
    FRIEND, FRIEND, BUFFER, FRIEND, WAREHOUSE, TRADER, GATEKEEPER,
];

pub struct Outpost {
    name: &'static str,
    dir: &'static str,
    npcs: [i32; 7],
    /// The marks of the alliance, from the first level to the fifth.
    marks: [i32; 5],
    /// What the soul guide takes.
    price: i32,
}

pub const KETRA: Outpost = Outpost {
    name: "KetraOrcSupport",
    dir: "ai/areas/KetraOrcOutpust/KetraOrcSupport",
    npcs: [31370, 31371, 31372, 31373, 31374, 31375, 31376],
    marks: [7211, 7212, 7213, 7214, 7215],
    price: 7186,
};

pub const VARKA: Outpost = Outpost {
    name: "VarkaSilenosSupport",
    dir: "ai/areas/VarkaSilenosBarracks/VarkaSilenosSupport",
    npcs: [31377, 31378, 31379, 31380, 31381, 31382, 31383],
    marks: [7221, 7222, 7223, 7224, 7225],
    price: 7187,
};

impl Outpost {
    fn alliance_level(&self, ctx: &QuestCtx) -> usize {
        let mark = |&mark: &i32| ctx.quest_items_count(mark) > 0;
        self.marks.iter().position(mark).map_or(0, |i| i + 1)
    }
}

impl QuestScript for Outpost {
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
        &self.npcs
    }

    fn talk_npcs(&self) -> &[i32] {
        &self.npcs
    }

    fn first_talk_npcs(&self) -> &[i32] {
        &self.npcs
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        let who = self.npcs.iter().position(|&npc| npc == ctx.npc_id)?;
        let page = PAGES[who][self.alliance_level(ctx)];
        Some(format!("{}-{page}.html", ctx.npc_id))
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        let npc = ctx.npc;
        if event == "TELEPORT" {
            let list = match self.alliance_level(ctx) {
                4 => "list1",
                5 => "list2",
                _ => return None,
            };
            let bypass = format!("npc_{npc}_teleport");
            show_teleport_list(ctx.world, ctx.client_id, ctx.player, npc, list, &bypass);
            return None;
        }
        let n: usize = event.parse().ok()?;
        let (skill, cost) = *BUFFS.get(n.checked_sub(1)?)?;
        if ctx.quest_items_count(self.price) < cost {
            return Some(format!("{}-02.html", self.npcs[2]));
        }
        ctx.take_items(self.price, cost);
        ctx.npc_do_cast(npc, ctx.player, (skill, 1));
        if let Some(v) = ctx.world.objects.get_component_mut::<Vitals>(&npc) {
            v.cur_hp = f64::from(v.max_hp);
            v.cur_mp = f64::from(v.max_mp);
        }
        None
    }
}

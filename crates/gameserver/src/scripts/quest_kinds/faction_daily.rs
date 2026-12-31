//! The faction dailies with several mission sizes: the npc offers a small
//! hunt, larger ones to those its faction trusts more, and once the hunt is
//! done pays a supply box, exp and faction points in proportion to its size.
//!
//! With three sizes cond 1 is the choice, 2..=4 the hunts under way, 5..=7 the
//! same hunts done; with two or four sizes likewise.

use super::kills;
use crate::game_loop::quests::tables::{Cond, DONE_FOR_TODAY, StartRule};
use crate::game_loop::quests::{QuestCtx, QuestType};
use data::enums::Faction;
use network::server_packets::quest_sounds;

/// What the pages of each mission size end in.
const TIERS: [&str; 4] = ["", "a", "b", "d"];

/// One faction's missions, as its npc hands them out.
pub(in crate::scripts) struct Missions {
    pub faction: Faction,
    /// The npc that offers the hunt; its pages start with its id.
    pub npc: i32,
    /// The npc that takes the hunt in and pays.
    pub payer: i32,
    /// The trust each mission after the smallest one needs.
    pub larger_from: &'static [i32],
    pub min_level: i32,
    /// The basic, the intermediate and the advanced supply box.
    pub boxes: [i32; 3],
    /// What the smallest mission pays; the others two, three, four times that.
    pub exp: i64,
    pub sp: i64,
    /// What a mission of this size pays on top.
    pub bonus: fn(&mut QuestCtx, i32),
}

/// A daily that pays nothing on top.
pub(in crate::scripts) const NO_BONUS: fn(&mut QuestCtx, i32) = |_, _| {};

/// Ceriel, who hands out the Mother Tree dailies (674, 675).
pub(in crate::scripts) const CERIEL: i32 = 34415;
/// Nerupa, who pays for them.
pub(in crate::scripts) const NERUPA: i32 = 34412;

/// Shumadriba (923, 924).
pub(in crate::scripts) const SHUMADRIBA: i32 = 34217;

/// Shumadriba's two dailies, which differ only in their monsters, what they
/// count and the three supply boxes they pay from.
pub(in crate::scripts) const fn shumadriba(boxes: [i32; 3]) -> Missions {
    Missions {
        faction: Faction::GiantTrackers,
        npc: SHUMADRIBA,
        payer: SHUMADRIBA,
        larger_from: &[1, 3],
        min_level: SHUMADRIBA_MIN_LEVEL,
        boxes,
        exp: 14_831_100_000,
        sp: 14_831_100,
        bonus: NO_BONUS,
    }
}
pub(in crate::scripts) const SHUMADRIBA_START: &[StartRule] =
    &[(Cond::MinLevel(SHUMADRIBA_MIN_LEVEL), "34217-00.htm")];
const SHUMADRIBA_MIN_LEVEL: i32 = 100;

impl Missions {
    /// How many sizes there are.
    fn sizes(&self) -> i32 {
        self.larger_from.len() as i32 + 1
    }

    /// The sizes the npc trusts this player with.
    fn offered(&self, ctx: &QuestCtx) -> usize {
        let trust = ctx.faction_level(self.faction);
        1 + self.larger_from.partition_point(|&from| trust >= from)
    }

    /// The choice of missions, by what the player may take.
    fn choice(&self, ctx: &QuestCtx) -> String {
        format!("{}-04{}.htm", self.npc, TIERS[self.offered(ctx) - 1])
    }

    pub(in crate::scripts) fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "select_mission" => {
                ctx.accept_quest()?;
                return Some(self.choice(ctx));
            }
            "return" => return Some(self.choice(ctx)),
            _ if event == format!("{}-10.html", self.payer) => return self.pay(ctx, event),
            _ => {}
        }
        let page = event.strip_prefix(&format!("{}-", self.npc))?;
        let tiers = &TIERS[..=self.larger_from.len()];
        // The offer, and the pages that describe one mission.
        let shown = matches!(page, "02.htm" | "03.htm")
            || tiers.iter().any(|tier| page == format!("04{tier}.htm"))
            || tiers.iter().any(|tier| page == format!("06{tier}.html"));
        if !shown {
            let size = tiers
                .iter()
                .position(|tier| page == format!("07{tier}.html"))?;
            if !ctx.is_cond(1) || size >= self.offered(ctx) {
                return None;
            }
            ctx.set_cond(2 + size as i32, true);
        }
        Some(event.to_string())
    }

    fn pay(&self, ctx: &mut QuestCtx, page: &str) -> Option<String> {
        let size = ctx.cond() - self.sizes() - 1;
        if size < 1 {
            return None;
        }
        if ctx.player_level() < self.min_level {
            return Some(ctx.no_quest_level_reward_html());
        }
        let [basic, intermediate, advanced] = self.boxes;
        let (rare, some, most) = match size {
            1 => (advanced, intermediate, basic),
            2 => (advanced, basic, intermediate),
            _ => (basic, intermediate, advanced),
        };
        let prize = match ctx.roll(100) {
            ..2 => rare,
            2..20 => some,
            _ => most,
        };
        ctx.give_items(prize, if size == 4 { 2 } else { 1 });
        ctx.add_exp_and_sp(self.exp * i64::from(size), self.sp * i64::from(size));
        ctx.add_faction_points(self.faction, 100 * size);
        (self.bonus)(ctx, size);
        ctx.exit_quest_type(QuestType::Daily, true);
        Some(page.to_string())
    }

    /// `{npc}-01.htm` to offer the daily, the choice of missions while none is
    /// picked, `{npc}-08….html` while one runs, and `{payer}-09.html` once it
    /// is done.
    pub(in crate::scripts) fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if let Some(page) = ctx.done_today(DONE_FOR_TODAY) {
            return Some(page);
        }
        let running = ctx.cond() - 2;
        Some(if ctx.is_started() && running >= self.sizes() {
            if ctx.npc_id != self.payer {
                return Some(ctx.no_quest_html());
            }
            format!("{}-09.html", self.payer)
        } else if ctx.npc_id != self.npc {
            ctx.no_quest_html()
        } else if ctx.is_created() {
            format!("{}-01.htm", self.npc)
        } else if !ctx.is_started() {
            ctx.no_quest_html()
        } else if running < 0 {
            self.choice(ctx)
        } else {
            format!("{}-08{}.html", self.npc, TIERS[running as usize])
        })
    }

    /// Every member of the killer's party near the monster looks for one more
    /// `item`; the smallest mission is done at `needed`, the next at twice
    /// that.
    pub(in crate::scripts) fn collect(
        &self,
        ctx: &mut QuestCtx,
        item: i32,
        needed: i64,
        chance: f64,
    ) {
        kills::each_near(ctx, |ctx| {
            let (cond, sizes) = (ctx.cond(), self.sizes());
            let needed = i64::from(cond - 1) * needed;
            if (2..2 + sizes).contains(&cond)
                && ctx.give_item_randomly(item, 1, needed, chance, true)
            {
                ctx.set_cond(cond + sizes, true);
            }
        });
    }

    /// One more kill on the variable `var`; the smallest mission is done at
    /// `needed`, the next at twice that.
    pub(in crate::scripts) fn count(&self, ctx: &mut QuestCtx, var: &str, needed: i32) {
        let (cond, sizes) = (ctx.cond(), self.sizes());
        if !(2..2 + sizes).contains(&cond) {
            return;
        }
        let killed = ctx.get_int(var) + 1;
        ctx.set_var(var, killed.to_string());
        // Java plays the item sound for every one, and the step's on top
        // at the last.
        ctx.play_sound(quest_sounds::ITEMGET);
        if killed >= (cond - 1) * needed {
            ctx.set_cond(cond + sizes, true);
        }
        ctx.send_npc_log_list();
    }
}

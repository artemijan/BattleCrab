use super::{QuestCtx, QuestType};
use data::enums::Faction;
use data::model::quest::state;
use network::server_packets::quest_sounds;
use std::ops::RangeInclusive;

pub const NO_QUEST: &str = "noquest.htm";
pub const ALREADY_COMPLETED: &str = "alreadyCompleted.html";
pub const DONE_FOR_TODAY: &str = "alreadyCompletedDaily.html";

/// The first rule not met answers; an empty page refuses without a word.
pub type StartRule = (Cond, &'static str);

pub enum Cond {
    MinLevel(i32),
    MaxLevel(i32),
    /// Both ends included.
    Levels(i32, i32),
    LevelIn(RangeInclusive<i32>),
    Race(i32),
    NotRace(i32),
    Category(&'static str),
    NotCategory(&'static str),
    MainClass,
    Subclass,
    Class(i32),
    Mage,
    Finished(&'static str),
    NotFinished(&'static str),
    /// Another quest is under way: its `cond` is not 0.
    Begun(&'static str),
    NotTaken(&'static str),
    Holds(i32, i64),
    FactionLevel(Faction, i32),
}

impl Cond {
    fn is_met(&self, ctx: &QuestCtx) -> bool {
        match self {
            Self::MinLevel(min) => ctx.player_level() >= *min,
            Self::MaxLevel(max) => ctx.player_level() <= *max,
            Self::Levels(min, max) => (*min..=*max).contains(&ctx.player_level()),
            Self::LevelIn(levels) => levels.contains(&ctx.player_level()),
            Self::Race(race) => ctx.player_race() == *race,
            Self::NotRace(race) => ctx.player_race() != *race,
            Self::Category(name) => ctx.is_in_category(name),
            Self::NotCategory(name) => !ctx.is_in_category(name),
            Self::MainClass => !ctx.is_subclass_active(),
            Self::Subclass => ctx.is_subclass_active(),
            Self::Class(class) => ctx.player_class_id() == *class,
            Self::Mage => ctx.is_mage_class(),
            Self::Finished(quest) => ctx.other_quest_completed(quest),
            Self::NotFinished(quest) => !ctx.other_quest_completed(quest),
            Self::Begun(quest) => ctx.other_quest_cond(quest) != 0,
            Self::NotTaken(quest) => !ctx.has_other_quest_state(quest),
            Self::Holds(item, count) => ctx.quest_items_count(*item) >= *count,
            Self::FactionLevel(faction, level) => ctx.faction_level(*faction) >= *level,
        }
    }
}

/// What an NPC ([`ANY`] for all of the quest's) answers in one state. The first
/// row that fits answers; with none, the no-quest page does.
pub type TalkPage = (i32, When, &'static str);

pub const ANY: i32 = 0;

pub type TalkSteps = (&'static str, &'static [Step]);

pub enum When {
    Created,
    At(i32),
    /// Started, at a `cond` in this range, both ends included.
    Between(i32, i32),
    /// Started, at any `cond` no earlier row took.
    Started,
    Holding(i32, i64),
    HoldingAt(i32, i32, i64),
    Meets(fn(&QuestCtx) -> bool),
    MeetsAt(i32, fn(&QuestCtx) -> bool),
    Completed,
    /// Finished, until the daily reset. A quest with this row is a daily one:
    /// after the reset the NPC offers it anew.
    DoneToday,
}

impl When {
    fn is_now(&self, ctx: &QuestCtx) -> bool {
        match *self {
            Self::Created => ctx.is_created(),
            Self::At(cond) => ctx.is_started() && ctx.is_cond(cond),
            Self::Between(from, to) => ctx.is_started() && (from..=to).contains(&ctx.cond()),
            Self::Started => ctx.is_started(),
            Self::Holding(item, count) => ctx.is_started() && ctx.quest_items_count(item) >= count,
            Self::HoldingAt(cond, item, count) => {
                Self::At(cond).is_now(ctx) && ctx.quest_items_count(item) >= count
            }
            Self::Meets(test) => ctx.is_started() && test(ctx),
            Self::MeetsAt(cond, test) => Self::At(cond).is_now(ctx) && test(ctx),
            Self::Completed => ctx.is_completed(),
            Self::DoneToday => false,
        }
    }
}

/// The quest log points at the next NPC only once the step has changed.
pub const POINT_THE_ARROW: &[Step] = &[Step::SetCondQuietly(2), Step::SetCondQuietly(1)];

pub const QUEST_ACCEPT: &[Button] = &[("quest_accept", Press::AcceptOnce(&[]))];

pub type Button = (&'static str, Press);

pub enum Press {
    Show,
    ShowOther(&'static str),
    Accept,
    AcceptAs(&'static str),
    /// The steps follow the start, so they run once.
    AcceptWith(&'static [Step]),
    /// Pressed again, the page shows only with this item still in the bag.
    AcceptHolding(i32),
    /// Like `AcceptWith`, but a quest already started gets no page.
    AcceptOnce(&'static [Step]),
    /// The steps, at this `cond` only; otherwise no answer.
    Do(i32, &'static [Step]),
    DoWhen(When, &'static [Step]),
    /// The steps at this `cond`, and the page at any.
    ShowAndDo(i32, &'static [Step]),
}

pub enum Step {
    Give(i32, i64),
    /// With the server's reward rates.
    GiveRated(i32, i64),
    /// With the server's reward rates.
    Adena(i64),
    /// Without reward rates.
    AdenaExact(i64),
    /// A count of -1 takes them all.
    Take(i32, i64),
    ExpSp(i64, i64),
    /// (level, exp, sp): only for a player of at least `level`.
    ExpSpFrom(i32, i64, i64),
    StoryReward,
    FactionPoints(Faction, i32),
    /// Below this level the player is told so, and the steps stop here.
    NeedLevel(i32),
    SetCond(i32),
    SetCondQuietly(i32),
    /// All of the first item for the second, at so many to one.
    Exchange(i32, i32, i64),
    ItemSound,
    Run(fn(&mut QuestCtx)),
    /// When the test passes, this page answers and the steps stop here.
    ShowIf(fn(&QuestCtx) -> bool, &'static str),
    Tell(&'static str, &'static str),
    Finish,
    FinishRepeatable,
    FinishDaily,
}

impl QuestCtx<'_> {
    pub fn page(&self, name: &str) -> String {
        match name {
            NO_QUEST => self.no_quest_html(),
            ALREADY_COMPLETED => self.already_completed_html(),
            DONE_FOR_TODAY => self.already_completed_daily_html(),
            _ => name.to_string(),
        }
    }

    pub fn refusal(&self, rules: &[StartRule]) -> Option<String> {
        let (_, page) = rules.iter().find(|(cond, _)| !cond.is_met(self))?;
        Some(self.page(page))
    }

    /// `Some` is whether it started the quest just now; `None` refuses a player
    /// who does not meet the start conditions. Put what must run once under `if
    /// ctx.accept_quest()?`.
    pub fn accept_quest(&mut self) -> Option<bool> {
        if !self.is_created() {
            return Some(false);
        }
        if self.script.clone().start_condition_html(self).is_some() {
            return None;
        }
        self.start_quest();
        Some(true)
    }

    pub fn accept_quest_holding(&mut self, item: i32) -> Option<()> {
        let answers = self.accept_quest()? || self.quest_items_count(item) > 0;
        answers.then_some(())
    }

    /// A quest finished before the last daily reset is made CREATED anew.
    pub fn waits_for_reset(&mut self) -> bool {
        if !self.is_completed() {
            return false;
        }
        if !self.is_now_available() {
            return true;
        }
        self.set_state(state::CREATED);
        false
    }

    /// Answers `page` until the daily reset. After it the quest is CREATED
    /// anew, and only a refusal is answered.
    pub fn done_today(&mut self, page: &str) -> Option<String> {
        if !self.is_completed() {
            return None;
        }
        if self.waits_for_reset() {
            return Some(self.page(page));
        }
        self.script.clone().start_condition_html(self)
    }

    pub fn talk(&mut self, pages: &[TalkPage]) -> Option<String> {
        self.talk_or(pages, |ctx| Some(ctx.no_quest_html()))
    }

    pub fn talk_and_do(&mut self, pages: &[TalkPage], steps: &[TalkSteps]) -> Option<String> {
        let page = self.talk(pages)?;
        let steps = steps.iter().find(|(shown, _)| *shown == page);
        let answer = steps.and_then(|(_, steps)| self.run(steps));
        answer.or(Some(page))
    }

    pub fn talk_or(
        &mut self,
        pages: &[TalkPage],
        other: impl FnOnce(&mut Self) -> Option<String>,
    ) -> Option<String> {
        self.ensure_qs();
        let here = |row: &&TalkPage| row.0 == ANY || row.0 == self.npc_id;
        let rows: Vec<&TalkPage> = pages.iter().filter(here).collect();
        let daily = rows.iter().find(|row| matches!(row.1, When::DoneToday));
        if let Some((_, _, page)) = daily
            && let Some(answer) = self.done_today(page)
        {
            return Some(answer);
        }
        if let Some((_, _, page)) = rows.iter().find(|row| row.1.is_now(self)) {
            return Some(self.page(page));
        }
        if self.is_started() {
            return other(self);
        }
        Some(self.no_quest_html())
    }

    /// [`Self::press`], for a dialog that only `npc` shows.
    pub fn press_at(&mut self, npc: i32, buttons: &[Button], event: &str) -> Option<String> {
        if self.npc_id != npc {
            return None;
        }
        self.press(buttons, event)
    }

    pub fn press_or_no_quest(&mut self, buttons: &[Button], event: &str) -> Option<String> {
        if !self.has_qs() {
            return Some(self.no_quest_html());
        }
        self.press(buttons, event)
    }

    #[expect(
        clippy::match_same_arms,
        reason = "one row per kind of button, in the order of `Press`"
    )]
    pub fn press(&mut self, buttons: &[Button], event: &str) -> Option<String> {
        if !self.has_qs() {
            return None;
        }
        let (page, press) = buttons.iter().find(|button| button.0 == event)?;
        let steps: &[Step] = match *press {
            Press::Show => &[],
            Press::ShowOther(other) => return Some(other.to_string()),
            Press::Accept => {
                self.accept_quest()?;
                &[]
            }
            Press::AcceptAs(other) => {
                self.accept_quest()?;
                return Some(other.to_string());
            }
            Press::AcceptHolding(item) => {
                self.accept_quest_holding(item)?;
                &[]
            }
            Press::AcceptWith(steps) if self.accept_quest()? => steps,
            Press::AcceptWith(_) => &[],
            Press::AcceptOnce(steps) if self.accept_quest()? => steps,
            Press::Do(cond, steps) | Press::ShowAndDo(cond, steps)
                if self.is_started() && self.is_cond(cond) =>
            {
                steps
            }
            Press::DoWhen(ref when, steps) if when.is_now(self) => steps,
            Press::ShowAndDo(..) => &[],
            Press::AcceptOnce(_) | Press::Do(..) | Press::DoWhen(..) => return None,
        };
        self.run(steps).or_else(|| Some(page.to_string()))
    }

    /// Returns the page of the step that stopped the run.
    pub fn run(&mut self, steps: &[Step]) -> Option<String> {
        for step in steps {
            match *step {
                Step::Give(item, count) => self.give_items(item, count),
                Step::GiveRated(item, count) => self.reward_items(item, count),
                Step::Adena(count) => self.give_adena(count, true),
                Step::AdenaExact(count) => self.give_adena(count, false),
                Step::Take(item, count) => {
                    self.take_items(item, count);
                }
                Step::ExpSp(exp, sp) => self.add_exp_and_sp(exp, sp),
                Step::ExpSpFrom(level, exp, sp) => {
                    if self.player_level() >= level {
                        self.add_exp_and_sp(exp, sp);
                    }
                }
                Step::StoryReward => self.give_story_quest_reward(),
                Step::FactionPoints(faction, points) => self.add_faction_points(faction, points),
                Step::NeedLevel(level) => {
                    if self.player_level() < level {
                        return Some(self.no_quest_level_reward_html());
                    }
                }
                Step::SetCond(cond) => self.set_cond(cond, true),
                Step::SetCondQuietly(cond) => self.set_cond(cond, false),
                Step::Exchange(item, prize, cost) => {
                    let count = self.quest_items_count(item);
                    self.take_items(item, count);
                    self.give_items(prize, count / cost);
                }
                Step::ItemSound => self.play_sound(quest_sounds::ITEMGET),
                Step::Run(step) => step(self),
                Step::ShowIf(test, page) => {
                    if test(self) {
                        return Some(page.to_string());
                    }
                }
                Step::Tell(quest, event) => self.forward_script_event(quest, event),
                Step::Finish => self.exit_quest(false, true),
                Step::FinishRepeatable => self.exit_quest(true, true),
                Step::FinishDaily => self.exit_quest_type(QuestType::Daily, true),
            }
        }
        None
    }
}

//! What most quests only fill in: who may take the quest (Java's `addCond…`
//! calls), what its NPCs say at each step, and what the buttons on their pages
//! do. A quest lists these as rows; one with more to it overrides the hook and
//! passes the rest on to [`QuestCtx::talk`] or [`QuestCtx::press`].

use super::{QuestCtx, QuestType};
use data::enums::Faction;
use data::model::quest::state;
use network::server_packets::quest_sounds;
use std::ops::RangeInclusive;

/// The server's own pages (`data/html/`), for a row that answers with one:
/// `Quest.getNoQuestMsg`, `getAlreadyCompletedMsg`, and the latter for a daily
/// quest.
pub const NO_QUEST: &str = "noquest.htm";
pub const ALREADY_COMPLETED: &str = "alreadyCompleted.html";
pub const DONE_FOR_TODAY: &str = "alreadyCompletedDaily.html";

/// A condition on taking the quest, and the page that refuses it. The first
/// one not met answers; an empty page refuses without a word.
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
    /// `PlayerClass` id.
    Class(i32),
    /// `isMageClass()`.
    Mage,
    /// Another quest is done.
    Finished(&'static str),
    NotFinished(&'static str),
    /// Another quest is under way: its `cond` is not 0.
    Begun(&'static str),
    /// Another quest was never spoken of.
    NotTaken(&'static str),
    /// At least so many of an item in the bag.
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

/// What an NPC ([`ANY`] for all of the quest's) answers in one state of the
/// quest. The first row that fits answers; with none, the no-quest page does.
pub type TalkPage = (i32, When, &'static str);

pub const ANY: i32 = 0;

/// What else happens as a page of the talk is shown: Java's `onTalk` often
/// gives, takes or pays right there.
pub type TalkSteps = (&'static str, &'static [Step]);

pub enum When {
    Created,
    /// Started, at this `cond`.
    At(i32),
    /// Started, at one of these, both ends included.
    Between(i32, i32),
    /// Started, at any other.
    Started,
    /// Started, with at least so many of an item in the bag.
    Holding(i32, i64),
    /// [`At`](Self::At) and [`Holding`](Self::Holding).
    HoldingAt(i32, i32, i64),
    /// Started, with the quest's own test passed.
    Meets(fn(&QuestCtx) -> bool),
    /// [`At`](Self::At) and [`Meets`](Self::Meets).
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
            // Asked first, by `QuestCtx::talk`.
            Self::DoneToday => false,
        }
    }
}

/// Java's "arrow hack": the quest log points at the next npc only once the step
/// has changed.
pub const POINT_THE_ARROW: &[Step] = &[Step::SetCondQuietly(2), Step::SetCondQuietly(1)];

/// The one button of the quests accepted from the quest window; the script
/// answers with its own page.
pub const QUEST_ACCEPT: &[Button] = &[("quest_accept", Press::AcceptOnce(&[]))];

/// A button (the event it sends: mostly the page it leads to) and what
/// pressing it does. An event without a row is answered with nothing.
pub type Button = (&'static str, Press);

pub enum Press {
    /// Its page, nothing else.
    Show,
    /// Another page.
    ShowOther(&'static str),
    /// Starts the quest, see [`QuestCtx::accept_quest`].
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
    /// The steps, in this state of the quest only; otherwise no answer.
    DoWhen(When, &'static [Step]),
    /// The steps at this `cond`, and the page at any.
    ShowAndDo(i32, &'static [Step]),
}

/// One thing a button does, in the order Java does them.
pub enum Step {
    /// `giveItems`.
    Give(i32, i64),
    /// `rewardItems`: with the server's reward rates.
    GiveRated(i32, i64),
    /// `giveAdena(…, true)`: with the server's reward rates.
    Adena(i64),
    /// `giveAdena(…, false)`: exactly so much.
    AdenaExact(i64),
    /// `takeItems`; -1 takes them all.
    Take(i32, i64),
    ExpSp(i64, i64),
    /// `ExpSp` for a player of at least this level.
    ExpSpFrom(i32, i64, i64),
    StoryReward,
    FactionPoints(Faction, i32),
    /// Below this level the player is told so, and the steps stop here.
    NeedLevel(i32),
    /// `setCond(…, true)`: with the sound of a step done.
    SetCond(i32),
    /// `setCond(…, false)`.
    SetCondQuietly(i32),
    /// All of the first item for the second, at so many to one.
    Exchange(i32, i32, i64),
    /// `playSound(ITEMSOUND_QUEST_ITEMGET)`.
    ItemSound,
    /// The quest's own step.
    Run(fn(&mut QuestCtx)),
    /// With the quest's own test passed, this page answers, and the steps stop
    /// here.
    ShowIf(fn(&QuestCtx) -> bool, &'static str),
    /// Tells another quest's script of an event.
    Tell(&'static str, &'static str),
    /// `exitQuest(false, true)`: done for good.
    Finish,
    /// `exitQuest(true, true)`: can be taken again.
    FinishRepeatable,
    /// `exitQuest(QuestType.DAILY, true)`: can be taken again tomorrow.
    FinishDaily,
}

impl QuestCtx<'_> {
    /// A row's page, as a hook answers it.
    pub fn page(&self, name: &str) -> String {
        match name {
            NO_QUEST => self.no_quest_html(),
            ALREADY_COMPLETED => self.already_completed_html(),
            DONE_FOR_TODAY => self.already_completed_daily_html(),
            _ => name.to_string(),
        }
    }

    /// The page of the first rule that keeps the player from the quest.
    pub fn refusal(&self, rules: &[StartRule]) -> Option<String> {
        let (_, page) = rules.iter().find(|(cond, _)| !cond.is_met(self))?;
        Some(self.page(page))
    }

    /// The accept button: whether it started the quest just now. Java's
    /// `startQuest` does nothing past CREATED and the page still shows, but
    /// the rest of Java's start runs again there (a second item, a reset
    /// step); here it goes under `if ctx.accept_quest()?` (J, fixed). `None`
    /// refuses a player who does not meet the start conditions, whom Java
    /// starts too (J, fixed).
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

    /// [`accept_quest`](Self::accept_quest) in Java's case where the page, and
    /// a start, show while `item` is held: pressed again, the button starts
    /// nothing (J, fixed), and without the item it answers nothing.
    pub fn accept_quest_holding(&mut self, item: i32) -> Option<()> {
        let answers = self.accept_quest()? || self.quest_items_count(item) > 0;
        answers.then_some(())
    }

    /// Whether the quest is finished and its daily reset is still to come.
    /// Finished before the last reset, it is CREATED anew.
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

    /// A finished daily quest, spoken of again: `page` until the daily reset.
    /// After it the quest is CREATED anew, and only a refusal is answered.
    pub fn done_today(&mut self, page: &str) -> Option<String> {
        if !self.is_completed() {
            return None;
        }
        if self.waits_for_reset() {
            return Some(self.page(page));
        }
        self.script.clone().start_condition_html(self)
    }

    /// `onTalk` by the rows of `pages`.
    pub fn talk(&mut self, pages: &[TalkPage]) -> Option<String> {
        self.talk_or(pages, |ctx| Some(ctx.no_quest_html()))
    }

    /// [`talk`](Self::talk), then the steps that go with the page it answers.
    pub fn talk_and_do(&mut self, pages: &[TalkPage], steps: &[TalkSteps]) -> Option<String> {
        let page = self.talk(pages)?;
        let steps = steps.iter().find(|(shown, _)| *shown == page);
        let answer = steps.and_then(|(_, steps)| self.run(steps));
        answer.or(Some(page))
    }

    /// [`talk`](Self::talk), where `other` answers for a started quest that no
    /// row fits.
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

    /// [`press`](Self::press), with the no-quest page for a player who never
    /// spoke of the quest.
    pub fn press_or_no_quest(&mut self, buttons: &[Button], event: &str) -> Option<String> {
        if !self.has_qs() {
            return Some(self.no_quest_html());
        }
        self.press(buttons, event)
    }

    /// `onEvent` by the rows of `buttons`, for a player who spoke of the quest.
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

    /// Runs `steps`; answers the page of the one that stopped them.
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

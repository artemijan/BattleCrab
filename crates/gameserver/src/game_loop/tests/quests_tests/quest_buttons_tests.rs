//! The quests' buttons: each answers only at the NPC whose page carries it,
//! and what single buttons of the Seven Signs, Freya and level 84 lines do.

use super::*;
use crate::game_loop::testutils::story::{
    PLAYER, SPOT, beside, created, give_quest, inner, kill, npc_here, ti_world, warp_to_npc,
};
use data::model::components::social::Quests;

/// An NPC none of these quests talks through.
const BELKADHI: i32 = 30485;
const ADENA: i32 = 57;

/// Where a quest stands.
#[derive(Clone, Copy, Debug, PartialEq)]
enum At {
    Cond(i32),
    Completed,
    /// No state left: a repeatable quest paid out.
    Gone,
}

fn stands(world: &World, quest: &str) -> At {
    match quest_of(world, PLAYER, quest) {
        None => At::Gone,
        Some(qs) if qs.is_completed() => At::Completed,
        Some(qs) => At::Cond(qs.cond()),
    }
}

/// A button, pressed by hand at the NPC `wrong` and then at `own`.
struct Press {
    button: &'static str,
    wrong: i32,
    own: i32,
    /// Where it leaves the quest.
    to: At,
    /// What it gives and takes; what it takes is in the bag from the start.
    items: &'static [(i32, i64)],
}

struct Line {
    level: i32,
    quest: &'static str,
    cond: &'static str,
    memo: Option<&'static str>,
    presses: Vec<Press>,
}

/// A player of `level` on `quest` at `cond`.
fn on(level: i32, quest: &'static str, cond: &'static str) -> Line {
    Line {
        level,
        quest,
        cond,
        memo: None,
        presses: Vec::new(),
    }
}

impl Line {
    fn memo(mut self, state: &'static str) -> Self {
        self.memo = Some(state);
        self
    }

    fn press(
        mut self,
        button: &'static str,
        (wrong, own): (i32, i32),
        to: At,
        items: &'static [(i32, i64)],
    ) -> Self {
        self.presses.push(Press {
            button,
            wrong,
            own,
            to,
            items,
        });
        self
    }

    /// Every button in turn. The world, and the last button's own NPC.
    fn run(self) -> (World, i32) {
        let (mut world, _rx) = ti_world(self.level);
        give_quest(&mut world, PLAYER, self.quest, self.cond);
        if let Some(state) = self.memo {
            set_var(&mut world, self.quest, "memoState", state);
        }
        let mut oid = 990_000;
        for &(item, change) in self.presses.iter().flat_map(|p| p.items) {
            if change < 0 {
                oid += 1;
                give_item(&mut world, PLAYER, oid, item, -change);
            }
        }
        let mut own = 0;
        for press in &self.presses {
            own = press_at_both(&mut world, self.quest, press);
        }
        (world, own)
    }
}

/// At the wrong NPC nothing moves, nothing is paid or taken, nobody comes
/// and the NPC is not claimed; at its own the button works.
fn press_at_both(world: &mut World, quest: &str, press: &Press) -> i32 {
    let label = format!("{quest} {}", press.button);
    let before = stands(world, quest);
    let had: Vec<i64> = press
        .items
        .iter()
        .map(|&(item, _)| item_count(world, PLAYER, item))
        .collect();
    let wrong = npc_here(world, press.wrong);
    let npcs = npc_oids_where(world, |_| true);
    event(world, wrong, quest, press.button);
    let place = press.wrong;
    assert_eq!(stands(world, quest), before, "{label} at {place}");
    for (&(item, _), &had) in press.items.iter().zip(&had) {
        let has = item_count(world, PLAYER, item);
        assert_eq!(has, had, "{label} at {place}: item {item}");
    }
    let now = npc_oids_where(world, |_| true);
    assert_eq!(now, npcs, "{label} at {place}: the NPCs around");
    let claimed = world.comp::<data::model::npc::Npc>(wrong).script_value;
    assert_eq!(claimed, 0, "{label}: {place} claimed");

    let own = npc_here(world, press.own);
    world.force_rolls([0]); // 278's and 464's draw
    event(world, own, quest, press.button);
    world.clear_forced_rolls();
    let place = press.own;
    assert_eq!(stands(world, quest), press.to, "{label} at {place}");
    for (&(item, change), &had) in press.items.iter().zip(&had) {
        let has = item_count(world, PLAYER, item);
        assert_eq!(has, had + change, "{label} at {place}: item {item}");
    }
    own
}

/// Sets `var` of the player's `quest` (made by `give_quest`).
fn set_var(world: &mut World, quest: &str, var: &str, value: &str) {
    let quests = world.comp_mut::<Quests>(PLAYER);
    let qs = quests.0.get_mut(quest).unwrap();
    qs.vars.insert(var.into(), value.into());
}

const Q194: &str = "Q00194_SevenSignsMammonsContract";
const Q198: &str = "Q00198_SevenSignsEmbryo";
const Q10292: &str = "Q10292_SevenSignsGirlOfDoubt";
const Q10293: &str = "Q10293_SevenSignsForbiddenBookOfTheElmoreAdenKingdom";
const Q10294: &str = "Q10294_SevenSignsToTheMonasteryOfSilence";
const Q10296: &str = "Q10296_SevenSignsOneWhoSeeksThePowerOfTheSeal";
const HARDIN: i32 = 30832;
const WOOD: i32 = 32593;
const FRANZ: i32 = 32597;
const SOPHIA: i32 = 32861;
const ELCADIA: i32 = 32784;
const ERIS: i32 = 32792;
const SOLINA: i32 = 32793;

/// The Seven Signs: Java takes a button at any NPC; the port only at the NPC
/// whose page carries it (J, fixed).
#[test]
fn seven_signs_buttons_answer_only_at_their_npc() {
    use At::{Completed, Cond};
    let lines = [
        // Colin takes Athebaldt's Introduction and casts a disguise.
        on(80, Q194, "3").press("32571-05.html", (30760, 32571), Cond(4), &[(13818, -1)]),
        // Franz takes the Sculpture of Doubt.
        on(80, Q198, "2").press("32597-11.html", (WOOD, FRANZ), Cond(3), &[(14355, -1)]),
        on(81, Q10292, "1").press("32597-07.html", (HARDIN, FRANZ), Cond(2), &[]),
        on(81, Q10292, "2").press("32784-03.html", (HARDIN, ELCADIA), Cond(3), &[]),
        // Elcadia takes the ten marks.
        on(81, Q10292, "4").press("32784-08.html", (HARDIN, ELCADIA), Cond(5), &[(17226, -10)]),
        on(81, Q10292, "6").press("32784-14.html", (HARDIN, ELCADIA), Cond(7), &[]),
        on(81, Q10292, "7").press("30832-02.html", (WOOD, HARDIN), Cond(8), &[]),
        on(81, Q10293, "1").press("32861-04.html", (HARDIN, SOPHIA), Cond(2), &[]),
        on(81, Q10293, "3").press("32861-08.html", (HARDIN, SOPHIA), Cond(4), &[]),
        on(81, Q10293, "4").press("32785-07.html", (HARDIN, 32785), Cond(5), &[]),
        on(81, Q10293, "5").press("32861-11.html", (HARDIN, SOPHIA), Cond(6), &[]),
        // Solina's biography comes only from the first pile of books.
        on(81, Q10293, "6").press("32809-02.html", (SOPHIA, 32809), Cond(7), &[(17213, 1)]),
        on(81, Q10294, "1").press("32792-03.html", (HARDIN, ERIS), Cond(2), &[]),
        on(81, Q10296, "3").press("32784-03.html", (HARDIN, ELCADIA), Cond(4), &[]),
        on(81, Q10296, "4").press("30832-03.html", (WOOD, HARDIN), Cond(5), &[]),
        // Franz pays with a certificate.
        on(81, Q10296, "5").press("32597-03.html", (WOOD, FRANZ), Completed, &[(17265, 1)]),
    ];
    for line in lines {
        line.run();
    }
}

/// The rest of the single buttons, as above.
#[test]
fn buttons_answer_only_at_their_npc() {
    use At::{Completed, Cond, Gone};
    const MAGIC_OWL: i32 = 33991;
    let lines = [
        on(60, "Q00115_TheOtherSideOfTruth", "4").press(
            "32020-15.html",
            (32018, RAFFORTY),
            Cond(5),
            &[],
        ),
        on(40, Q134, "1").press("30067-06.html", (31418, 30067), Cond(2), &[]),
        // Luka's reward.
        on(45, "Q00186_ContractExecution", "2").memo("3").press(
            "31437-06.html",
            (30673, 31437),
            Completed,
            &[(ADENA, 105_083)],
        ),
        on(85, "Q00237_WindsOfChange", "1").press("30969-05.html", (BELKADHI, 30969), Cond(2), &[]),
        on(85, "Q00238_SuccessFailureOfBusiness", "2").press(
            "32641-06.html",
            (BELKADHI, 32641),
            Cond(3),
            &[(14867, -10)],
        ),
        on(85, "Q00239_WontYouJoinUs", "2").press(
            "32643-07.html",
            (BELKADHI, 32643),
            Cond(3),
            &[(14869, -10)],
        ),
        on(85, "Q00254_LegendaryTales", "2").press(
            "13457",
            (BELKADHI, 30754),
            Completed,
            &[(17249, -7), (13457, 1)],
        ),
        on(85, "Q00278_HomeSecurity", "2").press(
            "31537-07.html",
            (BELKADHI, 31537),
            Gone,
            &[(15531, -300)],
        ),
        on(85, "Q00464_Oath", "1").press(
            "32596-04.html",
            (BELKADHI, 32596),
            Cond(2),
            &[(15538, -1)],
        ),
        // Rafforty buys the crystals; the ice shelf does not.
        on(60, "Q00648_AnIceMerchantsDream", "2").press(
            "REWARD",
            (32023, RAFFORTY),
            Cond(2),
            &[(8077, -2), (ADENA, 600)],
        ),
        on(42, "Q00744_TheAlligatorHunterReturns", "3").press(
            "head_blacksmith_flutter_q0744_03.htm",
            (33860, 30677),
            Gone,
            &[],
        ),
        // Jeronin's reward.
        on(83, "Q10418_TheImmortalPirateKing", "2").press(
            "30121-07.html",
            (HARDIN, 30121),
            Completed,
            &[(ADENA, 359_064)],
        ),
        on(45, "Q10772_ReportsFromCrumaTowerPart1", "1").press(
            "despawn_owl",
            (30484, MAGIC_OWL),
            Cond(2),
            &[],
        ),
        on(46, "Q10777_ReportsFromCrumaTowerPart2", "1").press(
            "despawn",
            (BELKADHI, MAGIC_OWL),
            Cond(2),
            &[],
        ),
    ];
    for line in lines {
        line.run();
    }
}

/// 10776: the destroyed device's button, as above; the device is claimed for
/// the player who wakes Narsides.
#[test]
fn narsides_wakes_only_at_the_device() {
    let (world, device) = on(46, "Q10776_TheWrathOfTheGiants", "1")
        .press("spawn_narsides", (BELKADHI, 32366), At::Cond(2), &[])
        .run();
    let claimed = world.comp::<data::model::npc::Npc>(device).script_value;
    assert_eq!(claimed, PLAYER);
}

const RAFFORTY: i32 = 32020;
const JINIA: i32 = 32760;
const KEGOR: i32 = 32761;
const SIRRA: i32 = 32762;
const Q10284: &str = "Q10284_AcquisitionOfDivineSword";
const Q10285: &str = "Q10285_MeetingSirra";

/// 10285–10288, step by step: Jinia's call for Sirra at Rafforty brings no
/// Sirra into the open world, Sirra's cores come from Sirra alone, and
/// Greymore's pay from Greymore.
#[test]
fn the_steps_of_freyas_line_move_only_at_their_npc() {
    use At::{Completed, Cond};
    let (mut world, _) = on(82, Q10285, "2")
        .memo("1")
        .press("32760-02.html", (RAFFORTY, JINIA), Cond(3), &[])
        .press("32761-02.html", (JINIA, KEGOR), Cond(4), &[])
        .press("32760-06.html", (RAFFORTY, JINIA), Cond(5), &[])
        .run();
    assert_eq!(npcs_of(&mut world, SIRRA).len(), 1, "Sirra is called");

    on(82, "Q10286_ReunionWithSirra", "2")
        .memo("1")
        .press("32760-05.html", (RAFFORTY, JINIA), Cond(3), &[])
        .press("32762-04.html", (JINIA, SIRRA), Cond(4), &[(15470, 5)])
        .press("32760-07.html", (SIRRA, JINIA), Cond(5), &[])
        .run();
    on(82, "Q10287_StoryOfThoseLeft", "2")
        .memo("1")
        .press("32760-03.html", (KEGOR, JINIA), Cond(3), &[])
        .press("32761-03.html", (JINIA, KEGOR), Cond(4), &[])
        .run();
    // The letter is Greymore's to take.
    on(82, "Q10288_SecretMission", "1")
        .press("32780-03.html", (31350, 32780), Cond(2), &[])
        .press(
            "32757-03.html",
            (32780, 32757),
            Completed,
            &[(15529, -1), (ADENA, 106_583)],
        )
        .run();
}

// The Seven Signs.

const Q192: &str = "Q00192_SevenSignsSeriesOfDoubt";
const Q193: &str = "Q00193_SevenSignsDyingMessage";
const Q197: &str = "Q00197_SevenSignsTheSacredBookOfSeal";
const Q10295: &str = "Q10295_SevenSignsSolinasTomb";

/// 192: under level 79 the Unidentified Body (a start NPC) answers its own
/// requirement page, not Croop's "Off with ye"; Croop still answers his.
#[test]
fn q192_body_refuses_with_its_own_page() {
    let (mut world, mut rx) = ti_world(78);
    let body = npc_here(&mut world, 32568);
    drain(&mut rx);
    talk(&mut world, body, Q192);
    let html = any_html(&mut rx);
    assert!(html.contains("Unidentifiable Body"), "{html}");
    assert!(!html.contains("Off with ye"), "{html}");

    let croop = npc_here(&mut world, 30676);
    talk(&mut world, croop, Q192);
    assert!(any_html(&mut rx).contains("Off with ye"));
}

/// 193: Cain's fight puts Java's 999 hate on the player, once (the port
/// added 999 and then `addAttackPlayerDesire`'s 999 on top).
#[test]
fn q193_evil_thoughts_hate_the_player_999() {
    let (mut world, _rx) = ti_world(80);
    give_quest(&mut world, PLAYER, Q193, "4");
    let cain = npc_here(&mut world, 32569);
    world.force_rolls([0]); // the first heal in 30 s
    event(&mut world, cain, Q193, "fight");
    let monsters = living(&world, 27343);
    assert_eq!(monsters.len(), 1, "one Shilen's Evil Thoughts");
    assert_eq!(hate_on(&world, monsters[0], PLAYER), 999.0);
}

/// 197: Lawrence's fight button shows his cry (`32595-04.html`, which
/// Java forgot to return) and calls one monster with 999 hate; pressed
/// again while it lives, it shows his busy page and calls no second one.
#[test]
fn q197_lawrence_fight_shows_his_page() {
    let (mut world, mut rx) = ti_world(80);
    give_quest(&mut world, PLAYER, Q197, "3");
    let lawrence = npc_here(&mut world, 32595);
    drain(&mut rx);
    event(&mut world, lawrence, Q197, "32595-04.html");
    let html = any_html(&mut rx);
    assert!(html.contains("The Book of Seals?! A myth!"), "{html}");
    let monsters = living(&world, 27396);
    assert_eq!(monsters.len(), 1, "one Shilen's Evil Thoughts");
    assert_eq!(hate_on(&world, monsters[0], PLAYER), 999.0);

    event(&mut world, lawrence, Q197, "32595-04.html");
    let html = any_html(&mut rx);
    assert!(html.contains("otherwise engaged"), "{html}");
    assert_eq!(living(&world, 27396).len(), 1, "no second monster");
}

/// The player in a monastery of their own (Odd Globe), on 10295 at `cond`.
fn in_monastery(cond: &str) -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, rx) = ti_world(81);
    give_quest(&mut world, PLAYER, Q10295, cond);
    let globe = beside(&mut world, 32815);
    talk(&mut world, globe, "SSQMonasteryOfSilence");
    (world, rx)
}

/// 10295: an altar's relic comes with Java's item sound and its page; a
/// second press gives nothing and says nothing.
#[test]
fn q10295_altar_relic_comes_once_with_its_sound() {
    const STAFF_RELIC: i32 = 17231;
    let (mut world, mut rx) = in_monastery("1");
    let altar = inner(&world, 32857)[0];
    warp_to_npc(&mut world, altar);
    drain(&mut rx);
    event(&mut world, altar, Q10295, "32857-02.html");
    let out = drain(&mut rx);
    assert_eq!(item_count(&world, PLAYER, STAFF_RELIC), 1);
    assert!(
        sound_names(&out)
            .iter()
            .any(|s| s == "ItemSound.quest_itemget")
    );
    assert!(out.iter().any(|p| decode_any_html(p).is_some()), "the page");

    event(&mut world, altar, Q10295, "32857-02.html");
    let out = drain(&mut rx);
    assert_eq!(item_count(&world, PLAYER, STAFF_RELIC), 1);
    assert!(sound_names(&out).is_empty(), "no sound");
    assert!(!out.iter().any(|p| decode_any_html(p).is_some()), "no page");
}

/// 10295: Solina's two step buttons, sent by hand at Eris, do nothing; at
/// Solina they move the quest.
#[test]
fn q10295_solinas_buttons_only_at_solina() {
    let (mut world, _rx) = in_monastery("1");
    set_var(&mut world, Q10295, "progress", "3");
    let eris = inner(&world, ERIS)[0];
    let solina = inner(&world, SOLINA)[0];
    for (button, from) in [("32793-04.html", 1), ("32793-08.html", 2)] {
        warp_to_npc(&mut world, eris);
        event(&mut world, eris, Q10295, button);
        assert_eq!(
            quest_cond(&world, PLAYER, Q10295),
            Some(from),
            "{button} at Eris"
        );
        warp_to_npc(&mut world, solina);
        event(&mut world, solina, Q10295, button);
        assert_eq!(
            quest_cond(&world, PLAYER, Q10295),
            Some(from + 1),
            "{button} at Solina"
        );
    }
}

// Rafforty's line to Freya.

/// 10284: Jinia's story and farewell buttons, sent by hand at Rafforty, do
/// nothing; at Jinia they tell the story and end the hideout step.
#[test]
fn q10284_jinias_buttons_only_at_jinia() {
    let (mut world, _rx) = ti_world(82);
    give_quest(&mut world, PLAYER, Q10284, "2");
    set_var(&mut world, Q10284, "memoState", "1");
    set_var(&mut world, Q10284, "ex2", "1");
    set_var(&mut world, Q10284, "ex3", "1");
    let rafforty = npc_here(&mut world, RAFFORTY);
    let jinia = npc_here(&mut world, JINIA);

    event(&mut world, rafforty, Q10284, "32760-02c.html");
    assert_eq!(quest_var_int(&world, PLAYER, Q10284, "ex1"), 0, "not told");
    event(&mut world, jinia, Q10284, "32760-02c.html");
    assert_eq!(quest_var_int(&world, PLAYER, Q10284, "ex1"), 1);

    event(&mut world, rafforty, Q10284, "32760-07.html");
    assert_eq!(quest_cond(&world, PLAYER, Q10284), Some(2));
    event(&mut world, jinia, Q10284, "32760-07.html");
    assert_eq!(quest_cond(&world, PLAYER, Q10284), Some(3));
}

/// 10285: "Leave the Hall" shows Jinia's farewell page, at Jinia only.
#[test]
fn q10285_leave_the_hall_shows_the_farewell() {
    let (mut world, mut rx) = ti_world(82);
    give_quest(&mut world, PLAYER, Q10285, "7");
    set_var(&mut world, Q10285, "memoState", "2");
    let rafforty = npc_here(&mut world, RAFFORTY);
    let jinia = npc_here(&mut world, JINIA);
    drain(&mut rx);
    event(&mut world, rafforty, Q10285, "32760-14.html");
    assert_eq!(any_html(&mut rx), "", "not at Rafforty");
    event(&mut world, jinia, Q10285, "32760-14.html");
    assert!(any_html(&mut rx).contains("Good luck to you!"));
}

// The rest.

const Q452: &str = "Q00452_FindingtheLostSoldiers";
const Q457: &str = "Q00457_LostAndFound";
const Q663: &str = "Q00663_SeductiveWhispers";
const Q134: &str = "Q00134_TempleMissionary";
const Q139: &str = "Q00139_ShadowFoxPart1";

/// 240 and 455: the start button, sent by hand at another NPC, does not
/// start the quest; at the quest's NPC it does.
#[test]
fn start_buttons_answer_only_at_their_npc() {
    // (quest, the button, its NPC)
    let starts = [
        ("Q00240_ImTheOnlyOneYouCanTrust", "32640-3.htm", 32640),
        ("Q00455_WingsOfSand", "32864-05.htm", 32864),
    ];
    for (quest, button, npc_id) in starts {
        let (mut world, _rx) = ti_world(85);
        created(&mut world, quest);
        let stranger = npc_here(&mut world, BELKADHI);
        event(&mut world, stranger, quest, button);
        assert!(
            !quest_started(&world, PLAYER, quest),
            "{quest}: not at another NPC"
        );
        let own = npc_here(&mut world, npc_id);
        event(&mut world, own, quest, button);
        assert_eq!(
            quest_cond(&world, PLAYER, quest),
            Some(1),
            "{quest}: at its NPC"
        );
    }
}

/// 452: the corpse search, sent by hand at another NPC, neither searches
/// nor deletes that NPC; at a corpse it does both.
#[test]
fn q452_search_only_at_a_corpse() {
    let (mut world, _rx) = ti_world(85);
    give_quest(&mut world, PLAYER, Q452, "1");
    let stranger = npc_here(&mut world, BELKADHI);
    world.force_rolls([0]);
    event(&mut world, stranger, Q452, "corpse-2.html");
    assert_eq!(world.forced_rolls_len(), 1, "no search");
    assert_eq!(npc_count(&mut world, BELKADHI), 1, "Belkadhi stays");
    assert_eq!(quest_cond(&world, PLAYER, Q452), Some(1));

    let corpse = npc_here(&mut world, 32769);
    event(&mut world, corpse, Q452, "corpse-2.html");
    assert_eq!(quest_cond(&world, PLAYER, Q452), Some(2));
    assert_eq!(item_count(&world, PLAYER, 15513), 1, "the tag");
    assert_eq!(npc_count(&mut world, 32769), 0, "the corpse is gone");
}

/// 457: Gumiel finds the exit marker by flat distance, however far above
/// him it stands, and pays.
#[test]
fn q457_gumiel_finds_the_exit_flat() {
    let (mut world, _rx) = ti_world(85);
    let gumiel = npc_here(&mut world, 32759);
    talk(&mut world, gumiel, Q457);
    event(&mut world, gumiel, Q457, "32759-06.html");
    assert_eq!(quest_cond(&world, PLAYER, Q457), Some(1));
    crate::game_loop::npc::spawn::spawn_npc_at(
        &mut world,
        32764,
        SPOT.0 + 50,
        SPOT.1,
        SPOT.2 + 1500,
        0,
    )
    .expect("spawned");
    advance_ticks(&mut world, data::model::ticks::ms_to_ticks(2_000));
    assert!(quest_completed(&world, PLAYER, Q457));
    assert_eq!(item_count(&world, PLAYER, 15716), 1, "the Packaged Book");
}

/// 134 and 141: Glyvka's and Natools's go-ahead no longer sends a quest past
/// it (141: a finished hunt) back to cond 2.
#[test]
fn a_go_ahead_does_not_take_a_quest_back() {
    for (quest, npc_id, button) in [
        (Q134, 30067, "30067-06.html"),
        ("Q00141_ShadowFoxPart3", 30894, "30894-06.html"),
    ] {
        let (mut world, _rx) = ti_world(40);
        let npc = npc_here(&mut world, npc_id);
        give_quest(&mut world, PLAYER, quest, "4");
        event(&mut world, npc, quest, button);
        assert_eq!(quest_cond(&world, PLAYER, quest), Some(4), "{quest}");
    }
}

/// 139: Mia's "talk" flag cannot be set at the hunt, so her reward button
/// stays shut until the fragments are handed in.
#[test]
fn q139_no_reward_without_the_fragments() {
    let (mut world, _rx) = ti_world(40);
    let mia = npc_here(&mut world, 30896);
    give_quest(&mut world, PLAYER, Q139, "2");
    event(&mut world, mia, Q139, "30896-11.html");
    event(&mut world, mia, Q139, "30896-19.html");
    assert_eq!(quest_cond(&world, PLAYER, Q139), Some(2), "still hunting");
    assert_eq!(item_count(&world, PLAYER, ADENA), 0, "nothing paid");
}

/// Java's `setCond(0); setCond(3, true)` in Gerkenshtein's step of 10370, his
/// report in 10372 and the Cursed Giant Akum's kill in 10709: the step flags
/// are stored (steps 1 and 3, step 2 skipped).
#[test]
fn a_step_through_cond_zero_stores_the_flags() {
    const GERKENSHTEIN: i32 = 33648;
    const AKUM: i32 = 27520;
    const Q10709: &str = "Q10709_TheStolenSeed";
    for (quest, level, page) in [
        ("Q10370_MenacingTimes", 78, Some("33648-02.html")),
        ("Q10372_PurgatoryVolvere", 78, Some("33648-07.html")),
        (Q10709, 58, None),
    ] {
        let (mut world, _rx) = ti_world(level);
        give_quest(&mut world, PLAYER, quest, "2");
        if let Some(page) = page {
            let gerkenshtein = npc_here(&mut world, GERKENSHTEIN);
            event(&mut world, gerkenshtein, quest, page);
        } else {
            kill(&mut world, AKUM);
        }
        assert_eq!(quest_cond(&world, PLAYER, quest), Some(3), "{quest}");
        assert_eq!(
            quest_var_int(&world, PLAYER, quest, "__compltdStateFlags"),
            0x8000_0005u32 as i32,
            "{quest}"
        );
        if quest == Q10709 {
            let fragments = item_count(&world, PLAYER, 39511);
            assert_eq!(fragments, 1, "10709: the normal fragment");
        }
    }
}

/// A variable of 663, `None` when unset.
fn q663_var(world: &World, name: &str) -> Option<String> {
    quest_of(world, PLAYER, Q663).and_then(|qs| qs.vars.get(name).cloned())
}

/// 663: a win's streak survives the next 50-bead deal, as in Java ("play
/// on" leads to the buy-in), so two wins in a row pay the two-win prize;
/// the port wiped the streak at every buy-in.
#[test]
fn q663_a_streak_runs_over_successive_deals() {
    let (mut world, _rx) = ti_world(50);
    world.cfg.rates.rate_quest_reward_adena = 1.0;
    let wilbert = npc_here(&mut world, 30846);
    talk(&mut world, wilbert, Q663);
    event(&mut world, wilbert, Q663, "30846-03.htm");
    give_item(&mut world, PLAYER, 990_663, 8766, 100);

    event(&mut world, wilbert, Q663, "30846-15.html");
    world.force_rolls([8]); // the moon 5: a win on the first draw
    event(&mut world, wilbert, Q663, "30846-16.html");
    assert_eq!(q663_var(&world, "winCount").as_deref(), Some("1"));
    assert!(q663_var(&world, "game").is_none(), "the deal is over");

    event(&mut world, wilbert, Q663, "30846-15.html");
    assert_eq!(item_count(&world, PLAYER, 8766), 0, "two buy-ins paid");
    assert_eq!(q663_var(&world, "winCount").as_deref(), Some("1"));
    world.force_rolls([9]); // the sun 5
    event(&mut world, wilbert, Q663, "30846-16.html");
    assert_eq!(q663_var(&world, "winCount").as_deref(), Some("2"));

    let before = item_count(&world, PLAYER, ADENA);
    event(&mut world, wilbert, Q663, "30846-20.html");
    assert_eq!(item_count(&world, PLAYER, ADENA) - before, 80_000);
    assert!(q663_var(&world, "winCount").is_none());
}

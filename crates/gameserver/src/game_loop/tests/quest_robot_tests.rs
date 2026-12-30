//! The quests of F237 walked from end to end by a robot that knows nothing of
//! them: it takes up each one with a character who may have it, clicks every
//! button the pages offer, kills what the quest hunts, and must come out with
//! the quest finished. [`STUCK`] names those it cannot finish, and why.

use super::talking_island_tests::{PLAYER, SPOT, npc_here, ti_world};
use super::*;
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::game_loop::space::position::set_position;
use data::model::components::{player::LastFolkNpc, social::Quests};
use data::model::quest::state;
use rustc_hash::FxHashSet;
use std::sync::Arc;

const BLOCK: [i32; 177] = [
    40, 128, 129, 142, 143, 144, 177, 181, 337, 453, 456, 458, 471, 472, 473, 500, 511, 512, 674,
    675, 726, 727, 737, 738, 743, 757, 758, 760, 772, 775, 776, 778, 780, 781, 783, 789, 790, 792,
    816, 817, 823, 824, 826, 827, 828, 829, 830, 831, 833, 835, 841, 842, 843, 844, 845, 846, 903,
    905, 906, 923, 924, 926, 928, 930, 931, 932, 937, 938, 10282, 10290, 10291, 10297, 10355,
    10356, 10369, 10373, 10374, 10375, 10376, 10388, 10389, 10423, 10442, 10443, 10444, 10445,
    10446, 10447, 10450, 10453, 10454, 10456, 10457, 10504, 10505, 10529, 10535, 10537, 10538,
    10539, 10540, 10552, 10553, 10554, 10555, 10556, 10557, 10559, 10568, 10569, 10597, 10598,
    10599, 10658, 10701, 10702, 10748, 10749, 10766, 10767, 10801, 10802, 10803, 10804, 10805,
    10806, 10807, 10811, 10812, 10813, 10814, 10815, 10817, 10818, 10819, 10820, 10821, 10823,
    10824, 10825, 10826, 10827, 10829, 10830, 10831, 10832, 10833, 10836, 10837, 10838, 10839,
    10840, 10841, 10843, 10844, 10845, 10846, 10848, 10849, 10851, 10852, 10853, 10854, 10856,
    10857, 10858, 10859, 10873, 10874, 10875, 10876, 10877, 10879, 10880, 10881, 10882, 10883,
];

/// What the robot cannot finish by buttons and kills alone.
const STUCK: &[(i32, &str)] = &[
    (129, "goes through its instance; has its own test"),
    (144, "goes through its instance; has its own test"),
    (500, "takes an agathion at work; has its own test"),
    (456, "takes a channel of eighteen; has its own test"),
    (511, "Java has no way to take it: fortresses"),
    (512, "the castle dungeon is not ported"),
    (726, "Java has no way to take it: fortresses"),
    (727, "takes a party through its Pailaka; has its own test"),
    (833, "begins before Deton, in the Mystic Tavern"),
    (835, "begins before Kanna, in the Mystic Tavern"),
    (10369, "takes skills at work; has its own test"),
    (10376, "goes through its instance; has its own test"),
    (
        10456,
        "waits for the second stage of the megaliths; has its own test",
    ),
    (10529, "its monsters and items are not in the datapack"),
    (10553, "goes through its instance; has its own test"),
    (10555, "goes through its instance; has its own test"),
    (10556, "goes through its instance; has its own test"),
    (10557, "goes through its instance; has its own test"),
    (10658, "the dimension of Makkum is not ported"),
];

/// Items that reach the player from outside the quest, or so many of the
/// quest's own that the hunt is nearly over.
const GIFTS: &[(i32, i32, i64)] = &[
    (500, 2132, 200),     // gemstones for the manacles
    (500, 36077, 10),     // crumbs of penitence
    (10767, 39469, 1000), // what alchemy makes
    (10767, 39474, 1000),
    (10767, 39479, 1000),
    (337, 3859, 1), // the jewels' fragments
    (337, 3860, 1),
    (337, 3861, 1),
    (938, 47551, 40),  // the catch
    (10356, 47896, 1), // a better shadow ingot
    (10766, 39461, 1), // what alchemy makes
    (10766, 39466, 1),
    (40, 36514, 1), // an Elcyum crystal
    (903, 3865, 1), // a portal stone
    (906, 7267, 1), // a floating stone
    (10290, 3865, 1),
    (10291, 7267, 1),
    (10504, 3865, 1),
    (10505, 7267, 1),
    (10355, 46395, 5),   // shadow ingots
    (10356, 46317, 1),   // a shadow weapon
    (10356, 47899, 1),   // a shadow crystal
    (10373, 46787, 30),  // remnants of the rift
    (10568, 48166, 3),   // a hunter's stone in pieces
    (10658, 47511, 100), // dimensional traces
    (10811, 45623, 1),   // the four certificates
    (10811, 45624, 1),
    (10811, 45625, 1),
    (10811, 45626, 1),
    (10812, 45627, 1), // Lionel's first list
    (10812, 45871, 7_900),
    (10814, 6844, 1), // five hair accessories
    (10814, 8184, 1),
    (10814, 7696, 1),
    (10814, 8185, 1),
    (10814, 6846, 1),
    (10817, 45628, 1), // the four certificates
    (10817, 45629, 1),
    (10817, 45630, 1),
    (10817, 45631, 1),
    (10820, 45640, 1), // the pendant
    (10821, 33804, 45_000),
    (10823, 46056, 1), // the four certificates
    (10823, 46057, 1),
    (10823, 45635, 1),
    (10823, 45636, 1),
    (10824, 46058, 3), // marks of advance
    (10831, 45840, 1), // a mark of trust
    (10836, 46134, 1), // the four reports
    (10836, 46135, 1),
    (10836, 46136, 1),
    (10836, 46137, 1),
    (10837, 46132, 1), // the Blackbird seal
    (10838, 46132, 1),
    (10839, 46132, 1),
    (10840, 46132, 1),
    (10849, 47189, 1_400),
    (10873, 47830, 1), // the four certificates
    (10873, 47831, 1),
    (10873, 47832, 1),
    (10873, 47833, 1),
    (10874, 47829, 1), // Lionel's fourth list
    (10874, 47839, 9_900),
    (10876, 47829, 1),
    (10876, 47887, 50),
    (10876, 19440, 80),
    (10877, 47829, 1),
    (10879, 47835, 1), // the four certificates
    (10879, 47836, 1),
    (10879, 47837, 1),
    (10879, 47838, 1),
    (10880, 47834, 1), // Lionel's fifth list
    (10880, 47843, 9_900),
    (10881, 47834, 1),
    (10882, 47834, 1),
    (10882, 47847, 1), // the four storybooks
    (10882, 47848, 1),
    (10882, 47849, 1),
    (10882, 47850, 1),
    (10883, 47834, 1),
];

/// Quests that ask for another to be under way, not finished.
const UNDER_WAY: [&str; 5] = [
    "Q10811_ExaltedOneWhoFacesTheLimit",
    "Q10817_ExaltedOneWhoOvercomesTheLimit",
    "Q10823_ExaltedOneWhoShattersTheLimit",
    "Q10873_ExaltedReachingAnotherLevel",
    "Q10879_ExaltedGuideToPower",
];

/// Race and class: a human of each kind, then one of every other people.
const BODIES: [(i32, i32); 14] = [
    (0, 88),
    (0, 94),
    (0, 1),
    (0, 11),
    (1, 99),
    (1, 103),
    (2, 106),
    (2, 110),
    (3, 113),
    (3, 115),
    (4, 117),
    (4, 118),
    (5, 132),
    (6, 188),
];

/// The player before `npc`, for a call into the script itself.
fn at(world: &mut World, npc: i32, script: Arc<dyn QuestScript>) -> QuestCtx<'_> {
    let npc_id = world
        .objects
        .get_component::<model::npc::Npc>(&npc)
        .map_or(0, |n| n.npc_id);
    let mut ctx = QuestCtx::outside_event(world, 1, PLAYER, script);
    ctx.npc = npc;
    ctx.npc_id = npc_id;
    ctx
}

const MATE: i32 = 7402;

struct Robot {
    world: World,
    rx: UnboundedReceiver<bytes::Bytes>,
    script: Arc<dyn QuestScript>,
    clicked: FxHashSet<(i32, String)>,
    trail: Vec<String>,
    /// The quest's finish sound was heard.
    finished: bool,
}

impl Robot {
    fn new(id: i32) -> Self {
        let (mut world, rx) = ti_world(99);
        // Quest rolls (Q10844's 50 % supply box, drop chances) decide how
        // long a walk takes; unseeded, a bad streak left the robot idle and
        // failed CI once. Seeded, every walk is the same run.
        *world.rng.borrow_mut() = rand::SeedableRng::seed_from_u64(7);
        world.cfg.character.maximum_player_level = 111;
        // The quests give their own items. The datapack's death drops, picked
        // up by the test world's auto-loot, filled the bag on long hunts (3,000
        // of Blacksmith's Soul's leaders and monsters) until every quest
        // window answered "inventory over 80 %".
        world.cfg.rates.death_drop_chance_multiplier = 0.0;
        world.cfg.rates.raid_drop_chance_multiplier = 0.0;
        world.cfg.rates.drop_chance_by_id.clear();
        // Some of its victims call others upon the robot.
        let flags = data::model::components::player::AdminFlags {
            invul: true,
            ..Default::default()
        };
        world.objects.add_components(&PLAYER, flags);
        let script = world.quests.by_id(id).expect("registered");
        Self {
            world,
            rx,
            script,
            clicked: FxHashSet::default(),
            trail: Vec::new(),
            finished: false,
        }
    }

    /// Every other quest done, but for those asked for under way; every
    /// faction won; the rest by trial.
    fn prepare(&mut self) -> bool {
        use crate::game_loop::character::faction::add_points;
        use data::enums::Faction;
        let own = self.script.name();
        let names = self.world.quests.names();
        let quests = self
            .world
            .objects
            .get_component_mut::<Quests>(&PLAYER)
            .unwrap();
        for name in names {
            // The fallen angel is asked for by one of the two, never both.
            let other = match self.script.id() {
                142 => name.starts_with("Q00143"),
                143 => name.starts_with("Q00142"),
                _ => false,
            };
            if name != own && name.starts_with('Q') && !other {
                quests.0.entry(name.to_string()).or_default().state = state::COMPLETED;
            }
        }
        for faction in [
            Faction::BlackbirdClan,
            Faction::MotherTreeGuardians,
            Faction::GiantTrackers,
            Faction::UnworldlyVisitors,
            Faction::KingdomRoyalGuards,
            Faction::FishingGuild,
            Faction::HuntersGuild,
            Faction::AdventureGuild,
        ] {
            add_points(&mut self.world, PLAYER, faction, 10_000_000);
        }
        self.world
            .objects
            .get_component_mut::<Player>(&PLAYER)
            .unwrap()
            .is_noble = true;
        for &(quest, item, count) in GIFTS {
            if quest == self.script.id() {
                give_item(&mut self.world, PLAYER, 90_000 + item, item, count);
            }
        }
        self.special();
        if self.find_body() {
            return true;
        }
        let quests = self
            .world
            .objects
            .get_component_mut::<Quests>(&PLAYER)
            .unwrap();
        for name in UNDER_WAY {
            let qs = quests.0.entry(name.to_string()).or_default();
            if name != own {
                qs.state = state::STARTED;
                qs.vars.insert("cond".into(), "2".into());
            }
        }
        self.find_body()
    }

    /// What a few quests ask of the player beyond level, people and items.
    fn special(&mut self) {
        match self.script.id() {
            // A clan of level 3 that holds the castle of the first warden.
            512 | 726 | 727 | 10748 | 10749 => {
                super::packet_gap_tests::with_clan(&mut self.world, 77, &[PLAYER]);
                let clan = self.world.clans.get_mut(&77).unwrap();
                clan.level = 3;
                clan.castle_id = self.script.start_npcs()[0] - 36402;
                self.player().clan_id = 77;
            }
            // A subclass under way, and a dual class of level 100.
            177 | 10369 | 10823 => {
                let dual = self.script.id() == 10823;
                self.player().class_index = 1;
                self.player().subclasses.push(model::SubClass {
                    class_id: 90,
                    class_index: 1,
                    level: 100,
                    exp: 0,
                    sp: 0,
                    vitality_points: 0,
                    dual,
                });
            }
            // A murderer of five.
            500 => self.player().pk_kills = 5,
            // At the head of a party.
            10290 | 10291 | 10827 => {
                let (x, y, z) = SPOT;
                let _rx = ingame_player(&mut self.world, 2, MATE, x, y, z);
                let rule = model::party::LootRule::FindersKeepers;
                make_party(&mut self.world, &[PLAYER, MATE], rule);
            }
            _ => {}
        }
    }

    fn player(&mut self) -> &mut Player {
        self.world
            .objects
            .get_component_mut::<Player>(&PLAYER)
            .unwrap()
    }

    /// Everything else a quest may wait for: matches, fish, talk on the world
    /// channel, sieges, ability points, raids, pages of the bestiary, and a
    /// lucky hand at the enchanting table.
    fn stir(&mut self) {
        use crate::game_loop::quests::*;
        let world = &mut self.world;
        crate::game_loop::skills::ability::set_ability_points_used(world, PLAYER, 16);
        notify_ability_points_changed(world, PLAYER);
        for card in 64..=73 {
            game_loop::helpers::set_player_var_int(
                world,
                PLAYER,
                &format!("MONSTER_BOOK_KILLS_{card}"),
                1,
            );
        }
        for knife in [45645, 47890] {
            world
                .objects
                .get_component_mut::<Inventory>(&PLAYER)
                .unwrap()
                .set_item_enchant_level(knife, 7);
        }
        let raid = npc_here(world, 29001);
        for _ in 0..120 {
            notify_fishing(world, PLAYER, true);
            notify_world_chat(world, PLAYER);
            notify_castle_siege_finish(world, PLAYER);
            notify_monster_kill(world, PLAYER, raid);
            if self.script.handles_olympiad_results() {
                let script = self.script.clone();
                script.on_olympiad_match_result(&mut at(world, 0, script.clone()), Some(true));
            }
            if self.script.handles_ceremony_results() {
                let script = self.script.clone();
                script.on_ceremony_match_result(&mut at(world, 0, script.clone()));
            }
        }
        game_loop::npc::death::despawn_npc_by_oid(world, raid);
        match self.script.id() {
            // The last of the errands for the Blackbirds says so.
            10836 => {
                let script = self.script.clone();
                script.on_event(&mut at(world, 0, script.clone()), "REPORT");
            }
            10817 => set_level(world, PLAYER, 100),
            10873 => set_level(world, PLAYER, 104),
            _ => {}
        }
        advance_ticks(world, 30);
    }

    /// A body and a level the quest's start condition lets in.
    fn find_body(&mut self) -> bool {
        let starts = self.script.start_npcs().to_vec();
        let own = match self.script.id() {
            177 => Some((0, 88)),
            10369 => Some((0, 88)),
            10556 => Some((0, 139)),
            10557 => Some((6, 190)),
            _ => None,
        };
        for (race, class) in own.into_iter().chain(BODIES) {
            for level in 1..=110 {
                set_level_race_class(&mut self.world, PLAYER, level, race, class);
                for &npc in &starts {
                    let oid = npc_here(&mut self.world, npc);
                    let mut ctx = at(&mut self.world, oid, self.script.clone());
                    if self.script.id() == 177 {
                        // An awakened knight, with the duelist under way.
                        let player = ctx.world.objects.get_component_mut::<Player>(&PLAYER);
                        player.unwrap().base_class_id = 148;
                    }
                    let lets = self.script.start_condition_html(&mut ctx).is_none();
                    game_loop::npc::death::despawn_npc_by_oid(&mut self.world, oid);
                    if lets {
                        let exp = self.world.data.experience.exp_for_level(level);
                        self.world
                            .objects
                            .get_component_mut::<Player>(&PLAYER)
                            .unwrap()
                            .exp = exp;
                        return true;
                    }
                }
            }
        }
        false
    }

    fn cond(&self) -> i32 {
        quest_cond(&self.world, PLAYER, self.script.name()).unwrap_or(0)
    }

    fn started(&self) -> bool {
        self.state() == Some(state::STARTED)
    }

    fn state(&self) -> Option<u8> {
        self.world
            .objects
            .get_component::<Quests>(&PLAYER)
            .and_then(|q| q.0.get(self.script.name()).map(|qs| qs.state))
    }

    fn snapshot(&self) -> String {
        let quests = self.world.objects.get_component::<Quests>(&PLAYER).unwrap();
        let mut vars: Vec<_> = quests
            .0
            .get(self.script.name())
            .map(|qs| qs.vars.clone().into_iter().collect())
            .unwrap_or_default();
        vars.sort();
        let items: Vec<_> = self
            .script
            .quest_items()
            .iter()
            .map(|&item| item_count(&self.world, PLAYER, item))
            .collect();
        format!("{:?} {vars:?} {items:?}", self.state())
    }

    /// Follow the buttons of `html`, deeper first.
    fn follow(&mut self, npc: i32, npc_id: i32, html: &str) {
        for command in html
            .split("bypass ")
            .skip(1)
            .filter_map(|rest| rest.split('"').next())
        {
            let command = command
                .trim_start_matches("-h ")
                .trim()
                .replace("&amp;", "&");
            let ours = command.contains(self.script.name()) || command.starts_with("menu_select");
            if !ours || !self.clicked.insert((npc_id, command.clone())) {
                continue;
            }
            let was_started = self.started();
            let page = self.act(npc, &command);
            self.trail.push(format!(
                "{npc_id} {command} -> {:?} {}",
                self.state(),
                self.cond()
            ));
            if was_started && !self.started() {
                return;
            }
            self.follow(npc, npc_id, &page);
        }
    }

    fn act(&mut self, npc: i32, command: &str) -> String {
        set_position(&mut self.world, PLAYER, SPOT);
        self.world
            .objects
            .remove_component::<data::model::components::space::InMovie>(&PLAYER);
        self.world.objects.add_components(&PLAYER, LastFolkNpc(npc));
        self.listen();
        handle_request_bypass_to_server(&mut self.world, 1, &bypass_body(command));
        self.listen()
            .iter()
            .find_map(|p| decode_any_html(p))
            .unwrap_or_default()
    }

    /// What came for the player, noting the sound of a finished quest.
    fn listen(&mut self) -> Vec<Vec<u8>> {
        let out = drain(&mut self.rx);
        self.finished |= sound_names(&out)
            .iter()
            .any(|name| name == server_packets::quest_sounds::FINISH);
        out
    }

    /// The quest is no longer under way: done, or only dropped. A repeatable
    /// quest is forgotten when it ends, so there the finish sound tells.
    fn outcome(&mut self) -> Result<(), String> {
        self.listen();
        if self.state() == Some(state::COMPLETED) || self.finished {
            return Ok(());
        }
        let tail = self.trail.len().saturating_sub(6);
        Err(format!("dropped, not finished; {:?}", &self.trail[tail..]))
    }

    fn talk_round(&mut self) {
        self.clicked.clear();
        let mut npcs = self.script.start_npcs().to_vec();
        npcs.extend(self.script.talk_npcs());
        npcs.extend(self.script.first_talk_npcs());
        npcs.extend(self.script.menu_select_npcs());
        let mut seen = FxHashSet::default();
        npcs.retain(|npc| seen.insert(*npc));
        let mut begun = self.started();
        for npc_id in npcs {
            if npc_id < 1000 {
                continue;
            }
            let npc = npc_here(&mut self.world, npc_id);
            let name = self.script.name();
            let mut pages = vec![self.act(npc, &format!("npc_{npc}_Script {name}"))];
            if self.script.first_talk_npcs().contains(&npc_id) {
                let mut ctx = at(&mut self.world, npc, self.script.clone());
                if let Some(page) = self.script.on_first_talk(&mut ctx) {
                    let html = if page.starts_with('<') {
                        page
                    } else {
                        ctx.get_htm(&page)
                    };
                    pages.push(html.replace("%objectId%", &npc.to_string()));
                }
            }
            for page in pages {
                self.follow(npc, npc_id, &page);
            }
            if self.script.creature_see_npcs().contains(&npc_id) {
                crate::game_loop::quests::handle_creature_see_sweep(&mut self.world);
            }
            if self.world.objects.has_component::<model::npc::Npc>(&npc) {
                game_loop::npc::death::despawn_npc_by_oid(&mut self.world, npc);
            }
            if begun && !self.started() {
                return;
            }
            begun |= self.started();
        }
    }

    fn hunt(&mut self) {
        let cond = self.cond();
        for &mob in self.script.kill_npcs().to_vec().iter() {
            if self.world.data.npc_data.get(mob).is_none() {
                continue;
            }
            let mut idle = 0;
            let mut last = self.snapshot();
            for _ in 0..1200 {
                set_position(&mut self.world, PLAYER, SPOT);
                let npc = npc_here(&mut self.world, mob);
                game_loop::npc::death::npc_do_die(&mut self.world, npc, PLAYER);
                let now = self.snapshot();
                idle = if now == last { idle + 1 } else { 0 };
                last = now;
                if self.cond() != cond || idle > 40 {
                    break;
                }
            }
            if self.cond() != cond {
                return;
            }
        }
    }

    /// Finished, or how far it came.
    fn walk(mut self) -> Result<(), String> {
        if !self.prepare() {
            return Err("nobody may take it".to_string());
        }
        let mut before = String::new();
        let mut begun = false;
        let mut idle = 0;
        for _ in 0..90 {
            self.talk_round();
            if begun && !self.started() {
                return self.outcome();
            }
            begun |= self.started();
            if self.state() == Some(state::COMPLETED) {
                return Ok(());
            }
            if begun {
                self.hunt();
                if !self.started() {
                    return self.outcome();
                }
            }
            if begun {
                self.stir();
            }
            let now = self.snapshot();
            idle = if now == before { idle + 1 } else { 0 };
            if idle > 12 {
                break;
            }
            before = now;
        }
        let tail = self.trail.len().saturating_sub(6);
        Err(format!(
            "stopped at {}; {:?}",
            self.snapshot(),
            &self.trail[tail..]
        ))
    }
}

/// How many tests the walks are dealt into, one `the_robot_walks_part_N` each.
/// A quest is a fresh dist world, about 0.4 s on CI, and each test decodes the
/// datapack once; 32 parts of five or six quests keep a part near 3 s.
const PARTS: usize = 32;

fn walk(part: usize) {
    let mut wrong = Vec::new();
    for &id in BLOCK.iter().skip(part).step_by(PARTS) {
        let stuck = STUCK.iter().find(|(quest, _)| *quest == id);
        match (Robot::new(id).walk(), stuck) {
            (Err(how), None) => wrong.push(format!("{id}: {how}")),
            (Ok(()), Some((_, why))) => wrong.push(format!("{id} finishes after all ({why})")),
            _ => {}
        }
    }
    assert!(wrong.is_empty(), "{}\n{}", wrong.len(), wrong.join("\n"));
}

#[test]
fn the_robot_walks_part_0() {
    walk(0);
}

#[test]
fn the_robot_walks_part_1() {
    walk(1);
}

#[test]
fn the_robot_walks_part_2() {
    walk(2);
}

#[test]
fn the_robot_walks_part_3() {
    walk(3);
}

#[test]
fn the_robot_walks_part_4() {
    walk(4);
}

#[test]
fn the_robot_walks_part_5() {
    walk(5);
}

#[test]
fn the_robot_walks_part_6() {
    walk(6);
}

#[test]
fn the_robot_walks_part_7() {
    walk(7);
}

#[test]
fn the_robot_walks_part_8() {
    walk(8);
}

#[test]
fn the_robot_walks_part_9() {
    walk(9);
}

#[test]
fn the_robot_walks_part_10() {
    walk(10);
}

#[test]
fn the_robot_walks_part_11() {
    walk(11);
}

#[test]
fn the_robot_walks_part_12() {
    walk(12);
}

#[test]
fn the_robot_walks_part_13() {
    walk(13);
}

#[test]
fn the_robot_walks_part_14() {
    walk(14);
}

#[test]
fn the_robot_walks_part_15() {
    walk(15);
}

#[test]
fn the_robot_walks_part_16() {
    walk(16);
}

#[test]
fn the_robot_walks_part_17() {
    walk(17);
}

#[test]
fn the_robot_walks_part_18() {
    walk(18);
}

#[test]
fn the_robot_walks_part_19() {
    walk(19);
}

#[test]
fn the_robot_walks_part_20() {
    walk(20);
}

#[test]
fn the_robot_walks_part_21() {
    walk(21);
}

#[test]
fn the_robot_walks_part_22() {
    walk(22);
}

#[test]
fn the_robot_walks_part_23() {
    walk(23);
}

#[test]
fn the_robot_walks_part_24() {
    walk(24);
}

#[test]
fn the_robot_walks_part_25() {
    walk(25);
}

#[test]
fn the_robot_walks_part_26() {
    walk(26);
}

#[test]
fn the_robot_walks_part_27() {
    walk(27);
}

#[test]
fn the_robot_walks_part_28() {
    walk(28);
}

#[test]
fn the_robot_walks_part_29() {
    walk(29);
}

#[test]
fn the_robot_walks_part_30() {
    walk(30);
}

#[test]
fn the_robot_walks_part_31() {
    walk(31);
}

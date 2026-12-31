//! Those who stand about the world with a page and a button or two — port of
//! the small scripts of `dist/game/data/scripts/ai/areas/`: the teleport
//! devices of Dragon Valley, the Keucereus base, the Atelia Fortress, the
//! Mithril Mines, the Stakato Nest and the Wall of Argos, the Dragon Vortex,
//! the separated souls, Lykus, Mumu, Leona Blackbird, Acateo, the fortune
//! teller and the scouts of the Garden of Spirits; Theorn, Rignos and Lailly;
//! Herphah, Tarti and Penny of Aden.
//!
//! F255: the Dragon Vortex never began the minute's rest it asks about, so a
//! raid a click could be called. The button on Eubina's page is Rotoeh's, and
//! showed Rotoeh's refusal.
//!
//! Round 20:
//! the Vortex's raids and the Altar's bosses appear as ones summoned; Theorn's
//! light wins on the high rolls, and only his last payment names the player.

use crate::game_loop::clans::academy::is_academy_member;
use crate::game_loop::combat::death::remove_exp_and_sp;
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::game_loop::servitor::servitors_of;
use crate::scripts::ai::areas::area_monsters::appears_summoned;
use commons::unsigned::ToUnsigned;
use data::enums::Faction;
use data::item_data::ADENA_ID;
use network::server_packets::ex_show_screen_message_npc_string;

type Place = (i32, i32, i32);

/// A script's name, its directory, its NPCs, and what they do.
#[derive(Clone, Copy)]
pub struct AreaNpc {
    name: &'static str,
    dir: &'static str,
    npcs: &'static [i32],
    /// The first page, for whoever does not leave it to the datapack's.
    first: Option<fn(&mut QuestCtx) -> String>,
    /// The page behind a bare `Script <name>` link.
    talk: fn(&mut QuestCtx) -> Option<String>,
    event: fn(&mut QuestCtx, &str) -> Option<String>,
}

fn nothing(_ctx: &mut QuestCtx) -> Option<String> {
    None
}

/// `<npc id>.html`.
fn own_page(ctx: &mut QuestCtx) -> String {
    format!("{}.html", ctx.npc_id)
}

fn page(name: &str) -> String {
    name.to_string()
}

fn go(ctx: &mut QuestCtx, (x, y, z): Place) -> Option<String> {
    ctx.teleport_to(x, y, z);
    None
}

pub const AREA_NPCS: [AreaNpc; 26] = [
    AreaNpc {
        name: "DragonVortex",
        dir: "ai/areas/DragonValley/DragonVortex",
        npcs: &[32871],
        first: Some(own_page),
        talk: nothing,
        event: dragon_vortex,
    },
    AreaNpc {
        name: "MercenaryTeleport",
        dir: "ai/areas/DragonValley/MercenaryTeleport",
        npcs: &[33973, 33971, 33970],
        first: Some(own_page),
        talk: nothing,
        event: mercenary_teleport,
    },
    AreaNpc {
        name: "SeparatedSoul",
        dir: "ai/areas/DragonValley/SeparatedSoul",
        npcs: &[32864, 32865, 32866, 32867, 32868, 32869, 32870, 32891],
        first: None,
        talk: nothing,
        event: separated_soul,
    },
    AreaNpc {
        name: "Mumu",
        dir: "ai/areas/AncientCityArcan/Mumu",
        npcs: &[32900],
        first: Some(own_page),
        talk: nothing,
        event: |ctx, event| match event {
            "32900-1.html" => Some(page(event)),
            "playMovie" => {
                ctx.play_movie(ctx.player, SI_ARKAN_ENTER);
                None
            }
            _ => None,
        },
    },
    AreaNpc {
        name: "Lykus",
        dir: "ai/areas/AncientCityArcan/Lykus",
        npcs: &[33521],
        first: Some(own_page),
        talk: nothing,
        event: lykus,
    },
    AreaNpc {
        name: "Eubina",
        dir: "ai/areas/GardenOfSpirits/Eubina",
        npcs: &[34238],
        first: Some(own_page),
        talk: nothing,
        event: |ctx, event| match event {
            "teleport" => to_the_blackbird_campsite(ctx, "34238-01.html"),
            _ => None,
        },
    },
    AreaNpc {
        name: "Rotoeh",
        dir: "ai/areas/GardenOfSpirits/Rotoeh",
        npcs: &[34239],
        first: Some(own_page),
        talk: nothing,
        event: |ctx, event| match event {
            "teleport" if ctx.npc_id == 34238 => {
                let refusal = eubina_refusal(ctx);
                to_the_blackbird_campsite(ctx, &refusal)
            }
            "teleport" => to_the_blackbird_campsite(ctx, "34239-01.html"),
            _ => None,
        },
    },
    AreaNpc {
        name: "LeonaBlackbird",
        dir: "ai/areas/HellboundIsland/LeonaBlackbird",
        npcs: &[31595],
        first: Some(own_page),
        talk: nothing,
        event: |ctx, event| match event {
            "31595.html" | "31595-01.html" | "31595-02.html" | "31595-03.html" => Some(page(event)),
            "playMovie" => {
                ctx.play_movie(ctx.player, SC_HELLBOUND);
                None
            }
            _ => None,
        },
    },
    AreaNpc {
        name: "WrapGate",
        dir: "ai/areas/Heine",
        npcs: &[33900],
        first: Some(own_page),
        talk: nothing,
        event: |ctx, event| {
            if event != "enter_hellbound" {
                return None;
            }
            if ctx.with_other_quest("Q10455_ElikiasLetter", |q| q.is_cond(1)) == Some(true) {
                ctx.play_movie(ctx.player, SC_HELLBOUND);
            }
            go(ctx, (-28_575, 255_984, -2195))
        },
    },
    AreaNpc {
        name: "Acateo",
        dir: "ai/areas/TownOfGludio/Acateo",
        npcs: &[33905],
        first: Some(|ctx| {
            let page = if is_academy_member(ctx.world, ctx.player) {
                "33905-1.html"
            } else {
                "33905.html"
            };
            page.to_string()
        }),
        talk: nothing,
        event: |ctx, event| {
            if event != "give_circlet" {
                return None;
            }
            if ctx.quest_items_count(ACADEMY_CIRCLET) > 0 {
                return Some(page("33905-3.html"));
            }
            ctx.give_items(ACADEMY_CIRCLET, 1);
            Some(page("33905-2.html"))
        },
    },
    AreaNpc {
        name: "TeleportDevice",
        dir: "ai/areas/AteliaFortress/TeleportDevice",
        npcs: &[34242],
        first: Some(own_page),
        talk: nothing,
        event: |ctx, event| {
            if ctx.faction_level(Faction::KingdomRoyalGuards) < 3 {
                return Some(page("34242-01.html"));
            }
            let to = match event {
                "teleport1" => (-46_335, 59_575, -2960),
                "teleport2" => (-42_307, 51_232, -2032),
                "teleport3" => (-44_060, 40_139, -1432),
                "teleport4" => (-57_242, 43_811, -1552),
                _ => return None,
            };
            go(ctx, to)
        },
    },
    AreaNpc {
        name: "SeedTeleportDevice",
        dir: "ai/areas/KeucereusAllianceBase/SeedTeleportDevice",
        npcs: &[15929],
        first: Some(own_page),
        talk: nothing,
        event: |ctx, event| {
            let to = match event {
                "seedOfAnnihilation" => (-175_572, 154_572, 2712),
                "seedOfDestruction" => (-247_024, 251_794, 4336),
                "seedOfInfinity" => (-213_699, 210_686, 4408),
                "seedOfHellfire" if ctx.player_level() < 95 => {
                    return Some(page("SeedOfHellfire-noLv.html"));
                }
                "seedOfHellfire" => (-147_354, 152_581, -14_048),
                _ => return None,
            };
            go(ctx, to)
        },
    },
    AreaNpc {
        name: "StakatoNestTeleporter",
        dir: "ai/areas/StakatoNest/StakatoNestTeleporter",
        npcs: &[32640],
        first: None,
        talk: |ctx| {
            let trusted = "Q00240_ImTheOnlyOneYouCanTrust";
            if ctx.with_other_quest(trusted, |q| q.is_completed()) == Some(true) {
                Some(page("32640.htm"))
            } else {
                Some(page("32640-no.htm"))
            }
        },
        event: stakato_nest,
    },
    AreaNpc {
        name: "ElmoredenServantsGhost",
        dir: "ai/areas/WallOfArgos/ElmoredenServantsGhost",
        npcs: &[31920],
        first: Some(own_page),
        talk: nothing,
        event: |ctx, event| {
            let n = event
                .strip_prefix("teleport")
                .filter(|n| matches!(*n, "1" | "2"))?;
            let carries = |item| ctx.quest_items_count(item) > 0;
            if !carries(USED_GRAVE_PASS) && !carries(ANTIQUE_BROOCH) {
                return Some(page("31920-no.html"));
            }
            let at = |axis| ctx.npc_param_int(ctx.npc, &format!("TelPos_{axis}{n}"), 0);
            let to = (at("X"), at("Y"), at("Z"));
            if to == (0, 0, 0) {
                return None;
            }
            ctx.take_items(USED_GRAVE_PASS, 1);
            go(ctx, to)
        },
    },
    AreaNpc {
        name: "MithrilMinesTeleporter",
        dir: "ai/areas/MithrilMines/MithrilMinesTeleporter",
        npcs: &[32652],
        first: Some(|ctx| {
            let near = |x, y| {
                ctx.npc_location(ctx.npc).is_some_and(|(nx, ny, ..)| {
                    f64::from(nx - x).hypot(f64::from(ny - y)) <= INTERACTION_DISTANCE
                })
            };
            let page = if near(173_147, -173_762) {
                "32652-01.htm"
            } else if near(181_941, -174_614) {
                "32652-02.htm"
            } else if near(179_560, -182_956) {
                "32652-03.htm"
            } else {
                // Java's `super.onFirstTalk`: no page at all.
                return String::new();
            };
            page.to_string()
        }),
        talk: nothing,
        event: |ctx, event| {
            let to = match event {
                "1" => (171_946, -173_352, 3440),
                "2" | "6" => (175_499, -181_586, -904),
                "3" => (173_462, -174_011, 3480),
                "4" => (179_299, -182_831, -224),
                "5" => (178_591, -184_615, -360),
                _ => return None,
            };
            go(ctx, to)
        },
    },
    AreaNpc {
        name: "FortuneTelling",
        dir: "ai/areas/WharfGludioAirships/FortuneTelling",
        npcs: &[32616],
        first: None,
        talk: |ctx| {
            if ctx.quest_items_count(ADENA_ID) < FORTUNE_COST {
                return Some(page("lowadena.htm"));
            }
            ctx.take_items(ADENA_ID, FORTUNE_COST);
            let fortune = 1_800_309 + ctx.roll(387);
            let html = ctx.get_htm("fortune.htm");
            Some(html.replace("%fortune%", &fortune.to_string()))
        },
        event: |_, _| None,
    },
    AreaNpc {
        name: "AltarOfSouls",
        dir: "ai/areas/FaeronVillage/AltarOfSouls",
        npcs: &[33920],
        first: Some(own_page),
        talk: nothing,
        event: altar_of_souls,
    },
    AreaNpc {
        name: "GiantsCave",
        dir: "ai/areas/GiantsCave",
        npcs: &[SUMADRIBA, KRENAHT, STHOR, 34223],
        first: Some(|ctx| {
            let voice = match ctx.npc_id {
                SUMADRIBA => "Npcdialog1.schmadriba_faction_1",
                KRENAHT if ctx.roll(10) < 5 => "Npcdialog1.krenat_faction_2",
                KRENAHT => "Npcdialog1.krenat_faction_1",
                STHOR if ctx.roll(10) < 4 => "Npcdialog1.stor_faction_2",
                STHOR => "Npcdialog1.stor_faction_1",
                _ => return own_page(ctx),
            };
            ctx.play_voice(voice);
            own_page(ctx)
        }),
        talk: nothing,
        event: |_, event| match event {
            "34237.html" | "34237-1.html" | "34237-2.html" | "34237-3.html" | "34237-4.html"
            | "34237-5.html" | "34237-6.html" => Some(page(event)),
            "first_area" | "second_area" | "third_area" => Some(page("34223-1.html")),
            "stronghold" => Some(page("34223-2.html")),
            "relics_rooom" => Some(page("34223-3.html")),
            _ => None,
        },
    },
    AreaNpc {
        name: "Klemis",
        dir: "ai/areas/SeedOfAnnihilation/Klemis",
        npcs: &[32734],
        first: Some(own_page),
        talk: nothing,
        event: |ctx, event| {
            if event != "portInside" {
                return None;
            }
            if ctx.player_level() < 85 {
                return Some(page("32734-01.html"));
            }
            go(ctx, (-180_218, 185_923, -10_576))
        },
    },
    AreaNpc {
        name: "Seyo",
        dir: "ai/areas/SeedOfAnnihilation/Seyo",
        npcs: &[SEYO],
        first: Some(own_page),
        talk: nothing,
        event: seyo,
    },
    AreaNpc {
        name: "Theorn",
        dir: "ai/areas/HellboundIsland/Theorn",
        npcs: &[33897],
        first: Some(|ctx| match research(ctx) {
            Some(i) => format!("33897_x{}.html", 2 << i),
            None => "33897.html".to_string(),
        }),
        talk: nothing,
        event: theorn,
    },
    AreaNpc {
        name: "Rignos",
        dir: "ai/areas/IsleOfPrayer/Rignos",
        npcs: &[32349],
        first: Some(|ctx| {
            let page = if ctx.quest_items_count(RACE_STAMP) >= 4 {
                "32349-01.html"
            } else if ctx.player_level() >= 78 && !race_goes_on(ctx) {
                "32349.html"
            } else {
                "32349-02.html"
            };
            page.to_string()
        }),
        talk: nothing,
        event: rignos,
    },
    AreaNpc {
        name: "Lailly",
        dir: "ai/areas/GainakUnderground/Lailly",
        npcs: &[34181],
        first: Some(own_page),
        talk: nothing,
        event: lailly,
    },
    AreaNpc {
        name: "Herphah",
        dir: "ai/areas/Aden/Herphah",
        npcs: &[34362],
        // Java leaves the greeting voice commented out.
        first: Some(own_page),
        talk: nothing,
        event: |_ctx, event| HERPHAH_PAGES.contains(&event).then(|| event.to_string()),
    },
    AreaNpc {
        name: "Tarti",
        dir: "ai/areas/Aden/Tarti",
        npcs: &[34360],
        first: Some(|ctx| greeting(ctx, &TARTI_VOICE)),
        talk: nothing,
        event: |_ctx, _event| None,
    },
    AreaNpc {
        name: "Penny",
        dir: "ai/areas/Aden/Penny",
        npcs: &[34413],
        first: Some(|ctx| greeting(ctx, &PENNY_VOICE)),
        talk: nothing,
        // "medal" and "grand_medal" are empty in Java ("Take medal / Give
        // rep?").
        event: |_ctx, _event| None,
    },
];

const HERPHAH_PAGES: [&str; 10] = [
    "34362-01.html",
    "34362-02.html",
    "34362-03.html",
    "34362-04.html",
    "34362-05.html",
    "34362-06.html",
    "34362-07.html",
    "34362-08.html",
    "34362-09.html",
    "34362-10.html",
];
const TARTI_VOICE: [&str; 3] = [
    "Npcdialog1.tarti_ep50_greeting_8",
    "Npcdialog1.tarti_ep50_greeting_9",
    "Npcdialog1.tarti_ep50_greeting_10",
];
const PENNY_VOICE: [&str; 3] = [
    "Npcdialog1.peny_ep50_greeting_7",
    "Npcdialog1.peny_ep50_greeting_8",
    "Npcdialog1.peny_ep50_greeting_9",
];

/// One of the three greetings (`PlaySound(3, …)`), then `<npc id>.html`.
fn greeting(ctx: &mut QuestCtx, voices: &[&str; 3]) -> String {
    let voice = *ctx.pick(voices);
    ctx.play_voice(voice);
    own_page(ctx)
}

const SUMADRIBA: i32 = 34217;
const STHOR: i32 = 34219;
const KRENAHT: i32 = 34237;
const SEYO: i32 = 32737;

const SC_HELLBOUND: i32 = 79;
const SI_ARKAN_ENTER: i32 = 104;
const ACADEMY_CIRCLET: i32 = 8181;
const USED_GRAVE_PASS: i32 = 7261;
const ANTIQUE_BROOCH: i32 = 7262;
const FORTUNE_COST: i64 = 1000;
const INTERACTION_DISTANCE: f64 = 250.0;

const LARGE_DRAGON_BONE: i32 = 17248;
const RESTS: &str = "rests";
/// Emerald Horn, Dust Rider, Bleeding Fly, Blackdagger Wing, Shadow Summoner,
/// Spike Slasher and Muscle Bomber, each below its share of a hundred.
const RAIDS: [(i32, i32); 7] = [
    (3, 25724),
    (8, 25723),
    (15, 25722),
    (25, 25721),
    (45, 25720),
    (67, 25719),
    (100, 25718),
];
const RAID_STAYS_MS: u64 = 1_800_000;
const VORTEX_RESTS_MS: u64 = 60_000;

fn dragon_vortex(ctx: &mut QuestCtx, event: &str) -> Option<String> {
    if event != "Spawn" {
        return None;
    }
    if ctx.quest_items_count(LARGE_DRAGON_BONE) == 0 {
        return Some(page("32871-noItem.html"));
    }
    if ctx.npc_var_int(RESTS) == 1 {
        return Some(page("32871-noTime.html"));
    }
    let (x, y, z, _) = ctx.npc_location(ctx.npc)?;
    ctx.take_items(LARGE_DRAGON_BONE, 1);
    ctx.set_npc_var_int(RESTS, 1);
    let roll = ctx.roll(100);
    let raid = RAIDS.iter().find(|(below, _)| roll < *below)?.1;
    let (dx, dy) = (ctx.roll(1001) - 500, ctx.roll(1001) - 500);
    if let Some(raid) = ctx.add_spawn(raid, (x + dx, y + dy, z + 20, 0), false, RAID_STAYS_MS, 0) {
        appears_summoned(ctx, raid);
    }
    ctx.add_timer(RESTS, VORTEX_RESTS_MS, ctx.npc, 0);
    None
}

fn mercenary_teleport(ctx: &mut QuestCtx, event: &str) -> Option<String> {
    let (x, y, z) = match event {
        "NorthernDragonValley" => (87_712, 106_060, -3176),
        "SouthernDragonValley" => (88_016, 118_852, -3056),
        "NorthernWhirlingVortex" => (108_064, 112_432, -3008),
        "SouthernWhirlingVortex" => (109_918, 121_266, -3720),
        "DeepInWhirlingVortex" => (119_506, 112_331, -3688),
        "EntranceToAntharasLair" => (131_116, 114_333, -3704),
        "AntharasLairBarrierBridge" => (146_129, 111_232, -3568),
        "DeepInAntharasLair" => (148_447, 110_582, -3944),
        "TownOfGiran" => (83_497, 148_015, -3400),
        "DragonValleyJunction" => (80_012, 115_911, -3672),
        "WhirlingVortexJunction" => (102_278, 113_038, -3720),
        _ => return None,
    };
    ctx.teleport_scattered(x, y, z);
    None
}

const WILL_OF_ANTHARAS: i32 = 17266;
const SEALED_BLOOD_CRYSTAL: i32 = 17267;
const ANTHARAS_BLOOD_CRYSTAL: i32 = 17268;

fn separated_soul(ctx: &mut QuestCtx, event: &str) -> Option<String> {
    let (x, y, z) = match event {
        "HuntersVillage" => (117_031, 76_769, -2696),
        "AntharasLair" => (131_116, 114_333, -3704),
        "AntharasLairDeep" => (148_447, 110_582, -3944),
        "AntharasLairMagicForceFieldBridge" => (146_129, 111_232, -3568),
        "DragonValley" => (73_122, 118_351, -3714),
        "DragonValleyCenter" => (99_218, 110_283, -3696),
        "DragonValleyNorth" => (116_992, 113_716, -3056),
        "DragonValleySouth" => (113_203, 121_063, -3712),
        "Synthesis" => {
            if ctx.quest_items_count(WILL_OF_ANTHARAS) == 0
                || ctx.quest_items_count(SEALED_BLOOD_CRYSTAL) == 0
            {
                return Some(page("no-items.htm"));
            }
            ctx.take_items(WILL_OF_ANTHARAS, 1);
            ctx.take_items(SEALED_BLOOD_CRYSTAL, 1);
            ctx.give_items(ANTHARAS_BLOOD_CRYSTAL, 1);
            return None;
        }
        _ => return None,
    };
    if ctx.player_level() < 80 {
        return Some(page("no-level.htm"));
    }
    ctx.teleport_scattered(x, y, z);
    None
}

const POLISHED_SHIELD: i32 = 17723;
const OLD_SHIELD: i32 = 17724;
const POLISHING_COST: i64 = 5000;

fn lykus(ctx: &mut QuestCtx, event: &str) -> Option<String> {
    let shields = ctx.quest_items_count(OLD_SHIELD);
    let count = match event {
        "33521-01.html" | "33521-02.html" | "33521-03.html" | "33521-04.html" | "33521-05.html"
        | "33521-07.html" | "33521-08.html" | "33521-12.html" => return Some(page(event)),
        "trade1" => 1,
        // Java: any other `trade…` polishes them all.
        _ if event.starts_with("trade") => shields,
        _ => return None,
    };
    if shields == 0 {
        return Some(page("33521-11.html"));
    }
    if ctx.quest_items_count(ADENA_ID) < POLISHING_COST * count {
        return Some(page("33521-10.html"));
    }
    ctx.take_items(ADENA_ID, POLISHING_COST * count);
    ctx.take_items(OLD_SHIELD, count);
    ctx.give_items(POLISHED_SHIELD, count);
    Some(page("33521-09.html"))
}

/// Terakan, Cassius and Ladar: one of each at a time, each for its stone.
fn altar_of_souls(ctx: &mut QuestCtx, event: &str) -> Option<String> {
    let (boss, stone, n) = match event {
        "request_boss_88" => (25944, 38572, 1),
        "request_boss_93" => (25943, 38573, 2),
        "request_boss_98" => (25942, 38574, 3),
        _ => return None,
    };
    let here = ctx.world.npcs_with_id(boss);
    if here.iter().any(|&oid| !ctx.is_oid_dead(oid)) {
        return Some(format!("33920-{}.html", n + 3));
    }
    if ctx.quest_items_count(stone) == 0 {
        return Some(format!("33920-{}.html", n + 6));
    }
    let (x, y, z, _) = ctx.npc_location(ctx.player)?;
    ctx.take_items(stone, 1);
    let place = (
        x + ctx.roll(601) - 300,
        y + ctx.roll(601) - 300,
        z + 20,
        ctx.roll(64_000),
    );
    if let Some(boss) = ctx.add_spawn(boss, place, false, 0, 0) {
        appears_summoned(ctx, boss);
    }
    Some(format!("33920-{n}.html"))
}

const STONE_FRAGMENT: i32 = 15486;
const SEYOS_LINES: [i32; 5] = [1_801_164, 1_801_166, 1_801_167, 1_801_163, 1_801_165];

/// Seyo takes a wager of one, five or twenty fragments.
fn seyo(ctx: &mut QuestCtx, event: &str) -> Option<String> {
    let (stake, poor) = match event {
        "give1" => (1, "32737-01.html"),
        "give5" => (5, "32737-02.html"),
        "give20" => (20, "32737-03.html"),
        _ => return None,
    };
    if ctx.npc_var_int(RESTS) == 1 {
        return Some(page("32737-04.html"));
    }
    if ctx.quest_items_count(STONE_FRAGMENT) < stake {
        return Some(page(poor));
    }
    ctx.set_npc_var_int(RESTS, 1);
    ctx.add_timer(RESTS, 5000, ctx.npc, 0);
    ctx.take_items(STONE_FRAGMENT, stake);
    let name = ctx.player_name();
    // What comes back, the line, and how many of the name and the number it
    // carries: Java passes no parameter to a line that has none.
    let (won, line, params) = match stake {
        1 if ctx.roll(100) == 0 => (100, 1_801_155, 1),
        1 => (0, 1_801_156, 1),
        5 => match ctx.roll(100) {
            0..=19 => (0, 1_801_159, 1),
            20..=79 => (1, 1_801_158, 0),
            _ => (10 + ctx.roll(7), 1_801_157, 2),
        },
        _ => match ctx.roll(10_000) {
            0 => (10_000, 1_801_160, 1),
            1..=9 => (1, 1_801_162, 0),
            _ => (1 + ctx.roll(100), 1_801_161, 0),
        },
    };
    if won > 0 {
        ctx.give_items(STONE_FRAGMENT, i64::from(won));
    }
    let number = won.to_string();
    let all = [name.as_str(), number.as_str()];
    ctx.npc_say_params(line, &all[..params]);
    None
}

/// Eubina's refusal, for the button on her page that is Rotoeh's. A script's
/// own page name cannot leave its folder.
fn eubina_refusal(ctx: &QuestCtx) -> String {
    let root = &ctx.world.data.root;
    crate::game_loop::helpers::read_htm_for(
        ctx.world,
        ctx.player,
        format!("{root}data/scripts/ai/areas/GardenOfSpirits/Eubina/34238-01.html"),
    )
    .unwrap_or_default()
}

fn to_the_blackbird_campsite(ctx: &mut QuestCtx, refusal: &str) -> Option<String> {
    if ctx.faction_level(Faction::UnworldlyVisitors) < 4 {
        return Some(page(refusal));
    }
    go(ctx, (-48_354, 69_435, -3081))
}

fn stakato_nest(ctx: &mut QuestCtx, event: &str) -> Option<String> {
    let (x, y, z) = match event {
        "1" => (80_456, -52_322, -5640),
        "2" => (88_718, -46_214, -4640),
        "3" => (87_464, -54_221, -5120),
        "4" => (80_848, -49_426, -5128),
        "5" => (87_682, -43_291, -4128),
        _ => return None,
    };
    let player = ctx.player;
    let party = ctx.party_members();
    for mate in ctx.visible_players(player, 1000) {
        if party.contains(&mate) {
            ctx.retarget(mate);
            ctx.teleport_scattered(x, y, z);
        }
    }
    ctx.retarget(player);
    go(ctx, (x, y, z))
}

/// Theorn's rewards, from twice the SP to thirty-two times: the buff that
/// stands for it, the spell that gives it, and what is said when it is paid.
const RESEARCH: [(i32, i32, i32); 5] = [
    (16136, 16141, 1_802_452),
    (16137, 16142, 1_802_453),
    (16138, 16143, 1_802_454),
    (16139, 16144, 1_802_455),
    (16140, 16145, 1_802_456),
];
const RESEARCH_FAIL: i32 = 16146;
const RESEARCH_SP: i64 = 500_000;
const RESEARCH_ADENA: i64 = 100_000;

/// How far the player has come with Theorn.
fn research(ctx: &QuestCtx) -> Option<usize> {
    RESEARCH
        .iter()
        .position(|r| ctx.is_affected_by_skill(ctx.player, r.0))
}

fn end_research(ctx: &mut QuestCtx) {
    for (buff, _, _) in RESEARCH {
        ctx.stop_skill_effects(ctx.player, buff);
    }
}

/// F257: any of the five rewards could be tried for at once; and whoever lost
/// had three seconds left to be paid all the same.
fn theorn(ctx: &mut QuestCtx, event: &str) -> Option<String> {
    let (what, n) = event.split_once('_')?;
    let step = n.parse::<usize>().ok()?.checked_sub(1)?;
    let &(_, success, paid) = RESEARCH.get(step)?;
    let has = research(ctx);
    if what == "stop" {
        if has != Some(step) || ctx.is_oid_dead(ctx.player) {
            return None;
        }
        ctx.add_plain_exp_and_sp(0, 1_000_000 << step);
        // Only the last line names the player; the others carry nothing.
        let name = ctx.player_name();
        let params: &[&str] = if step == RESEARCH.len() - 1 {
            &[&name]
        } else {
            &[]
        };
        let pkt = ex_show_screen_message_npc_string(paid, 2, 5000, params);
        crate::game_loop::helpers::send_to_player(ctx.world, ctx.player, pkt);
        end_research(ctx);
        return None;
    }
    if !matches!(what, "light" | "darkness") || has.map_or(0, |h| h + 1) != step {
        return None;
    }
    let player = ctx.player;
    let sp = ctx
        .world
        .objects
        .get_component::<data::model::Player>(&player)
        .map_or(0, |p| p.sp);
    if sp < RESEARCH_SP || ctx.quest_items_count(ADENA_ID) < RESEARCH_ADENA {
        return Some(page("nosp.html"));
    }
    ctx.take_items(ADENA_ID, RESEARCH_ADENA);
    remove_exp_and_sp(ctx.world, player, 0, RESEARCH_SP, false);
    // Java: `isLight ? getRandom(10) > 4 : getRandom(10) < 5`, a half either
    // way but from opposite ends of the roll.
    let roll = ctx.roll(10);
    if if what == "light" { roll > 4 } else { roll < 5 } {
        ctx.npc_trigger_cast_on_player(success, 1);
    } else {
        end_research(ctx);
        ctx.npc_trigger_cast_on_player(RESEARCH_FAIL, 1);
    }
    None
}

const RACE_STAMP: i32 = 10013;
const SECRET_KEY: i32 = 9694;
const EVENT_TIMER: (i32, i32) = (5239, 5);
const RACE_ENDS: &str = "race_ends";
/// Half an hour.
const RACE_TICKS: u64 = 18_000;

fn race_goes_on(ctx: &QuestCtx) -> bool {
    ctx.world.tick < ctx.npc_var_int(RACE_ENDS).to_u64()
}

fn rignos(ctx: &mut QuestCtx, event: &str) -> Option<String> {
    let stamps = ctx.quest_items_count(RACE_STAMP);
    match event {
        "32349-03.html" => return Some(page(event)),
        "startRace" if !race_goes_on(ctx) => {
            let ends = ctx.world.tick + RACE_TICKS;
            ctx.set_npc_var_int(RACE_ENDS, ends as i32);
            let player = ctx.player;
            let summons = servitors_of(ctx.world, player);
            for oid in [player].into_iter().chain(summons) {
                ctx.apply_skill_effects(EVENT_TIMER.0, EVENT_TIMER.1, oid, oid);
            }
            ctx.take_items(RACE_STAMP, stamps);
        }
        "exchange" if stamps >= 4 => {
            ctx.give_items(SECRET_KEY, 3);
            ctx.take_items(RACE_STAMP, stamps);
        }
        _ => {}
    }
    None
}

/// The stories of the Mystic Tavern: Tauti, Kelbim and Freya.
const STORIES: [i32; 3] = [261, 262, 263];

/// Back into the story one has left, if it still goes on.
fn lailly(ctx: &mut QuestCtx, event: &str) -> Option<String> {
    match event {
        "34181.html" => Some(page(event)),
        "okay" => {
            let story = ctx
                .world
                .instances
                .allowed_instance_of(ctx.player)
                .map(|world| ctx.instance_template(world))
                .filter(|t| STORIES.contains(t));
            match story {
                Some(template) => {
                    ctx.enter_instance(template);
                    None
                }
                None => Some(page("34181-1.html")),
            }
        }
        _ => None,
    }
}

impl QuestScript for AreaNpc {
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
        self.npcs
    }

    fn talk_npcs(&self) -> &[i32] {
        self.npcs
    }

    fn first_talk_npcs(&self) -> &[i32] {
        if self.first.is_some() { self.npcs } else { &[] }
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        (self.talk)(ctx)
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        self.first.map(|page| page(ctx))
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        (self.event)(ctx, event)
    }

    /// The Dragon Vortex, or Seyo, has rested.
    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        ctx.set_npc_var_int(event, 0);
        if ctx.npc_id == SEYO {
            let line = *ctx.pick(&SEYOS_LINES);
            ctx.npc_say(line);
        }
    }
}

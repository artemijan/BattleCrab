//! The Mystic Tavern — port of
//! `dist/game/data/scripts/instances/MysticTavern/MysticTavern.java`: a party
//! of five, seated around one of the five summoning crystals, presses it; an
//! employee walks over, says three things, and the party is inside one of the
//! stories.
//!
//! F252: the whole party went in, wherever its members had got to while the
//! employee talked, even into another story or dead; here those still in the
//! room. They also kept the buffs the story takes from whoever pressed. An
//! employee already on the way could be sent for by another party.

// The rest of Java's `instances/MysticTavern/`.
pub(in crate::scripts) mod story_of_freya;
pub(in crate::scripts) mod story_of_tauti;

use crate::game_loop::character::sit_stand;
use crate::game_loop::helpers;
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::game_loop::space::{instances, zones};
use network::server_packets::play_npc_voice;

const GLOBE: i32 = 34200;
pub const INSTANCE_TAUTI: i32 = 261;
pub const INSTANCE_FREYA: i32 = 263;
const GRAND_OPENING: &str = "Q10297_GrandOpeningComeToOurPub";
const COND_LEVEL: i32 = 99;
const COND_MEMBERS: usize = 5;
/// `PlayerConfig.ALT_PARTY_RANGE` is the room.
const SEATED_WITHIN: f64 = 500.0;

struct Employee {
    npc: i32,
    /// The zone of the crystal, and the light above it.
    zone: i32,
    light: i32,
    /// Where the story is told.
    at: (i32, i32, i32),
    heading: i32,
    /// The first of three lines, its voice, and how long the walk takes.
    line: i32,
    voice: &'static str,
    walk_ms: u64,
}

const EMPLOYEES: [Employee; 5] = [
    // Brodien
    Employee {
        npc: 34184,
        zone: 80019,
        light: 18_133_000,
        at: (-50000, -148_560, -14152),
        heading: 48440,
        line: 1_803_202,
        voice: "brodien",
        walk_ms: 16_000,
    },
    // Lupia
    Employee {
        npc: 34185,
        zone: 80020,
        light: 18_132_000,
        at: (-50161, -148_356, -14152),
        heading: 45808,
        line: 1_803_205,
        voice: "rupia",
        walk_ms: 12_000,
    },
    // Mei
    Employee {
        npc: 34186,
        zone: 80021,
        light: 18_131_000,
        at: (-50092, -148_096, -14152),
        heading: 34669,
        line: 1_803_199,
        voice: "mae",
        walk_ms: 8000,
    },
    // Lollia
    Employee {
        npc: 34182,
        zone: 80022,
        light: 18_135_000,
        at: (-49480, -148_074, -14152),
        heading: 13255,
        line: 1_803_193,
        voice: "lollia",
        walk_ms: 10_000,
    },
    // Hanna
    Employee {
        npc: 34183,
        zone: 80023,
        light: 18_134_000,
        at: (-49283, -148_179, -14152),
        heading: 26747,
        line: 1_803_196,
        voice: "hanna",
        walk_ms: 12_000,
    },
];
/// Each line's delay after the first.
const LINES_MS: [u64; 3] = [0, 7000, 15_000];

/// On an employee: the story to tell and who asked for it.
const STORY: &str = "story";
const ASKED_BY: &str = "askedBy";

pub struct MysticTavern;

/// What keeps the party from a story, or the story.
fn choose_story(ctx: &mut QuestCtx) -> Result<i32, &'static str> {
    let mut stories = vec![INSTANCE_FREYA, INSTANCE_TAUTI];
    let leader = ctx.player;
    if !helpers::is_gm(ctx.world, leader) {
        if !ctx.is_in_party() {
            return Err("34200-no-party.html");
        }
        if !ctx.leads_party() {
            return Err("34200-no-leader.html");
        }
        let members = ctx.party_members();
        if members.len() < COND_MEMBERS {
            return Err("34200-not-enough-members.html");
        }
        for member in members {
            ctx.retarget(member);
            let near = crate::game_loop::space::distance::within_3d(
                ctx.world,
                member,
                leader,
                SEATED_WITHIN,
            );
            let refusal = if !sit_stand::is_sitting(ctx.world, member) || !near {
                Some("34200-not-sitting.html")
            } else if ctx.player_level() < COND_LEVEL {
                Some("34200-no-level.html")
            } else if !ctx.other_quest_completed(GRAND_OPENING) {
                Some("34200-no-quest.html")
            } else {
                None
            };
            ctx.retarget(leader);
            if let Some(page) = refusal {
                return Err(page);
            }
            stories.retain(|&s| instances::instance_time(ctx.world, member, s).is_none());
        }
        if stories.is_empty() {
            return Err("34200-not-available.html");
        }
    }
    Ok(stories[ctx.roll(stories.len() as i32) as usize])
}

/// `start_story` of either story: the asker, then those of the party still in
/// the room.
fn begin(ctx: &mut QuestCtx, story: i32) {
    let range = ctx.world.cfg.character.alt_party_range;
    sit_stand::stand_up(ctx.world, ctx.player);
    let members = ctx.party_members();
    let here: Vec<i32> = members
        .into_iter()
        .filter(|&m| m != ctx.player && ctx.in_range_of_npc(m, range, true))
        .filter(|&m| !helpers::is_dead(ctx.world, m))
        .collect();
    let Some(world) = ctx.enter_instance(story) else {
        return;
    };
    if here.is_empty() {
        return;
    }
    for member in here {
        sit_stand::stand_up(ctx.world, member);
        instances::bring_in(ctx.world, member, world);
    }
    ctx.instance_set_reenter_time(world);
}

impl QuestScript for MysticTavern {
    fn id(&self) -> i32 {
        // A `Script`, not a quest.
        -1
    }
    fn name(&self) -> &'static str {
        "MysticTavern"
    }
    fn html_dir(&self) -> &'static str {
        "instances/MysticTavern"
    }
    fn start_npcs(&self) -> &[i32] {
        &[GLOBE]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[GLOBE]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[GLOBE]
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_first_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        Some("34200.html".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if event != "tellStory" || ctx.npc_id != GLOBE {
            return None;
        }
        let globe = ctx.npc;
        let at = |e: &&Employee| {
            crate::game_loop::npc::bosses::common::in_boss_zone_strict(ctx.world, e.zone, globe)
        };
        let employee = EMPLOYEES.iter().find(at)?;
        let teller = ctx.npcs_near(employee.npc, 2000).into_iter().next()?;
        if ctx.npc_var_int_of(teller, STORY) != 0 {
            return None;
        }
        let story = match choose_story(ctx) {
            Ok(story) => story,
            Err(page) => return Some(page.to_string()),
        };
        ctx.set_npc_var_int_of(teller, STORY, story);
        ctx.set_npc_var_int_of(teller, ASKED_BY, ctx.player);
        ctx.add_timer("npcRoute", 3000, teller, 0);
        None
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        let Some(employee) = EMPLOYEES.iter().find(|e| e.npc == ctx.npc_id) else {
            return;
        };
        let teller = ctx.npc;
        match event {
            "npcRoute" => {
                ctx.npc_broadcast_event_trigger(teller, employee.light, true);
                ctx.npc_move_to(teller, employee.at);
                ctx.npc_set_heading(teller, employee.heading);
                for (n, after) in LINES_MS.into_iter().enumerate() {
                    ctx.add_timer(&format!("msg_{n}"), employee.walk_ms + after, teller, 0);
                }
            }
            "enter_instance" => {
                let story = ctx.npc_var_int(STORY);
                ctx.retarget(ctx.npc_var_int(ASKED_BY));
                if ctx
                    .world
                    .objects
                    .has_component::<data::model::Player>(&ctx.player)
                {
                    begin(ctx, story);
                }
            }
            "return" => {
                ctx.set_npc_var_int(STORY, 0);
                let home = ctx
                    .world
                    .objects
                    .get_component::<data::model::npc::Npc>(&teller)
                    .map(|n| (n.spawn_loc, n.spawn_ref, n.npc_id));
                if let Some((home, (s, g, n), npc_id)) = home {
                    ctx.npc_move_to(teller, home);
                    // `setHeading(getSpawn().getHeading())` after the order:
                    // the heading it keeps once home.
                    let heading = ctx
                        .world
                        .data
                        .spawn_data
                        .spawns
                        .get(s)
                        .and_then(|t| t.groups.get(g))
                        .and_then(|g| g.npcs.get(n))
                        .filter(|d| d.npc_id == npc_id)
                        .and_then(|d| d.loc)
                        .map(|l| l.heading);
                    if let Some(heading) = heading {
                        ctx.npc_set_heading(teller, heading);
                    }
                }
            }
            _ => {
                let Some(n) = event.strip_prefix("msg_").and_then(|n| n.parse().ok()) else {
                    return;
                };
                let n: i32 = n;
                // `_brodien.broadcastPacket(new NpcSay(…))`: every known
                // player, not `broadcastSay`'s 1250.
                let npc = ctx.npc;
                ctx.npc_say_known_of(npc, employee.line + n);
                let voice = format!("Npcdialog1.{}_inzone_{}", employee.voice, n + 1);
                zones::broadcast_to_zone(ctx.world, employee.zone, &play_npc_voice(&voice));
                if n == 2 {
                    ctx.add_timer("enter_instance", 3000, teller, 0);
                    ctx.add_timer("return", 6000, teller, 0);
                    ctx.npc_broadcast_event_trigger(teller, employee.light, false);
                }
            }
        }
    }
}

use crate::game_loop::quests::{QuestCtx, QuestScript};
use data::item_data::ADENA_ID;

pub struct ArenaManager;

const ARENA_MANAGERS: &[i32] = &[31225, 31226];

const ARENA_BUFFS: &[i32] = &[6805, 6806, 6807, 6808, 6804, 6812];
const CP_RECOVERY: i32 = 4380;
const HP_RECOVERY: i32 = 6817;

const CP_COST: i64 = 1000;
const HP_COST: i64 = 1000;
const BUFF_COST: i64 = 2000;
const RECOVERY_DELAY_MS: u64 = 2000;

impl QuestScript for ArenaManager {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "ArenaManager"
    }
    fn html_dir(&self) -> &'static str {
        "ai/others/ArenaManager"
    }
    fn start_npcs(&self) -> &[i32] {
        ARENA_MANAGERS
    }
    fn talk_npcs(&self) -> &[i32] {
        ARENA_MANAGERS
    }
    fn first_talk_npcs(&self) -> &[i32] {
        ARENA_MANAGERS
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        Some(format!("{}.html", ctx.npc_id))
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        match event {
            // Paid up front and cast two seconds later, so the attendant cannot
            // be milked by walking off mid-cast.
            "CPrecovery" | "HPrecovery" => {
                let cost = if event == "CPrecovery" {
                    CP_COST
                } else {
                    HP_COST
                };
                if ctx.quest_items_count(ADENA_ID) < cost {
                    ctx.send_sm(network::server_packets::sm_ids::YOU_DO_NOT_HAVE_ENOUGH_ADENA);
                    return None;
                }
                ctx.take_items(ADENA_ID, cost);
                ctx.start_quest_timer(&format!("{event}_delay"), RECOVERY_DELAY_MS);
                None
            }
            "Buff" => {
                if ctx.quest_items_count(ADENA_ID) < BUFF_COST {
                    ctx.send_sm(network::server_packets::sm_ids::YOU_DO_NOT_HAVE_ENOUGH_ADENA);
                    return None;
                }
                ctx.take_items(ADENA_ID, BUFF_COST);
                // Each buff must land at once: a cast with hit time would
                // replace the one before it, so only the last would take.
                for &skill_id in ARENA_BUFFS {
                    ctx.npc_trigger_cast_on_player(skill_id, 1);
                }
                None
            }
            "CPrecovery_delay" | "HPrecovery_delay" => {
                if in_pvp_zone(ctx) {
                    return None;
                }
                let skill_id = if event.starts_with("CP") {
                    CP_RECOVERY
                } else {
                    HP_RECOVERY
                };
                let (npc, player) = (ctx.npc, ctx.player);
                ctx.npc_cast(npc, player, skill_id, 1);
                None
            }
            _ => None,
        }
    }
}

fn in_pvp_zone(ctx: &QuestCtx) -> bool {
    let Some(pos) = ctx
        .world
        .objects
        .get_component::<data::model::components::space::Position>(&ctx.player)
    else {
        return false;
    };
    let (x, y, z) = (pos.x, pos.y, pos.z);
    ctx.world
        .data
        .zone_data
        .zones_at(x, y, z)
        .any(|zn| zn.kind == data::zone_data::ZoneKind::Pvp)
}

pub struct ToIVortex;

const TOI_NPCS: &[i32] = &[30949, 30950, 30951, 30952, 30953, 30954];

const GREEN_DIMENSION_STONE: i32 = 4401;
const BLUE_DIMENSION_STONE: i32 = 4402;
const RED_DIMENSION_STONE: i32 = 4403;
const STONE_PRICE: i64 = 10_000;

const TOI_FLOORS: &[(&str, (i32, i32, i32), i32)] = &[
    ("1", (114_356, 13423, -5096), GREEN_DIMENSION_STONE),
    ("2", (114_666, 13380, -3608), GREEN_DIMENSION_STONE),
    ("3", (111_982, 16028, -2120), GREEN_DIMENSION_STONE),
    ("4", (114_636, 13413, -640), BLUE_DIMENSION_STONE),
    ("5", (114_152, 19902, 928), BLUE_DIMENSION_STONE),
    ("6", (117_131, 16044, 1944), BLUE_DIMENSION_STONE),
    ("7", (113_026, 17687, 2952), RED_DIMENSION_STONE),
    ("8", (115_571, 13723, 3960), RED_DIMENSION_STONE),
    ("9", (114_649, 14144, 4976), RED_DIMENSION_STONE),
    ("10", (118_507, 16605, 5984), RED_DIMENSION_STONE),
];

impl QuestScript for ToIVortex {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "ToIVortex"
    }
    fn html_dir(&self) -> &'static str {
        "ai/areas/TowerOfInsolence/ToIVortex"
    }
    fn start_npcs(&self) -> &[i32] {
        TOI_NPCS
    }
    fn talk_npcs(&self) -> &[i32] {
        TOI_NPCS
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if let Some(&(_, loc, item_id)) = TOI_FLOORS.iter().find(|(name, _, _)| *name == event) {
            if ctx.quest_items_count(item_id) == 0 {
                return Some("no-stones.htm".to_string());
            }
            ctx.take_items(item_id, 1);
            ctx.teleport_scattered(loc.0, loc.1, loc.2);
            return None;
        }
        let stone = match event {
            "GREEN" => GREEN_DIMENSION_STONE,
            "BLUE" => BLUE_DIMENSION_STONE,
            "RED" => RED_DIMENSION_STONE,
            _ => return None,
        };
        if ctx.quest_items_count(ADENA_ID) < STONE_PRICE {
            return Some(format!("{}no-adena.htm", ctx.npc_id));
        }
        ctx.take_items(ADENA_ID, STONE_PRICE);
        ctx.give_items(stone, 1);
        None
    }
}

pub struct SymbolMaker;

const SYMBOL_MAKERS: &[i32] = &[
    31046, 31047, 31048, 31049, 31050, 31051, 31052, 31053, 31264, 31308, 31953,
];

const SYMBOL_PAGES: &[&str] = &[
    "symbol_maker.htm",
    "symbol_maker-1.htm",
    "symbol_maker-2.htm",
    "symbol_maker-3.htm",
];

impl QuestScript for SymbolMaker {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "SymbolMaker"
    }
    fn html_dir(&self) -> &'static str {
        "ai/others/SymbolMaker"
    }
    fn start_npcs(&self) -> &[i32] {
        SYMBOL_MAKERS
    }
    fn talk_npcs(&self) -> &[i32] {
        SYMBOL_MAKERS
    }
    fn first_talk_npcs(&self) -> &[i32] {
        SYMBOL_MAKERS
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_first_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        Some("symbol_maker.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        use crate::game_loop::character::henna;
        match event {
            "Draw" => henna::handle_item_list(ctx.world, ctx.client_id),
            "Remove" => henna::handle_remove_list(ctx.world, ctx.client_id),
            _ => return SYMBOL_PAGES.contains(&event).then(|| event.to_string()),
        }
        None
    }
}

pub struct RandomWalkingGuards;

pub(crate) const WALKING_GUARDS: &[i32] = &[31032, 31033, 31034, 31036, 31035];

impl QuestScript for RandomWalkingGuards {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "RandomWalkingGuards"
    }
    fn html_dir(&self) -> &'static str {
        "ai/others"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[]
    }
    fn spawn_npcs(&self) -> &[i32] {
        WALKING_GUARDS
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_spawn(&self, ctx: &mut QuestCtx) {
        crate::game_loop::npc::area::arm_guard_walk(ctx.world, ctx.npc);
    }
}

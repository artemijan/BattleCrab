//! `AdminGoto` — `//goto <place|player|npc>`.
//!
//! Java quirks kept:
//! - The whole command is lowercased and every `"admin_goto "` in it is cut
//!   (not only the prefix); the spaces are then dropped for the lookups.
//! - A bare `//goto` keeps `"admin_goto"` (no trailing space to cut), so it
//!   is not the usage line: it falls through to `//list_positions`.
//! - `"jail"` is put twice; the second (`80151, -15445, -1805`) wins.
//! - A place or a player keeps the GM's own instance and no offset; the
//!   heading is the target's when it is not 0.
//! - Naming yourself falls through to `//list_positions <name> 1`.

use super::{find_online_player, send_message, send_sys_message};
use crate::game_loop::combat::death::teleport_player;
use crate::model::components::space::Position;
use crate::world::World;

/// Java `LOCATIONS`.
fn location(name: &str) -> Option<(i32, i32, i32)> {
    Some(match name {
        // Town
        "gludio" => (-14225, 123540, -3121),
        "gludin" => (-83063, 150791, -3133),
        "giran" => (82698, 148638, -3473),
        "giranharbor" => (47938, 186864, -3420),
        "dion" => (18748, 145437, -3132),
        "hunter" | "huntervillage" | "hunters" | "huntersvillage" => (116589, 76268, -2734),
        "oren" => (82321, 55139, -1529),
        "aden" => (147450, 27064, -2208),
        "ti" | "talkingisland" => (-82687, 243157, -3734),
        "dwarf" | "dwarfvillage" | "dwarven" | "dwarvenvillage" => (116551, -182493, -1525),
        "orc" | "orcvillage" => (-44211, -113521, -241),
        "de" | "delf" | "darkelf" | "darkelfvillage" | "darkelven" | "darkelvenvillage" => {
            (12428, 16551, -4588)
        }
        "elf" | "elfvillage" | "elven" | "elvenvillage" => (45873, 49288, -3064),
        "kamael" | "kamaelvillage" => (-116934, 46616, 368),
        "sylph" | "sylphvillage" => (104497, 57970, -3958),
        "assassin" => (79909, -83255, -3580),
        "warg" => (105021, -159775, -1820),
        "samurai" => (148746, 214133, -2063),
        "floran" => (17144, 170156, -3502),
        "rune" => (44070, -50243, -796),
        "runeharbor" => (36839, -38435, -3640),
        "goddard" => (147725, -56517, -2780),
        "sc" | "schuttgart" => (87358, -141982, -1341),
        // World
        "arena" | "racetrack" | "racetrackarena" | "gludioarena" => (12312, 182752, -3558),
        "gludinarena" => (-86979, 142402, -3643),
        "giranarena" => (73890, 142656, -3778),
        "coliseum" | "coloseum" => (147451, 46728, -3410),
        "gm" | "gmroom" => (-114542, -251005, -2992),
        "misc" => (-113360, -244676, -15536),
        "jail" => (80151, -15445, -1805),
        "fg" | "forbiddengateway" => (188611, 20588, -3696),
        "cemetary" => (167047, 20304, -3328),
        "toi1" => (121685, 15749, -3852),
        "toi2" => (114665, 12697, -3609),
        "toi3" => (111249, 16031, -2127),
        "toi4" => (114605, 19371, -645),
        "toi5" => (117996, 16103, 843),
        "toi6" => (114743, 19707, 1947),
        "toi7" => (114552, 12354, 2957),
        "toi8" => (110963, 16147, 3967),
        "toi9" => (117356, 18462, 4977),
        "toi10" => (118250, 15858, 5897),
        "toi11" => (115824, 17242, 6760),
        "toi12" => (113288, 14692, 7997),
        "toi13" => (115322, 16756, 9007),
        "valleyofsaints" => (65797, -71510, -3744),
        "forestofthedead" => (52107, -54328, -3158),
        "beastfarm" => (43805, -88010, -2780),
        "hotsprings" => (144880, -113468, -2560),
        "rainbowsprings" => (139997, -124860, -1896),
        "ketra" => (146990, -67128, -3640),
        "varka" => (125740, -40864, -3736),
        "it" | "imperialtomb" => (186699, -75915, -2826),
        "pagan" | "pagantemple" => (36603, -51202, 712),
        "denofevil" => (68693, -110438, -1946),
        "mithrilmines" => (171946, -173352, 3440),
        "pi" | "primeval" | "primevalisle" | "primevalisland" => (10468, -24569, -3650),
        "gracia" => (-186742, 244167, 2670),
        // Grandboss
        "qa" | "queenant" | "antqueen" => (-21610, 181594, -5734),
        "core" => (17723, 108915, -6493),
        "orfen" => (55024, 17368, -5412),
        "zaken" => (55312, 219168, -3223),
        "baium" => (115213, 16623, 10080),
        "antharas" => (183409, 114824, -8020),
        "teza" | "tezza" | "frintezza" => (174238, -88011, -5115),
        "freya" => (114712, -114811, -11210),
        _ => return None,
    })
}

pub(super) fn admin_goto(world: &mut World, client_id: u32, gm: i32, full: &str) {
    let target_name = full.to_lowercase().replace("admin_goto ", "");
    let no_spaces = target_name.replace(' ', "");
    if no_spaces.is_empty() {
        send_message(
            world,
            client_id,
            "Usage: //goto <area name, player name, npc name or npc id>",
        );
        return;
    }
    if let Some((x, y, z)) = location(&no_spaces) {
        teleport_player(world, gm, x, y, z);
        send_sys_message(world, client_id, "You have been teleported.");
        return;
    }
    let found = find_online_player(world, &no_spaces).filter(|&p| p != gm);
    if let Some(pos) = found.and_then(|p| world.objects.get_component::<Position>(&p).copied()) {
        if pos.heading != 0
            && let Some(own) = world.objects.get_component_mut::<Position>(&gm)
        {
            own.heading = pos.heading;
        }
        teleport_player(world, gm, pos.x, pos.y, pos.z);
        send_sys_message(world, client_id, "You have been teleported.");
        return;
    }
    super::use_admin_command(
        world,
        client_id,
        &format!("admin_list_positions {target_name} 1"),
        false,
    );
}

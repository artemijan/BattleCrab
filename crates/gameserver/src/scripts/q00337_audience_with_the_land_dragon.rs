//! Audience with the Land Dragon (337) — port of
//! `dist/game/data/scripts/quests/Q00337_AudienceWithTheLandDragon/`: the
//! marks of four watchmen, two more from the abyss, and the third fragment of
//! the abyssal jewel, for Gabrielle, Gilmore and Theodric, who gives a portal
//! stone, again and again, from 85. F176 on the start button. F237: Kendra
//! gave her mark for every totem brought, and a jewel's guardians were counted
//! over all jewels at once.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::network::server_packets::quest_sounds;

const GABRIELLE: i32 = 30753;
const KENDRA: i32 = 30851;
const ORVEN: i32 = 30857;
const CHAKIRIS: i32 = 30705;
const KAIENA: i32 = 30720;
const MOKE: i32 = 30498;
const HELTON: i32 = 30678;
const GILMORE: i32 = 30754;
const THEODRIC: i32 = 30755;
const MIN_LEVEL: i32 = 85;
const FEATHER_OF_GABRIELLE: i32 = 3852;
const MARSH_DRAKE_TALONS: i32 = 3854;
const MARSH_STALKER_HORN: i32 = 3853;
const KRANROT_SKIN: i32 = 3855;
const HAMRUT_LEG: i32 = 3856;
const REMAINS_OF_SACRIFIED: i32 = 3857;
const MARA_FANG: i32 = 3862;
const FIRST_FRAGMENT_OF_ABYSS_JEWEL: i32 = 3859;
const MARK_OF_WATCHMAN: i32 = 3864;
const SECOND_FRAGMENT_OF_ABYSS_JEWEL: i32 = 3860;
const MUSFEL_FANG: i32 = 3863;
const HERALD_OF_SLAYER: i32 = 3890;
const THIRD_FRAGMENT_OF_ABYSS_JEWEL: i32 = 3861;
const TOTEM_OF_LAND_DRAGON: i32 = 3858;
const PORTAL_STONE: i32 = 3865;
const HARIT_LIZARDMAN_ZEALOT: i32 = 27172;
const SACRIFICE_OF_THE_SACRIFICED: i32 = 27171;
const JEWEL_GUARDIAN_MARA: i32 = 27168;
const JEWEL_GUARDIAN_MUSFEL: i32 = 27169;
const JEWEL_GUARDIAN_PYTON: i32 = 27170;
const HARIT_LIZARDMAN_SHAMAN: i32 = 20644;
const MARSH_DRAKE: i32 = 20680;
const MARSH_STALKER: i32 = 20679;
const KRANROT: i32 = 20650;
const HAMRUT: i32 = 20649;
const BLOOD_QUEEN: i32 = 18001;
const ABYSSAL_JEWEL_1: i32 = 27165;
const ABYSSAL_JEWEL_2: i32 = 27166;
const ABYSSAL_JEWEL_3: i32 = 27167;
const CAVE_MAIDEN: i32 = 20134;
const CAVE_KEEPER: i32 = 20246;

/// What a monster leaves, at which step.
const DROPS_ON_KILL: [(i32, i32, i32); 8] = [
    (SACRIFICE_OF_THE_SACRIFICED, 1, REMAINS_OF_SACRIFIED),
    (HARIT_LIZARDMAN_ZEALOT, 1, TOTEM_OF_LAND_DRAGON),
    (KRANROT, 1, KRANROT_SKIN),
    (HAMRUT, 1, HAMRUT_LEG),
    (MARSH_DRAKE, 1, MARSH_DRAKE_TALONS),
    (MARSH_STALKER, 1, MARSH_STALKER_HORN),
    (JEWEL_GUARDIAN_MARA, 2, MARA_FANG),
    (JEWEL_GUARDIAN_MUSFEL, 2, MUSFEL_FANG),
];
/// A jewel, its step, its fragment, its guardians.
const JEWELS: [(i32, i32, i32, i32, i32); 3] = [
    (
        ABYSSAL_JEWEL_1,
        2,
        FIRST_FRAGMENT_OF_ABYSS_JEWEL,
        20,
        JEWEL_GUARDIAN_MARA,
    ),
    (
        ABYSSAL_JEWEL_2,
        2,
        SECOND_FRAGMENT_OF_ABYSS_JEWEL,
        20,
        JEWEL_GUARDIAN_MUSFEL,
    ),
    (
        ABYSSAL_JEWEL_3,
        4,
        THIRD_FRAGMENT_OF_ABYSS_JEWEL,
        3,
        JEWEL_GUARDIAN_PYTON,
    ),
];
const BROOD_MS: u64 = 60_000;
/// A mark for the watchman's `items`, once: `drop` is cleared by it. The pages are -01 to -04.
fn watchman(ctx: &mut QuestCtx, drop: &str, items: &[i32], marks: i64) -> i32 {
    if ctx.get_int(drop) == 0 {
        return if ctx.quest_items_count(MARK_OF_WATCHMAN) < marks {
            3
        } else {
            4
        };
    }
    if items.iter().any(|&item| !(ctx.quest_items_count(item) > 0)) {
        return 1;
    }
    for &item in items {
        ctx.take_items(item, 1);
    }
    ctx.give_items(MARK_OF_WATCHMAN, 1);
    ctx.unset(drop);
    ctx.play_sound(quest_sounds::MIDDLE);
    2
}
/// `count` of `npc` around the monster, within `reach` of it.
fn brood(ctx: &mut QuestCtx, npc: i32, count: i32, reach: i32) -> Vec<i32> {
    let Some((x, y, z, heading)) = ctx.npc_location(ctx.npc) else {
        return Vec::new();
    };
    (0..count)
        .filter_map(|_| {
            let (dx, dy) = (
                ctx.roll(2 * reach + 1) - reach,
                ctx.roll(2 * reach + 1) - reach,
            );
            ctx.add_spawn(npc, (x + dx, y + dy, z, heading), true, BROOD_MS, 0)
        })
        .collect()
}
pub struct Q00337AudienceWithTheLandDragon;

impl QuestScript for Q00337AudienceWithTheLandDragon {
    fn id(&self) -> i32 {
        337
    }

    fn name(&self) -> &'static str {
        "Q00337_AudienceWithTheLandDragon"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q00337_AudienceWithTheLandDragon"
    }

    fn start_npcs(&self) -> &[i32] {
        &[GABRIELLE]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[
            GABRIELLE, ORVEN, KENDRA, CHAKIRIS, KAIENA, MOKE, HELTON, GILMORE, THEODRIC,
        ]
    }

    fn kill_npcs(&self) -> &[i32] {
        &[
            BLOOD_QUEEN,
            SACRIFICE_OF_THE_SACRIFICED,
            HARIT_LIZARDMAN_SHAMAN,
            HARIT_LIZARDMAN_ZEALOT,
            KRANROT,
            HAMRUT,
            MARSH_DRAKE,
            MARSH_STALKER,
            JEWEL_GUARDIAN_MARA,
            JEWEL_GUARDIAN_MUSFEL,
            CAVE_MAIDEN,
            CAVE_KEEPER,
            JEWEL_GUARDIAN_PYTON,
        ]
    }

    fn attack_npcs(&self) -> &[i32] {
        &[ABYSSAL_JEWEL_1, ABYSSAL_JEWEL_2, ABYSSAL_JEWEL_3]
    }

    fn quest_items(&self) -> &[i32] {
        &[
            FEATHER_OF_GABRIELLE,
            MARK_OF_WATCHMAN,
            REMAINS_OF_SACRIFIED,
            TOTEM_OF_LAND_DRAGON,
            KRANROT_SKIN,
            HAMRUT_LEG,
            MARSH_DRAKE_TALONS,
            MARSH_STALKER_HORN,
            FIRST_FRAGMENT_OF_ABYSS_JEWEL,
            MARA_FANG,
            SECOND_FRAGMENT_OF_ABYSS_JEWEL,
            MUSFEL_FANG,
            HERALD_OF_SLAYER,
            THIRD_FRAGMENT_OF_ABYSS_JEWEL,
        ]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL).then(|| "noLevel.html".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "30753-02.htm" | "30753-03.htm" | "30753-05.html" => {}
            "30753-04.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; the rest of the start runs again there (a second
                // item, a reset step) and a failed offer is refused (J, fixed:
                // once, from CREATED).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                    for n in 1..=4 {
                        ctx.set_var(&format!("drop{n}"), "1");
                    }
                    ctx.give_items(FEATHER_OF_GABRIELLE, 1);
                }
            }
            "30753-08.html" if ctx.is_cond(1) && ctx.quest_items_count(MARK_OF_WATCHMAN) >= 4 => {
                ctx.set_var("drop5", "2");
                ctx.set_var("drop6", "2");
                ctx.take_items(MARK_OF_WATCHMAN, 4);
                ctx.set_cond(2, true);
            }
            "30755-05.html"
                if ctx.is_cond(4) && (ctx.quest_items_count(THIRD_FRAGMENT_OF_ABYSS_JEWEL) > 0) =>
            {
                ctx.take_items(THIRD_FRAGMENT_OF_ABYSS_JEWEL, 1);
                ctx.take_items(HERALD_OF_SLAYER, 1);
                ctx.give_items(PORTAL_STONE, 1);
                ctx.exit_quest(true, true);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if ctx.is_completed() {
            return Some(ctx.already_completed_html());
        }
        let page = match (ctx.npc_id, ctx.cond()) {
            (GABRIELLE, _) if ctx.is_created() => "30753-01.htm",
            (GABRIELLE, 1) if ctx.is_started() => {
                if ctx.quest_items_count(MARK_OF_WATCHMAN) < 4 {
                    "30753-06.html"
                } else {
                    "30753-07.html"
                }
            }
            (GABRIELLE, 2) if ctx.is_started() && ctx.quest_items_count(MARK_OF_WATCHMAN) < 2 => {
                "30753-10.html"
            }
            (GABRIELLE, 2) if ctx.is_started() => {
                ctx.take_items(FEATHER_OF_GABRIELLE, 1);
                ctx.take_items(MARK_OF_WATCHMAN, 1);
                ctx.give_items(HERALD_OF_SLAYER, 1);
                ctx.set_cond(3, true);
                "30753-11.html"
            }
            (GABRIELLE, 3) if ctx.is_started() => "30753-12.html",
            (GABRIELLE, _) if ctx.is_started() => "30753-13.html",
            (ORVEN, 1) if ctx.is_started() => {
                let n = watchman(ctx, "drop1", &[REMAINS_OF_SACRIFIED], 4);
                return Some(format!("30857-0{n}.html"));
            }
            (KENDRA, 1) if ctx.is_started() => {
                let n = watchman(ctx, "drop2", &[TOTEM_OF_LAND_DRAGON], 4);
                return Some(format!("30851-0{n}.html"));
            }
            (CHAKIRIS, 1) if ctx.is_started() => {
                let n = watchman(ctx, "drop3", &[KRANROT_SKIN, HAMRUT_LEG], 4);
                return Some(format!("30705-0{n}.html"));
            }
            (KAIENA, 1) if ctx.is_started() => {
                let n = watchman(ctx, "drop4", &[MARSH_DRAKE_TALONS, MARSH_STALKER_HORN], 4);
                return Some(format!("30720-0{n}.html"));
            }
            (MOKE, 2) if ctx.is_started() && ctx.get_int("drop5") == 2 => {
                ctx.set_var("drop5", "1");
                "30498-01.html"
            }
            (MOKE, 2) if ctx.is_started() => {
                let n = 1 + watchman(ctx, "drop5", &[FIRST_FRAGMENT_OF_ABYSS_JEWEL, MARA_FANG], 2);
                return Some(format!("30498-0{n}.html"));
            }
            (HELTON, 2) if ctx.is_started() && ctx.get_int("drop6") == 2 => {
                ctx.set_var("drop6", "1");
                "30678-01.html"
            }
            (HELTON, 2) if ctx.is_started() => {
                let n = 1 + watchman(
                    ctx,
                    "drop6",
                    &[SECOND_FRAGMENT_OF_ABYSS_JEWEL, MUSFEL_FANG],
                    2,
                );
                return Some(format!("30678-0{n}.html"));
            }
            (GILMORE, 3) if ctx.is_started() => {
                ctx.set_var("drop7", "1");
                ctx.set_cond(4, true);
                "30754-02.html"
            }
            (GILMORE, 4) if ctx.is_started() => {
                if ctx.quest_items_count(THIRD_FRAGMENT_OF_ABYSS_JEWEL) > 0 {
                    "30754-05.html"
                } else {
                    "30754-04.html"
                }
            }
            (GILMORE, _) if ctx.is_started() => "30754-01.html",
            (THEODRIC, 3) if ctx.is_started() => "30755-02.html",
            (THEODRIC, 4) if ctx.is_started() => {
                if ctx.quest_items_count(THIRD_FRAGMENT_OF_ABYSS_JEWEL) > 0 {
                    "30755-04.html"
                } else {
                    "30755-03.html"
                }
            }
            (THEODRIC, _) if ctx.is_started() => "30755-01.html",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.has_qs() {
            return;
        }
        if !ctx.is_started() {
            return;
        }
        let id = ctx.npc_id;
        if let Some(&(_, step, item)) = DROPS_ON_KILL.iter().find(|(mob, ..)| *mob == id) {
            if ctx.is_cond(step) && ctx.roll(100) < 50 && !(ctx.quest_items_count(item) > 0) {
                ctx.give_items(item, 1);
                ctx.play_sound(quest_sounds::ITEMGET);
            }
            return;
        }
        match id {
            BLOOD_QUEEN
                if ctx.is_cond(1)
                    && ctx.roll(100) < 70
                    && ctx.get_int("drop1") == 1
                    && !(ctx.quest_items_count(REMAINS_OF_SACRIFIED) > 0) =>
            {
                brood(ctx, SACRIFICE_OF_THE_SACRIFICED, 10, 100);
            }
            HARIT_LIZARDMAN_SHAMAN
                if ctx.is_cond(1)
                    && ctx.roll(100) < 70
                    && ctx.get_int("drop2") == 1
                    && !(ctx.quest_items_count(TOTEM_OF_LAND_DRAGON) > 0) =>
            {
                brood(ctx, HARIT_LIZARDMAN_ZEALOT, 3, 100);
            }
            CAVE_MAIDEN | CAVE_KEEPER
                if ctx.is_cond(4)
                    && ctx.roll(100) < 50
                    && !(ctx.quest_items_count(THIRD_FRAGMENT_OF_ABYSS_JEWEL) > 0) =>
            {
                brood(ctx, ABYSSAL_JEWEL_3, 1, 50);
            }
            _ => {}
        }
    }

    fn on_attack(&self, ctx: &mut QuestCtx) {
        let id = ctx.npc_id;
        let Some(&(_, step, fragment, guardians, guardian)) =
            JEWELS.iter().find(|(jewel, ..)| *jewel == id)
        else {
            return;
        };
        if !ctx.has_qs() || !ctx.is_cond(step) {
            return;
        }
        let max = ctx.npc_max_hp(ctx.npc);
        if max <= 0.0 {
            return;
        }
        let before = ctx.npc_hp_ratio() + ctx.attack_damage() / max;
        if before < 0.33 {
            if !(ctx.quest_items_count(fragment) > 0) {
                ctx.give_items(fragment, 1);
                ctx.play_sound(quest_sounds::ITEMGET);
            }
        } else if before < 0.66 {
            if ctx.npc_script_value() == 1 {
                ctx.set_npc_script_value(0);
                let player = ctx.player;
                for mob in brood(ctx, guardian, guardians, 150) {
                    ctx.npc_attack_player_desire(mob, player);
                }
            }
        } else {
            ctx.set_npc_script_value(1);
        }
    }
}

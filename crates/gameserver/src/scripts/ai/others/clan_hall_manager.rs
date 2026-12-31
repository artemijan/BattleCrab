use crate::game_loop::clans::hall_auction::{
    PROVISIONAL_HALL_MANAGER, banish_others, hall_ownership, open_close_hall_doors,
};
use crate::game_loop::clans::hall_function;
use commons::number::ToNumber;

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::game_loop::world::World;
use data::model::clan::{CH_DISMISS, CH_OPEN_DOOR, CH_OTHER_RIGHTS, CH_SET_FUNCTIONS};
use data::model::clan_hall::ClanHallGrade;
use data::model::components::stats::Vitals;

const MANAGERS: &[i32] = &[
    35384,
    35386,
    35388,
    35390,
    35400,
    35392,
    35394,
    35396,
    35398,
    35403,
    35405,
    35407,
    35439,
    35441,
    35443,
    35445,
    35447,
    35449,
    35451,
    35453,
    35455,
    35457,
    35459,
    35461,
    35463,
    35465,
    35467,
    35566,
    35568,
    35570,
    35572,
    35574,
    35576,
    35578,
    35580,
    35582,
    35584,
    35586,
    36721,
    36723,
    36725,
    36727,
    36729,
    36731,
    36733,
    36735,
    36737,
    36739,
    PROVISIONAL_HALL_MANAGER,
];

const NO_AUTHORITY: &str = "ClanHallManager-noAuthority.html";

const FUNCTION_TYPES: &[&str] = &[
    "NONE",
    "HP_REGEN",
    "MP_REGEN",
    "CP_REGEN",
    "EXP_RESTORE",
    "TELEPORT",
    "BROADCAST",
    "CURTAIN",
    "HANGING",
    "BUFF",
    "OUTERFLAG",
    "PLATFORM",
    "ITEM",
];

const FSTRING_NONE: i32 = 4;
const FSTRING_ADENA_PER_DAYS: i32 = 6;
const FSTRING_STAGE: i32 = 9;
const FSTRING_PERCENT: i32 = 10;

const DAY_MS: i64 = 86_400_000;

pub struct ClanHallManager;

impl QuestScript for ClanHallManager {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "ClanHallManager"
    }
    fn html_dir(&self) -> &'static str {
        "ai/others/ClanHallManager"
    }
    fn start_npcs(&self) -> &[i32] {
        MANAGERS
    }
    fn talk_npcs(&self) -> &[i32] {
        MANAGERS
    }
    fn first_talk_npcs(&self) -> &[i32] {
        MANAGERS
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn creature_see_npcs(&self) -> &[i32] {
        MANAGERS
    }

    fn on_creature_see(&self, ctx: &mut QuestCtx, creature: i32) {
        if !ctx
            .world
            .objects
            .has_component::<data::model::Player>(&creature)
        {
            return;
        }
        let Some((_, hall_id)) = hall_ownership(ctx.world, ctx.npc, ctx.npc_id) else {
            return;
        };
        let pkt = crate::game_loop::clans::hall_function::agit_deco_info(ctx.world, hall_id);
        crate::game_loop::helpers::send_to_player(ctx.world, creature, pkt);
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        let (owner_id, hall_id) = hall_ownership(ctx.world, ctx.npc, ctx.npc_id).unwrap_or((0, 0));
        if !ctx.is_owning_clan(owner_id) {
            return Some(page("03"));
        }
        if ctx.npc_id == PROVISIONAL_HALL_MANAGER {
            return Some(page("01b"));
        }
        let fail_days = cost_fail_days(ctx.world, hall_id);
        if fail_days == 0 {
            return Some(page("01"));
        }
        Some(
            ctx.get_htm("ClanHallManager-02.html")
                .replace("%costFailDayLeft%", &(8 - fail_days).to_string()),
        )
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        let (owner_id, hall_id) = hall_ownership(ctx.world, ctx.npc, ctx.npc_id)?;
        if !ctx.is_owning_clan(owner_id) {
            return None;
        }
        let mut parts = event.split_whitespace();
        match parts.next()? {
            "index" if ctx.npc_id == PROVISIONAL_HALL_MANAGER => Some(page("01b")),
            "index" => (cost_fail_days(ctx.world, hall_id) == 0).then(|| page("01")),
            "manageDoors" => {
                if !ctx.has_clan_privilege(CH_OPEN_DOOR) {
                    return Some(NO_AUTHORITY.to_string());
                }
                match parts.next() {
                    Some(tok) => {
                        let open = tok == "1";
                        open_close_hall_doors(ctx.world, hall_id, open);
                        Some(page(if open { "05" } else { "06" }))
                    }
                    None => Some(page("04")),
                }
            }
            "expel" => {
                if !ctx.has_clan_privilege(CH_DISMISS) {
                    return Some(NO_AUTHORITY.to_string());
                }
                // A trailing token means the action is confirmed.
                if parts.next().is_some() {
                    banish_others(ctx.world, hall_id);
                    Some(page("08"))
                } else {
                    Some(page("07"))
                }
            }
            "useFunctions" => {
                if !ctx.has_clan_privilege(CH_OTHER_RIGHTS) {
                    return Some(NO_AUTHORITY.to_string());
                }
                Self::use_functions(ctx, hall_id, &mut parts)
            }
            "warehouse" => {
                let (lease, paid_until) = ctx
                    .world
                    .clan_halls
                    .get(&hall_id)
                    .map(|h| (h.lease, h.paid_until))?;
                let pay_date = next_payment(paid_until, commons::util::now_millis());
                Some(
                    ctx.get_htm("ClanHallManager-10.html")
                        .replace("%lease%", &lease.to_string())
                        .replace("%payDate%", &commons::util::format_datetime(pay_date)),
                )
            }
            "manageFunctions" => {
                if !ctx.has_clan_privilege(CH_SET_FUNCTIONS) {
                    return Some(NO_AUTHORITY.to_string());
                }
                Self::manage_functions(ctx, hall_id, &mut parts)
            }
            _ => None,
        }
    }
}

fn bought_level(ctx: &QuestCtx, hall_id: i32, kind: &str) -> Option<i32> {
    let func_id = ctx.world.data.residence_functions.id_of_type(kind)?;
    Some(hall_function::function_level(ctx.world, hall_id, func_id))
}

fn function_and_level(args: &[&str]) -> Option<(i32, i32)> {
    let [func_id, level] = args else {
        return None;
    };
    Some((func_id.parse().ok()?, level.parse().ok()?))
}

impl ClanHallManager {
    fn use_functions(
        ctx: &mut QuestCtx,
        hall_id: i32,
        parts: &mut std::str::SplitWhitespace,
    ) -> Option<String> {
        let Some(verb) = parts.next() else {
            let hp = hall_function::active_function_value(ctx.world, hall_id, "HP_REGEN");
            let mp = hall_function::active_function_value(ctx.world, hall_id, "MP_REGEN");
            let xp = hall_function::active_function_value(ctx.world, hall_id, "EXP_RESTORE");
            return Some(
                ctx.get_htm("ClanHallManager-09.html")
                    .replace("%hpFunction%", &regen_bonus(hp))
                    .replace("%mpFunction%", &regen_bonus(mp))
                    .replace(
                        "%resFunction%",
                        &xp.map_or("0".to_string(), |v| format!("{}%", v.to_i32())),
                    ),
            );
        };
        match verb {
            "teleport" => {
                let level = bought_level(ctx, hall_id, "TELEPORT")?;
                if level == 0 {
                    return Some("ClanHallManager-noFunction.html".to_string());
                }
                let list = format!("tel{level}");
                match (parts.next(), parts.next()) {
                    (None, _) => {
                        let bypass = format!(
                            "npc_{}_Script ClanHallManager useFunctions teleport",
                            ctx.npc
                        );
                        crate::game_loop::npc::teleporter::show_teleport_list(
                            ctx.world,
                            ctx.client_id,
                            ctx.player,
                            ctx.npc,
                            &list,
                            &bypass,
                        );
                        None
                    }
                    // Teleport only when the list's level is the hall's own:
                    // the client can send any.
                    (Some(list_name), Some(loc)) => {
                        let func_lvl = list_name.get(3..).and_then(|n| n.parse::<i32>().ok());
                        if func_lvl == Some(level) {
                            crate::game_loop::npc::teleporter::do_teleport(
                                ctx.world,
                                ctx.client_id,
                                ctx.player,
                                ctx.npc,
                                &list,
                                loc.parse().ok(),
                            );
                        }
                        None
                    }
                    (Some(_), None) => None,
                }
            }
            "buffs" => {
                let level = bought_level(ctx, hall_id, "BUFF")?;
                if level == 0 {
                    return Some("ClanHallManager-noFunction.html".to_string());
                }
                match parts.next() {
                    None => Some(Self::buff_html(
                        ctx,
                        &format!("ClanHallManager-funcBuffs_{level}.html"),
                    )),
                    Some(token) => {
                        let page = match hall_function::cast_hall_buff(
                            ctx.world, ctx.npc, ctx.player, token,
                        ) {
                            hall_function::BuffCastOutcome::NotAllowed => return None,
                            hall_function::BuffCastOutcome::NotEnoughMp => {
                                "ClanHallManager-funcBuffsNoMp.html"
                            }
                            hall_function::BuffCastOutcome::OnReuse => {
                                "ClanHallManager-funcBuffsNoReuse.html"
                            }
                            hall_function::BuffCastOutcome::Cast => {
                                "ClanHallManager-funcBuffsDone.html"
                            }
                        };
                        Some(Self::buff_html(ctx, page))
                    }
                }
            }
            "items" => {
                let func_id = ctx.world.data.residence_functions.id_of_type("ITEM")?;
                match hall_function::function_level(ctx.world, hall_id, func_id) {
                    // The buylist id is npcId*100 + (level - 1); the
                    // Provisional Hall Manager uses the hall id in place of the
                    // npc id.
                    level @ 1..=3 => {
                        let owner = if ctx.npc_id == PROVISIONAL_HALL_MANAGER {
                            hall_id
                        } else {
                            ctx.npc_id
                        };
                        let list_id = owner * 100 + (level - 1);
                        crate::game_loop::commerce::shop::show_buy_window(
                            ctx.world,
                            ctx.client_id,
                            ctx.player,
                            ctx.npc,
                            list_id,
                        );
                        None
                    }
                    _ => Some("ClanHallManager-noFunction.html".to_string()),
                }
            }
            _ => None,
        }
    }

    fn buff_html(ctx: &QuestCtx, file: &str) -> String {
        let mana = ctx
            .world
            .objects
            .get_component::<Vitals>(&ctx.npc)
            .map_or(0, |v| v.cur_mp.to_i32());
        ctx.get_htm(file).replace("%manaLeft%", &mana.to_string())
    }

    fn manage_functions(
        ctx: &mut QuestCtx,
        hall_id: i32,
        parts: &mut std::str::SplitWhitespace,
    ) -> Option<String> {
        let Some(verb) = parts.next() else {
            return Some(page(if ctx.npc_id == PROVISIONAL_HALL_MANAGER {
                "11b"
            } else {
                "11"
            }));
        };
        let args: Vec<&str> = parts.collect();
        match verb {
            "recovery" => {
                let s_grade = ctx
                    .world
                    .clan_halls
                    .get(&hall_id)
                    .is_some_and(|h| h.grade == ClanHallGrade::S);
                let mut html = ctx.get_htm(if s_grade {
                    "ClanHallManager-manageFuncRecoverySGrade.html"
                } else {
                    "ClanHallManager-manageFuncRecoveryBGrade.html"
                });
                html = function_info(ctx.world, hall_id, &html, "HP_REGEN", "HP");
                html = function_info(ctx.world, hall_id, &html, "MP_REGEN", "MP");
                html = function_info(ctx.world, hall_id, &html, "EXP_RESTORE", "XP");
                Some(html)
            }
            "other" => {
                let mut html = ctx.get_htm("ClanHallManager-manageFuncOther.html");
                html = function_info(ctx.world, hall_id, &html, "TELEPORT", "TP");
                html = function_info(ctx.world, hall_id, &html, "BUFF", "BUFF");
                html = function_info(ctx.world, hall_id, &html, "ITEM", "ITEM");
                Some(html)
            }
            "decor" => {
                let mut html = ctx.get_htm("ClanHallManager-manageFuncDecor.html");
                html = function_info(ctx.world, hall_id, &html, "CURTAIN", "CURTAIN");
                html = function_info(ctx.world, hall_id, &html, "PLATFORM", "PODIUM");
                Some(html)
            }
            "selectFunction" => {
                let (func_id, level) = function_and_level(&args)?;
                let template = ctx
                    .world
                    .data
                    .residence_functions
                    .level(func_id, level)
                    .copied();
                let active = ctx
                    .world
                    .clan_hall_functions
                    .get(&hall_id)
                    .and_then(|f| f.get(&func_id))
                    .is_some_and(|f| f.level == level);
                if active {
                    let func_val = template.map_or(0, |t| t.value.to_i32());
                    let (p1, fstring) = if func_val > 0 {
                        (func_val, FSTRING_PERCENT)
                    } else {
                        (level, FSTRING_STAGE)
                    };
                    return Some(
                        ctx.get_htm("ClanHallManager-manageFuncAlreadySet.html")
                            .replace(
                                "%funcEffect%",
                                &format!("<fstring p1=\"{p1}\">{fstring}</fstring>"),
                            ),
                    );
                }
                if !(1..=8).contains(&func_id) {
                    return None;
                }
                let template = template?;
                Some(
                    ctx.get_htm(&format!("ClanHallManager-funcConfirm{func_id}.html"))
                        .replace("%funcId%", &func_id.to_string())
                        .replace("%funcLv%", &level.to_string())
                        .replace("%funcCost%", &price_fstring(&template)),
                )
            }
            "setFunction" => {
                let (func_id, level) = function_and_level(&args)?;
                let now = commons::util::now_millis();
                match hall_function::buy_function(
                    ctx.world, hall_id, ctx.player, func_id, level, now,
                ) {
                    hall_function::FunctionOutcome::Bought => {
                        update_visual_effects(ctx, hall_id);
                        Some("ClanHallManager-manageFuncDone.html".to_string())
                    }
                    hall_function::FunctionOutcome::NoSuchFunction
                    | hall_function::FunctionOutcome::NotEnough => {
                        Some("ClanHallManager-noAdena.html".to_string())
                    }
                    hall_function::FunctionOutcome::AlreadyActive => None,
                }
            }
            "removeFunction" => {
                const FAIL: &str = "ClanHallManager-removeFunctionFail.html";
                if args.len() != 2 {
                    return Some(FAIL.to_string());
                }
                let (act, type_name) = (args[0], args[1]);
                if !FUNCTION_TYPES.contains(&type_name) {
                    return None;
                }
                match act {
                    "confirm" => Some(
                        ctx.get_htm("ClanHallManager-removeFunctionConfirm.html")
                            .replace("%FUNC_TYPE%", type_name),
                    ),
                    "remove" => {
                        if let Some(func_id) =
                            ctx.world.data.residence_functions.id_of_type(type_name)
                            && hall_function::remove_function(ctx.world, hall_id, func_id)
                        {
                            update_visual_effects(ctx, hall_id);
                            return Some("ClanHallManager-removeFunctionDone.html".to_string());
                        }
                        Some(FAIL.to_string())
                    }
                    _ => Some(FAIL.to_string()),
                }
            }
            _ => None,
        }
    }
}

fn cost_fail_days(world: &World, hall_id: i32) -> i64 {
    let paid_until = world.clan_halls.get(&hall_id).map_or(0, |h| h.paid_until);
    crate::game_loop::clans::hall_auction::cost_fail_days(paid_until, world.now_millis())
}

fn next_payment(paid_until: i64, now: i64) -> i64 {
    if now < paid_until {
        paid_until
    } else {
        paid_until + ((now - paid_until) / DAY_MS + 1) * DAY_MS
    }
}

/// The data gives the value as a percentage (200 = x2), shown here as "100".
fn regen_bonus(value: Option<f64>) -> String {
    match value {
        Some(v) => format!("{}%", ((v / 100.0 - 1.0) * 100.0).round().to_i64()),
        None => "0".to_string(),
    }
}

fn price_fstring(template: &data::residence_function_data::FunctionLevel) -> String {
    format!(
        "<fstring p1=\"{}\" p2=\"{}\">{FSTRING_ADENA_PER_DAYS}</fstring>",
        template.cost_count,
        template.duration_ms / DAY_MS
    )
}

fn function_info(world: &World, hall_id: i32, html: &str, type_name: &str, name: &str) -> String {
    let active = world
        .data
        .residence_functions
        .id_of_type(type_name)
        .and_then(|func_id| {
            let func = world
                .clan_hall_functions
                .get(&hall_id)
                .and_then(|f| f.get(&func_id))
                .copied()?;
            let template = world
                .data
                .residence_functions
                .level(func_id, func.level)
                .copied()?;
            Some((func, template))
        });
    let (recovery, price, expire, deactive) = match active {
        Some((func, template)) => (
            format!("{}%", template.value.to_i32()),
            price_fstring(&template),
            format!(
                "Withdraw the fee for the next time at {}",
                commons::util::format_datetime(func.expiration)
            ),
            format!(
                "[<a action=\"bypass -h Script ClanHallManager manageFunctions removeFunction confirm {type_name}\">Deactivate</a>]"
            ),
        ),
        None => (
            format!("<fstring p1=\"\" p2=\"\">{FSTRING_NONE}</fstring>"),
            String::new(),
            String::new(),
            String::new(),
        ),
    };
    html.replace(&format!("%{name}recovery%"), &recovery)
        .replace(&format!("%{name}price%"), &price)
        .replace(&format!("%{name}expire%"), &expire)
        .replace(&format!("%{name}deactive%"), &deactive)
}

fn update_visual_effects(ctx: &QuestCtx, hall_id: i32) {
    let pkt = crate::game_loop::clans::hall_function::agit_deco_info(ctx.world, hall_id);
    for player in ctx.visible_players(ctx.npc, i32::MAX) {
        crate::game_loop::helpers::send_to_player(ctx.world, player, pkt.clone());
    }
}

fn page(n: &str) -> String {
    format!("ClanHallManager-{n}.html")
}

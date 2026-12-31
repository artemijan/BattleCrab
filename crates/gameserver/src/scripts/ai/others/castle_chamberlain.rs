use crate::game_loop::helpers::format_amount;
use crate::game_loop::manor::{castle_owner_clan_id, chamberlain_castle_id};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::game_loop::siege::treasury::{
    add_from_player, add_to_treasury_no_tax, banish_foreigners, castle_function,
    door_upgrade_ratio, remove_castle_function, set_door_upgrade, set_trap_upgrade,
    trap_upgrade_level, treasury, update_castle_function,
};
use crate::scripts::ai::others::page_by;
use commons::number::ToNumber;
use data::item_data::ADENA_ID;
use data::model::Player;
use data::model::castle::{
    CastleSide, FUNC_RESTORE_EXP, FUNC_RESTORE_HP, FUNC_RESTORE_MP, FUNC_SUPPORT, FUNC_TELEPORT,
};
use data::model::clan::{
    CS_DISMISS, CS_MANAGE_SIEGE, CS_MANOR_ADMIN, CS_OPEN_DOOR, CS_SET_FUNCTIONS, CS_TAXES,
    CS_USE_FUNCTIONS,
};
use data::model::fort::{STATE_CONTRACTED, STATE_INDEPENDENT};
use network::server_packets::SmParam;
use network::server_packets::sm_ids;
use std::fmt::Write as _;
use std::str::FromStr;

const CROWN: i32 = 6841;
const LORD_CLOAK_OF_LIGHT: i32 = 34996;
const LORD_CLOAK_OF_DARK: i32 = 34997;

/// Indexed by the `cast_buff <index>` bypass of the castlebuff pages: the order
/// matters.
const BUFFS: [(i32, i32); 28] = [
    (4342, 2),
    (4343, 3),
    (4344, 3),
    (4346, 4),
    (4345, 3),
    (4347, 2),
    (4349, 1),
    (4350, 1),
    (4348, 2),
    (4351, 2),
    (4352, 1),
    (4353, 2),
    (4358, 1),
    (4354, 1),
    (4347, 6),
    (4349, 2),
    (4350, 4),
    (4348, 6),
    (4351, 6),
    (4352, 2),
    (4353, 6),
    (4358, 3),
    (4354, 4),
    (4355, 1),
    (4356, 1),
    (4357, 1),
    (4359, 1),
    (4360, 1),
];

const FIRST_PAGES: [&str; 2] = ["chamberlain-01.html", "chamberlain-04.html"];

pub struct CastleChamberlain;

const CHAMBERLAIN_IDS: &[i32] = &[
    35100, 36653, 35142, 36654, 35184, 36655, 35226, 36656, 35274, 36657, 35316, 36658, 35363,
    36659, 35509, 36660, 35555, 36661,
];

const MANOR_PAGES: &[&str] = &[
    "chamberlain-01.html",
    "manor-help-01.html",
    "manor-help-02.html",
    "manor-help-03.html",
    "manor-help-04.html",
];

impl QuestScript for CastleChamberlain {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "CastleChamberlain"
    }
    fn html_dir(&self) -> &'static str {
        "ai/others/CastleChamberlain"
    }
    fn start_npcs(&self) -> &[i32] {
        CHAMBERLAIN_IDS
    }
    fn talk_npcs(&self) -> &[i32] {
        CHAMBERLAIN_IDS
    }
    fn first_talk_npcs(&self) -> &[i32] {
        CHAMBERLAIN_IDS
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        Some(page_by(is_owner(ctx), FIRST_PAGES))
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if MANOR_PAGES.contains(&event) {
            return Some(event.to_string());
        }
        let mut tokens = event.split(' ');
        match tokens.next().unwrap_or("") {
            "manor" => manor(ctx),
            "manage_vault" => Some(vault_page(ctx, "castlemanagevault.html")),
            "manage_vault_deposit" => Some(vault_page(ctx, "castlemanagevault_deposit.html")),
            "manage_vault_withdraw" => Some(vault_page(ctx, "castlemanagevault_withdraw.html")),
            "deposit" => Some(deposit(ctx, amount_token(&mut tokens))),
            "withdraw" => Some(withdraw(ctx, amount_token(&mut tokens))),
            "fort_status" => fort_status(ctx),
            "siege_functions" => Some(siege_functions(ctx)),
            "receive_report" => receive_report(ctx),
            "manage_functions" => Some(manage_functions(ctx)),
            "banish_foreigner_show" => Some(banish_show(ctx)),
            "banish_foreigner" => Some(banish(ctx)),
            "doors" => Some(doors_page(ctx)),
            "operate_door" => operate_door(ctx, &mut tokens),
            "manage_doors" => Some(manage_doors(ctx, event)),
            "upgrade_doors" => upgrade_doors(ctx, event),
            "upgrade_doors_confirm" => upgrade_doors_confirm(ctx, &mut tokens),
            "manage_trap" => Some(manage_trap(ctx, &mut tokens)),
            "upgrade_trap" => upgrade_trap(ctx, &mut tokens),
            "upgrade_trap_confirm" => upgrade_trap_confirm(ctx, &mut tokens),
            "additional_functions" => Some(
                if set_func_access(ctx) {
                    "castletdecomanage.html"
                } else {
                    "chamberlain-21.html"
                }
                .to_string(),
            ),
            "recovery" => Some(recovery_page(ctx)),
            "other" => Some(other_page(ctx)),
            "HP" => func_confirm(ctx, FUNC_RESTORE_HP, amount_token(&mut tokens)),
            "MP" => func_confirm(ctx, FUNC_RESTORE_MP, amount_token(&mut tokens)),
            "XP" => func_confirm(ctx, FUNC_RESTORE_EXP, amount_token(&mut tokens)),
            "TP" => func_confirm(ctx, FUNC_TELEPORT, amount_token(&mut tokens)),
            "BF" => func_confirm(ctx, FUNC_SUPPORT, amount_token(&mut tokens)),
            "set_func" => set_func(ctx, &mut tokens),
            "functions" => functions_page(ctx),
            "teleport" => teleport(ctx),
            "goto" => goto_teleport(ctx, &mut tokens),
            "buffer" => buffer_page(ctx),
            "cast_buff" => cast_buff(ctx, &mut tokens),
            "list_siege_clans" => list_siege_clans(ctx),
            "products" => Some(products(ctx)),
            "buy" => buy(ctx, &mut tokens),
            "give_cloak" => give_cloak(ctx),
            "give_crown" => give_crown(ctx),
            _ => None,
        }
    }
}

/// A token that is not a number, or too big for `T`, reads as 0, which every
/// caller treats as "do nothing".
fn amount_token<'a, T: FromStr + Default>(tokens: &mut impl Iterator<Item = &'a str>) -> T {
    tokens
        .next()
        .map_or_default(|t| t.trim().parse().unwrap_or_default())
}

fn vault_page(ctx: &mut QuestCtx, file: &str) -> String {
    if !vault_access(ctx) {
        return "chamberlain-21.html".to_string();
    }
    let balance = format_amount(castle_treasury(ctx));
    ctx.get_htm(file).replace("%tax_income%", &balance)
}

fn deposit(ctx: &mut QuestCtx, amount: i64) -> String {
    if !vault_access(ctx) {
        return "chamberlain-21.html".to_string();
    }
    if amount > 0 && amount < ctx.world.cfg.character.max_adena {
        if ctx.quest_items_count(ADENA_ID) >= amount {
            ctx.take_items(ADENA_ID, amount);
            if let Some(castle_id) = chamberlain_castle_id(ctx.npc_id) {
                add_from_player(ctx.world, ctx.player, castle_id, amount);
            }
        } else {
            crate::game_loop::helpers::send_sm_bare_to_client(
                ctx.world,
                ctx.client_id,
                sm_ids::YOU_DO_NOT_HAVE_ENOUGH_ADENA,
            );
        }
    }
    "chamberlain-01.html".to_string()
}

fn withdraw(ctx: &mut QuestCtx, amount: i64) -> String {
    if !vault_access(ctx) {
        return "chamberlain-21.html".to_string();
    }
    // A negative amount must be refused: it would add to the treasury.
    if amount < 0 {
        return "chamberlain-01.html".to_string();
    }
    let balance = castle_treasury(ctx);
    if amount > balance {
        let page = ctx
            .get_htm("castlenotenoughbalance.html")
            .replace("%tax_income%", &format_amount(balance))
            .replace("%withdraw_amount%", &format_amount(amount));
        return page;
    }
    if let Some(castle_id) = chamberlain_castle_id(ctx.npc_id) {
        add_to_treasury_no_tax(ctx.world, castle_id, -amount);
    }
    ctx.give_adena(amount, false);
    "chamberlain-01.html".to_string()
}

fn vault_access(ctx: &QuestCtx) -> bool {
    is_owner(ctx) && ctx.has_clan_privilege(CS_TAXES)
}

fn castle_treasury(ctx: &QuestCtx) -> i64 {
    chamberlain_castle_id(ctx.npc_id).map_or(0, |id| treasury(ctx.world, id))
}

fn manor(ctx: &mut QuestCtx) -> Option<String> {
    if !ctx.world.cfg.general.allow_manor {
        crate::game_loop::helpers::send_sm_to_client(
            ctx.world,
            ctx.client_id,
            sm_ids::S1_2,
            &[SmParam::Text("Manor system is deactivated.".to_string())],
        );
        return None;
    }
    Some(
        if is_owner(ctx) && ctx.has_clan_privilege(CS_MANOR_ADMIN) {
            "manor.html"
        } else {
            "chamberlain-21.html"
        }
        .to_string(),
    )
}

fn domain_forts(castle_id: i32) -> &'static [i32] {
    match castle_id {
        1 => &[101, 102, 112, 113],
        2 => &[103, 112, 114, 115],
        3 => &[104, 114, 116, 118, 119],
        4 => &[105, 113, 115, 116, 117],
        5 => &[106, 107, 117, 118],
        6 => &[108, 119],
        7 => &[109, 117, 120],
        8 => &[110, 120, 121],
        9 => &[111, 121],
        _ => &[],
    }
}

fn fort_status(ctx: &mut QuestCtx) -> Option<String> {
    if !is_my_lord(ctx) {
        return Some("chamberlain-21.html".to_string());
    }
    let castle_id = chamberlain_castle_id(ctx.npc_id)?;
    let mut list = String::new();
    for fort in domain_forts(castle_id)
        .iter()
        .filter_map(|id| ctx.world.forts.get(id))
    {
        let kind = if fort.id < 112 { 1_300_133 } else { 1_300_134 };
        let status = match fort.state {
            STATE_INDEPENDENT => 1_300_122,
            STATE_CONTRACTED => 1_300_124,
            _ => 1_300_123,
        };
        let _ = write!(
            list,
            "<fstring>1300{}</fstring> (<fstring>{kind}</fstring>) : \
             <font color=\"00FFFF\"><fstring>{status}</fstring></font><br>",
            fort.id
        );
    }
    Some(ctx.get_htm("chamberlain-28.html").replace("%list%", &list))
}

fn has_contracted_fort(ctx: &QuestCtx, castle_id: i32) -> bool {
    let own = if matches!(castle_id, 1 | 5) { 2 } else { 1 };
    domain_forts(castle_id)
        .iter()
        .take(own)
        .filter_map(|id| ctx.world.forts.get(id))
        .any(|f| f.state == STATE_CONTRACTED)
}

fn siege_functions(ctx: &mut QuestCtx) -> String {
    if !set_func_access(ctx) {
        "chamberlain-21.html"
    } else if siege_in_progress(ctx) {
        "chamberlain-08.html"
    } else if !chamberlain_castle_id(ctx.npc_id).is_some_and(|id| has_contracted_fort(ctx, id)) {
        "chamberlain-27.html"
    } else {
        "chamberlain-12.html"
    }
    .to_string()
}

fn receive_report(ctx: &mut QuestCtx) -> Option<String> {
    if !is_my_lord(ctx) {
        return Some("chamberlain-21.html".to_string());
    }
    if siege_in_progress(ctx) {
        return Some("chamberlain-07.html".to_string());
    }
    let castle_id = chamberlain_castle_id(ctx.npc_id)?;
    let clan_id = castle_owner_clan_id(ctx.world, castle_id)?;
    let (clan_name, leader_name) = ctx
        .world
        .clans
        .get(&clan_id)
        .map_or_default(|c| (c.name.clone(), c.leader_name().to_string()));
    Some(
        ctx.get_htm("chamberlain-02.html")
            .replace("%clanleadername%", &leader_name)
            .replace("%clanname%", &clan_name)
            .replace("%castlename%", &(1_001_000 + castle_id).to_string()),
    )
}

fn manage_functions(ctx: &mut QuestCtx) -> String {
    if !is_owner(ctx) {
        "chamberlain-21.html"
    } else if siege_in_progress(ctx) {
        "chamberlain-08.html"
    } else {
        "chamberlain-23.html"
    }
    .to_string()
}

fn banish_show(ctx: &mut QuestCtx) -> String {
    if !is_owner(ctx) || !ctx.has_clan_privilege(CS_DISMISS) {
        "chamberlain-21.html"
    } else if siege_in_progress(ctx) {
        "chamberlain-08.html"
    } else {
        "chamberlain-10.html"
    }
    .to_string()
}

fn banish(ctx: &mut QuestCtx) -> String {
    if !(is_owner(ctx) && ctx.has_clan_privilege(CS_DISMISS)) {
        return "chamberlain-21.html".to_string();
    }
    if siege_in_progress(ctx) {
        return "chamberlain-08.html".to_string();
    }
    if let Some(castle_id) = chamberlain_castle_id(ctx.npc_id) {
        banish_foreigners(ctx.world, castle_id);
    }
    "chamberlain-11.html".to_string()
}

fn doors_page(ctx: &mut QuestCtx) -> String {
    if !is_owner(ctx) || !ctx.has_clan_privilege(CS_OPEN_DOOR) {
        "chamberlain-21.html".to_string()
    } else if siege_in_progress(ctx) {
        "chamberlain-08.html".to_string()
    } else {
        format!("{}-d.html", castle_name(ctx))
    }
}

fn operate_door<'a>(
    ctx: &mut QuestCtx,
    tokens: &mut impl Iterator<Item = &'a str>,
) -> Option<String> {
    if !is_owner(ctx) || !ctx.has_clan_privilege(CS_OPEN_DOOR) {
        return Some("chamberlain-21.html".to_string());
    }
    if siege_in_progress(ctx) {
        return Some("chamberlain-08.html".to_string());
    }
    let open = tokens.next().and_then(|t| t.parse::<i32>().ok()) == Some(1);
    let castle_id = chamberlain_castle_id(ctx.npc_id)?;
    for door_id in tokens.filter_map(|t| t.parse::<i32>().ok()) {
        crate::game_loop::siege::doors::open_close_door(ctx.world, castle_id, door_id, open);
    }
    Some(
        if open {
            "chamberlain-05.html"
        } else {
            "chamberlain-06.html"
        }
        .to_string(),
    )
}

fn manage_doors(ctx: &mut QuestCtx, event: &str) -> String {
    if !set_func_access(ctx) {
        return "chamberlain-21.html".to_string();
    }
    let rest: Vec<&str> = event.split(' ').skip(1).collect();
    if rest.is_empty() {
        return format!("{}-du.html", castle_name(ctx));
    }
    ctx.get_htm("chamberlain-13.html")
        .replace("%type%", rest[0])
        .replace("%doors%", &format!(" {}", rest[1..].join(" ")))
}

fn upgrade_doors(ctx: &mut QuestCtx, event: &str) -> Option<String> {
    if !set_func_access(ctx) {
        return Some("chamberlain-21.html".to_string());
    }
    let rest: Vec<&str> = event.split(' ').skip(1).collect();
    let ty = rest.first()?.parse::<i32>().ok()?;
    let level = rest.get(1)?.parse::<i32>().ok()?;
    Some(
        ctx.get_htm("chamberlain-14.html")
            .replace(
                "%gate_price%",
                &door_upgrade_price(ctx, ty, level).to_string(),
            )
            .replace("%event%", &rest.join(" ")),
    )
}

fn upgrade_refusal(ctx: &QuestCtx) -> Option<String> {
    let page = if !set_func_access(ctx) {
        "chamberlain-21.html"
    } else if siege_in_progress(ctx) {
        "chamberlain-08.html"
    } else {
        return None;
    };
    Some(page.to_string())
}

fn two_numbers<'a>(tokens: &mut impl Iterator<Item = &'a str>) -> Option<(i32, i32)> {
    let first = tokens.next()?.parse().ok()?;
    let second = tokens.next()?.parse().ok()?;
    Some((first, second))
}

fn upgrade_doors_confirm<'a>(
    ctx: &mut QuestCtx,
    tokens: &mut impl Iterator<Item = &'a str>,
) -> Option<String> {
    if let Some(refusal) = upgrade_refusal(ctx) {
        return Some(refusal);
    }
    let (ty, level) = two_numbers(tokens)?;
    let price = door_upgrade_price(ctx, ty, level);
    let castle_id = chamberlain_castle_id(ctx.npc_id)?;
    // The bypass can name any door: upgrade only this castle's.
    let ours = |ctx: &QuestCtx, id: i32| {
        crate::game_loop::siege::doors::castle_door(ctx.world, castle_id, id).is_some()
    };
    let mut doors: Vec<i32> = tokens.filter_map(|t| t.parse::<i32>().ok()).collect();
    let &first = doors.first()?;
    if !ours(ctx, first) {
        return None;
    }
    doors.retain(|&id| ours(ctx, id));
    let current = door_upgrade_ratio(ctx.world, first);
    if current >= level {
        return Some(
            ctx.get_htm("chamberlain-15.html")
                .replace("%doorlevel%", &current.to_string()),
        );
    }
    // A crafted level off the price table prices at 0 and must be refused, or
    // the upgrade is free.
    if price <= 0 || ctx.quest_items_count(ADENA_ID) < price {
        return Some("chamberlain-09.html".to_string());
    }
    ctx.take_items(ADENA_ID, price);
    for door_id in doors {
        set_door_upgrade(ctx.world, door_id, level);
    }
    Some("chamberlain-16.html".to_string())
}

fn door_upgrade_price(ctx: &QuestCtx, ty: i32, level: i32) -> i64 {
    let slot = match level {
        2 => 0,
        3 => 1,
        5 => 2,
        _ => return 0,
    };
    match ty {
        1..=3 => ctx.world.cfg.feature.door_upgrade_price[(ty - 1).to_usize()][slot],
        _ => 0,
    }
}

fn manage_trap<'a>(ctx: &mut QuestCtx, tokens: &mut impl Iterator<Item = &'a str>) -> String {
    if !set_func_access(ctx) {
        return "chamberlain-21.html".to_string();
    }
    match tokens.next() {
        Some(index) => {
            let file = if castle_name(ctx).eq_ignore_ascii_case("aden") {
                "chamberlain-17a.html"
            } else {
                "chamberlain-17.html"
            };
            ctx.get_htm(file).replace("%trapIndex%", index)
        }
        None => format!("{}-tu.html", castle_name(ctx)),
    }
}

fn upgrade_trap<'a>(
    ctx: &mut QuestCtx,
    tokens: &mut impl Iterator<Item = &'a str>,
) -> Option<String> {
    if !set_func_access(ctx) {
        return Some("chamberlain-21.html".to_string());
    }
    let index = tokens.next()?;
    let level = tokens.next()?.parse::<i32>().ok()?;
    Some(
        ctx.get_htm("chamberlain-18.html")
            .replace("%trapIndex%", index)
            .replace("%level%", &level.to_string())
            .replace("%dmgzone_price%", &trap_price(ctx, level).to_string()),
    )
}

fn upgrade_trap_confirm<'a>(
    ctx: &mut QuestCtx,
    tokens: &mut impl Iterator<Item = &'a str>,
) -> Option<String> {
    if let Some(refusal) = upgrade_refusal(ctx) {
        return Some(refusal);
    }
    let (index, level) = two_numbers(tokens)?;
    let castle_id = chamberlain_castle_id(ctx.npc_id)?;
    let current = trap_upgrade_level(ctx.world, castle_id, index);
    if current >= level {
        return Some(
            ctx.get_htm("chamberlain-19.html")
                .replace("%dmglevel%", &current.to_string()),
        );
    }
    let price = trap_price(ctx, level);
    // A level off the price table prices at 0 and must be refused, or it is
    // free.
    if price <= 0 || ctx.quest_items_count(ADENA_ID) < price {
        return Some("chamberlain-09.html".to_string());
    }
    ctx.take_items(ADENA_ID, price);
    set_trap_upgrade(ctx.world, castle_id, index, level);
    Some("chamberlain-20.html".to_string())
}

fn trap_price(ctx: &QuestCtx, level: i32) -> i64 {
    match level {
        1..=4 => ctx.world.cfg.feature.trap_upgrade_price[(level - 1).to_usize()],
        _ => 0,
    }
}

/// `None` for a level the pages do not offer: the link can name any level, and
/// the level is the percent given back.
fn function_fee(ctx: &QuestCtx, func: i32, level: i32) -> Option<i64> {
    let f = &ctx.world.cfg.feature;
    let (levels, fees) = match func {
        FUNC_RESTORE_EXP => ([45, 50], f.cs_expreg_fee),
        FUNC_RESTORE_HP => ([300, 400], f.cs_hpreg_fee),
        FUNC_RESTORE_MP => ([40, 50], f.cs_mpreg_fee),
        FUNC_SUPPORT => ([5, 8], f.cs_support_fee),
        FUNC_TELEPORT => ([1, 2], f.cs_tele_fee),
        _ => return None,
    };
    let place = levels.iter().position(|&l| l == level)?;
    Some(fees[place])
}

/// The rental period in ms.
fn function_ratio(ctx: &QuestCtx, func: i32) -> i64 {
    let f = &ctx.world.cfg.feature;
    match func {
        FUNC_RESTORE_EXP => f.cs_expreg_fee_ratio,
        FUNC_RESTORE_HP => f.cs_hpreg_fee_ratio,
        FUNC_RESTORE_MP => f.cs_mpreg_fee_ratio,
        FUNC_SUPPORT => f.cs_support_fee_ratio,
        FUNC_TELEPORT => f.cs_tele_fee_ratio,
        _ => 0,
    }
}

fn func_replace(ctx: &QuestCtx, html: &str, func: i32, tag: &str) -> String {
    let castle_id = chamberlain_castle_id(ctx.npc_id).unwrap_or(0);
    match castle_function(ctx.world, castle_id, func) {
        None => html
            .replace(&format!("%{tag}Depth%"), "<fstring>4</fstring>")
            .replace(&format!("%{tag}Cost%"), "")
            .replace(&format!("%{tag}Expire%"), "<fstring>4</fstring>")
            .replace(&format!("%{tag}Reset%"), ""),
        Some(f) => {
            let fstring = if func == FUNC_SUPPORT || func == FUNC_TELEPORT {
                "9"
            } else {
                "10"
            };
            let (day, month, year) = commons::util::date_parts(f.end_time);
            html.replace(
                &format!("%{tag}Depth%"),
                &format!("<fstring p1=\"{}\">{fstring}</fstring>", f.level),
            )
            .replace(
                &format!("%{tag}Cost%"),
                &format!(
                    "<fstring p1=\"{}\" p2=\"{}\">6</fstring>",
                    f.lease,
                    f.rate_ms / 86_400_000
                ),
            )
            .replace(
                &format!("%{tag}Expire%"),
                &format!("<fstring p1=\"{day}\" p2=\"{month}\" p3=\"{year}\">5</fstring>"),
            )
            .replace(
                &format!("%{tag}Reset%"),
                &format!(
                    "[<a action=\"bypass -h Script CastleChamberlain {tag} 0\">Deactivate</a>]"
                ),
            )
        }
    }
}

fn recovery_page(ctx: &mut QuestCtx) -> String {
    let functions = [
        (FUNC_RESTORE_HP, "HP"),
        (FUNC_RESTORE_MP, "MP"),
        (FUNC_RESTORE_EXP, "XP"),
    ];
    deco_page(ctx, "castledeco-AR01.html", &functions)
}

fn other_page(ctx: &mut QuestCtx) -> String {
    let functions = [(FUNC_TELEPORT, "TP"), (FUNC_SUPPORT, "BF")];
    deco_page(ctx, "castledeco-AE01.html", &functions)
}

fn deco_page(ctx: &mut QuestCtx, page: &str, functions: &[(i32, &str)]) -> String {
    if !set_func_access(ctx) {
        return "chamberlain-21.html".to_string();
    }
    let mut html = ctx.get_htm(page);
    for &(function, tag) in functions {
        html = func_replace(ctx, &html, function, tag);
    }
    html
}

fn func_confirm(ctx: &mut QuestCtx, func: i32, level: i32) -> Option<String> {
    if !set_func_access(ctx) {
        return Some("chamberlain-21.html".to_string());
    }
    let castle_id = chamberlain_castle_id(ctx.npc_id)?;
    let fstring = if func == FUNC_TELEPORT { "9" } else { "10" };
    if level == 0 {
        return Some(
            ctx.get_htm("castleresetdeco.html")
                .replace("%AgitDecoSubmit%", &func.to_string()),
        );
    }
    let fee = function_fee(ctx, func, level)?;
    if castle_function(ctx.world, castle_id, func).is_some_and(|f| f.level == level) {
        return Some(ctx.get_htm("castledecoalreadyset.html").replace(
            "%AgitDecoEffect%",
            &format!("<fstring p1=\"{level}\">{fstring}</fstring>"),
        ));
    }
    Some(
        ctx.get_htm(&format!("castledeco-0{func}.html"))
            .replace(
                "%AgitDecoCost%",
                &format!(
                    "<fstring p1=\"{}\" p2=\"{}\">6</fstring>",
                    fee,
                    function_ratio(ctx, func) / 86_400_000
                ),
            )
            .replace(
                "%AgitDecoEffect%",
                &format!("<fstring p1=\"{level}\">{fstring}</fstring>"),
            )
            .replace("%AgitDecoSubmit%", &format!("{func} {level}")),
    )
}

fn set_func<'a>(ctx: &mut QuestCtx, tokens: &mut impl Iterator<Item = &'a str>) -> Option<String> {
    if !set_func_access(ctx) {
        return Some("chamberlain-21.html".to_string());
    }
    let (func, level) = two_numbers(tokens)?;
    let castle_id = chamberlain_castle_id(ctx.npc_id)?;
    if level == 0 {
        remove_castle_function(ctx.world, castle_id, func);
        return None;
    }
    let lease = function_fee(ctx, func, level)?;
    // `take_items` takes whatever there is, so the adena must be taken
    // all-or-nothing, or a short purse buys for less.
    if lease > 0 {
        if ctx.quest_items_count(ADENA_ID) < lease {
            crate::game_loop::helpers::send_sm_bare_to_client(
                ctx.world,
                ctx.client_id,
                sm_ids::YOU_DO_NOT_HAVE_ENOUGH_ADENA,
            );
            return Some("chamberlain-09.html".to_string());
        }
        if !ctx.take_items(ADENA_ID, lease) {
            return Some("chamberlain-09.html".to_string());
        }
    }
    let ratio = function_ratio(ctx, func);
    update_castle_function(ctx.world, castle_id, func, level, lease, ratio);
    None
}

fn functions_page(ctx: &mut QuestCtx) -> Option<String> {
    if !use_func_access(ctx) {
        return Some("chamberlain-21.html".to_string());
    }
    let castle_id = chamberlain_castle_id(ctx.npc_id)?;
    let depth = |func: i32| {
        castle_function(ctx.world, castle_id, func)
            .map_or_else(|| "0".to_string(), |f| f.level.to_string())
    };
    Some(
        ctx.get_htm("castledecofunction.html")
            .replace("%HPDepth%", &depth(FUNC_RESTORE_HP))
            .replace("%MPDepth%", &depth(FUNC_RESTORE_MP))
            .replace("%XPDepth%", &depth(FUNC_RESTORE_EXP)),
    )
}

fn teleport(ctx: &mut QuestCtx) -> Option<String> {
    if !use_func_access(ctx) {
        return Some("chamberlain-21.html".to_string());
    }
    let castle_id = chamberlain_castle_id(ctx.npc_id)?;
    let Some(func) = castle_function(ctx.world, castle_id, FUNC_TELEPORT) else {
        return Some("castlefuncdisabled.html".to_string());
    };
    let (client_id, player, npc) = (ctx.client_id, ctx.player, ctx.npc);
    crate::game_loop::npc::teleporter::show_teleport_list(
        ctx.world,
        client_id,
        player,
        npc,
        &format!("tel{}", func.level),
        "Script CastleChamberlain goto",
    );
    None
}

/// Re-check that the rented level still matches the list the button came from.
fn goto_teleport<'a>(
    ctx: &mut QuestCtx,
    tokens: &mut impl Iterator<Item = &'a str>,
) -> Option<String> {
    let args: Vec<&str> = tokens.collect();
    if !use_func_access(ctx) || args.len() < 2 {
        return Some("chamberlain-21.html".to_string());
    }
    let castle_id = chamberlain_castle_id(ctx.npc_id)?;
    let Some(func) = castle_function(ctx.world, castle_id, FUNC_TELEPORT) else {
        return Some("castlefuncdisabled.html".to_string());
    };
    let list_id = args[0];
    let loc = args[1].parse::<usize>().ok();
    let func_lvl = list_id.get(3..).and_then(|s| s.parse::<i32>().ok());
    if func_lvl == Some(func.level) {
        let (client_id, player, npc) = (ctx.client_id, ctx.player, ctx.npc);
        crate::game_loop::npc::teleporter::do_teleport(
            ctx.world, client_id, player, npc, list_id, loc,
        );
    }
    None
}

fn buffer_page(ctx: &mut QuestCtx) -> Option<String> {
    if !use_func_access(ctx) {
        return Some("chamberlain-21.html".to_string());
    }
    let castle_id = chamberlain_castle_id(ctx.npc_id)?;
    let Some(func) = castle_function(ctx.world, castle_id, FUNC_SUPPORT) else {
        return Some("castlefuncdisabled.html".to_string());
    };
    Some(
        ctx.get_htm(&format!("castlebuff-0{}.html", func.level))
            .replace("%MPLeft%", &npc_mp(ctx).to_i32().to_string()),
    )
}

fn cast_buff<'a>(ctx: &mut QuestCtx, tokens: &mut impl Iterator<Item = &'a str>) -> Option<String> {
    if !use_func_access(ctx) {
        return Some("chamberlain-21.html".to_string());
    }
    let castle_id = chamberlain_castle_id(ctx.npc_id)?;
    if castle_function(ctx.world, castle_id, FUNC_SUPPORT).is_none() {
        return Some("castlefuncdisabled.html".to_string());
    }
    let index = tokens.next()?.parse::<usize>().ok()?;
    let &(skill_id, skill_lvl) = BUFFS.get(index)?;
    let cost = ctx
        .world
        .data
        .skill_data
        .get(skill_id, skill_lvl)
        .map_or(0.0, |sk| f64::from(sk.mp_consume + sk.mp_initial_consume));
    let file = if cost < npc_mp(ctx) {
        let (npc, player) = (ctx.npc, ctx.player);
        crate::game_loop::npc::cast::cast_from_npc(ctx.world, npc, player, (skill_id, skill_lvl));
        crate::game_loop::helpers::spend_mp(ctx.world, npc, cost);
        "castleafterbuff.html"
    } else {
        "castlenotenoughmp.html"
    };
    Some(
        ctx.get_htm(file)
            .replace("%MPLeft%", &npc_mp(ctx).to_i32().to_string()),
    )
}

fn npc_mp(ctx: &QuestCtx) -> f64 {
    crate::game_loop::combat::vitals_of(ctx.world, ctx.npc).map_or(0.0, |v| v.cur_mp)
}

fn list_siege_clans(ctx: &mut QuestCtx) -> Option<String> {
    if !(is_owner(ctx) && ctx.has_clan_privilege(CS_MANAGE_SIEGE)) {
        return Some("chamberlain-21.html".to_string());
    }
    let castle_id = chamberlain_castle_id(ctx.npc_id)?;
    let (client_id, player) = (ctx.client_id, ctx.player);
    crate::game_loop::siege::list_register_clan(ctx.world, client_id, player, castle_id);
    None
}

fn products(ctx: &mut QuestCtx) -> String {
    if !use_func_access(ctx) {
        return "chamberlain-21.html".to_string();
    }
    ctx.get_htm("chamberlain-22.html")
        .replace("%npcId%", &ctx.npc_id.to_string())
}

fn buy<'a>(ctx: &mut QuestCtx, tokens: &mut impl Iterator<Item = &'a str>) -> Option<String> {
    if !use_func_access(ctx) {
        return Some("chamberlain-21.html".to_string());
    }
    let list_id = tokens.next()?.parse::<i32>().ok()?;
    let (client_id, player, npc) = (ctx.client_id, ctx.player, ctx.npc);
    crate::game_loop::commerce::shop::show_buy_window_taxed(
        ctx.world, client_id, player, npc, list_id, true,
    );
    None
}

fn give_cloak(ctx: &mut QuestCtx) -> Option<String> {
    if siege_in_progress(ctx) {
        return Some("chamberlain-08.html".to_string());
    }
    if !is_my_lord(ctx) {
        return Some("chamberlain-29.html".to_string());
    }
    let castle_id = chamberlain_castle_id(ctx.npc_id)?;
    let dark = ctx
        .world
        .castles
        .iter()
        .find(|c| c.id == castle_id)
        .is_some_and(|c| c.side == CastleSide::Dark);
    let cloak = if dark {
        LORD_CLOAK_OF_DARK
    } else {
        LORD_CLOAK_OF_LIGHT
    };
    if ctx.quest_items_count(cloak) > 0 {
        return Some("chamberlain-03.html".to_string());
    }
    ctx.give_items(cloak, 1);
    None
}

fn give_crown(ctx: &mut QuestCtx) -> Option<String> {
    if siege_in_progress(ctx) {
        return Some("chamberlain-08.html".to_string());
    }
    if !is_my_lord(ctx) {
        return Some("chamberlain-21.html".to_string());
    }
    if ctx.quest_items_count(CROWN) > 0 {
        return Some("chamberlain-24.html".to_string());
    }
    let castle_id = chamberlain_castle_id(ctx.npc_id)?;
    let name = ctx
        .world
        .objects
        .get_component::<Player>(&ctx.player)
        .map_or_default(|p| p.name.clone());
    let html = ctx
        .get_htm("chamberlain-25.html")
        .replace("%owner_name%", &name)
        .replace("%feud_name%", &(1_001_000 + castle_id).to_string());
    ctx.give_items(CROWN, 1);
    Some(html)
}

fn is_my_lord(ctx: &QuestCtx) -> bool {
    let Some(p) = ctx.world.objects.get_component::<Player>(&ctx.player) else {
        return false;
    };
    let Some(castle_id) = chamberlain_castle_id(ctx.npc_id) else {
        return false;
    };
    ctx.world
        .clans
        .get(&p.clan_id)
        .is_some_and(|c| c.leader_id == ctx.player && c.castle_id == castle_id)
}

fn set_func_access(ctx: &QuestCtx) -> bool {
    is_owner(ctx) && ctx.has_clan_privilege(CS_SET_FUNCTIONS)
}

fn use_func_access(ctx: &QuestCtx) -> bool {
    is_owner(ctx) && ctx.has_clan_privilege(CS_USE_FUNCTIONS)
}

fn siege_in_progress(ctx: &QuestCtx) -> bool {
    chamberlain_castle_id(ctx.npc_id)
        .and_then(|id| ctx.world.sieges.get(&id))
        .is_some_and(|s| s.in_progress)
}

fn castle_name(ctx: &QuestCtx) -> String {
    chamberlain_castle_id(ctx.npc_id)
        .and_then(|id| ctx.world.castle(id))
        .map_or_default(|c| c.name.clone())
}

/// GMs count as owners.
fn is_owner(ctx: &QuestCtx) -> bool {
    let Some(player) = ctx.world.objects.get_component::<Player>(&ctx.player) else {
        return false;
    };
    if player.is_gm(&ctx.world.data) {
        return true;
    }
    let Some(castle_id) = chamberlain_castle_id(ctx.npc_id) else {
        return false;
    };
    player.clan_id != 0 && castle_owner_clan_id(ctx.world, castle_id) == Some(player.clan_id)
}

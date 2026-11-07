//! Port of `handlers/bypasshandlers/NpcViewMod` — the shift-click NPC info
//! window (`AltGameViewNpc`). Java routes a non-GM shift-click on an NPC
//! through `Action` case 1 → `Npc.onActionShift` → `NpcActionShift`, whose
//! `ALT_GAME_VIEWNPC` branch calls `NpcViewMod.sendNpcView`; the info window's
//! "Show Drop" button then bypasses back here (`bypass NpcViewMod dropList
//! DROP <objId> [page]`). Entry points: [`send_npc_view`] (the window) and
//! [`handle_npc_view_bypass`] (the button router).
//!
//! The **GM** branch of `NpcActionShift` (the admin `npcinfo.htm` window) is
//! the sibling [`admin::npc_info`](npc_info); `handle_action`
//! picks between the two exactly like Java's `isGM()` test.
//!
//! All four verbs are handled: `view` (Info.htm), `skills` (Skills.htm),
//! `aggrolist` (AggroList.htm) and `dropList`. Essence's `dropList` ignores
//! its scope token and opens the client drop window (`ExMonsterDropList`,
//! [`send_monster_drop_list`]) with the Drop and Spoil tabs, which is also
//! what `Say2`'s `UI_EVENT=SHOWDROPLIST` sends; the page argument is gone.
//!
//! Info/Skills/AggroList go out as `new NpcHtmlMessage()` — the **no-arg**
//! ctor, i.e. npcObjId `0`, not the NPC's object id.
//!
//! Quirks kept: the respawn line multiplies every NPC's delay by the *raid*
//! respawn multipliers, and the info window's single "Show Drop" button
//! appears when any of the three lists exists, spoil included.

use crate::data::npc_data::{DropHolder, NpcTemplate};
use crate::game_loop::combat::target;
use crate::game_loop::helpers::send_to_client;
use crate::model::stats::{Element, Stat};
use crate::network::server_packets;
use crate::world::World;

/// `NpcViewMod.sendNpcView`: the `data/html/mods/NpcView/Info.htm` window —
/// name, HP/MP gauges, respawn, the combat-stat block and the attribute
/// block. The caller has already set the player's target, matching
/// `NpcActionShift`.
pub(crate) fn send_npc_view(world: &World, client_id: u32, npc_object_id: i32) {
    use crate::model::components::stats::{Speeds, Vitals};
    let Some(npc) = world
        .objects
        .get_component::<crate::model::npc::Npc>(&npc_object_id)
    else {
        return;
    };
    let Some(t) = npc.template(world) else { return };
    let (Some(vitals), Some(speeds), Some(stats)) = (
        world.objects.get_component::<Vitals>(&npc_object_id),
        world.objects.get_component::<Speeds>(&npc_object_id),
        world
            .objects
            .get_component::<crate::model::components::stats::CombatStats>(&npc_object_id),
    ) else {
        return;
    };

    // Java `NpcHtmlMessage.setFile`: a missing file still sends the packet
    // (empty content, logged) — mirror `show_chat_window`'s stub fallback so
    // the window always opens even when the datapack html is absent.
    let mut html = crate::data::htm_cache::read_htm_for_client(
        world,
        client_id,
        format!("{}data/html/mods/NpcView/Info.htm", world.data.root),
    )
    .unwrap_or_else(|| "<html><body>NPC Info<br>%name%</body></html>".to_string());

    let mut set = |needle: &str, value: &str| html = html.replace(needle, value);
    set("%name%", &t.name);
    set(
        "%hpGauge%",
        &gauge(
            250,
            vitals.cur_hp as i64,
            vitals.max_hp as i64,
            GaugeKind::Hp,
        ),
    );
    set(
        "%mpGauge%",
        &gauge(
            250,
            vitals.cur_mp as i64,
            vitals.max_mp as i64,
            GaugeKind::Mp,
        ),
    );
    set("%respawn%", &respawn_text(world, npc));
    set("%atktype%", &attack_type_name(world, t));
    set("%atkrange%", &stats.atk_range.to_string());
    set("%patk%", &(stats.p_atk as i64).to_string());
    set("%pdef%", &(stats.p_def as i64).to_string());
    set("%matk%", &(stats.m_atk as i64).to_string());
    set("%mdef%", &(stats.m_def as i64).to_string());
    set("%atkspd%", &stats.p_atk_spd.to_string());
    set("%castspd%", &stats.m_atk_spd.to_string());
    set("%critrate%", &(stats.crit_hit as i64).to_string());
    set("%evasion%", &stats.evasion.to_string());
    set("%accuracy%", &stats.accuracy.to_string());
    set("%speed%", &(speeds.move_speed() as i64).to_string());
    let element_value = |el: Element, defence: bool| {
        (crate::game_loop::skills::effects::damage::element_stat(world, npc_object_id, el, defence)
            as i32)
            .to_string()
    };
    let attack = attack_element(world, npc_object_id);
    set("%attributeatktype%", attack.map_or("NONE", element_name));
    set(
        "%attributeatkvalue%",
        &attack.map_or_else(|| "0".to_string(), |el| element_value(el, false)),
    );
    set("%attributefire%", &element_value(Element::Fire, true));
    set("%attributewater%", &element_value(Element::Water, true));
    set("%attributewind%", &element_value(Element::Wind, true));
    set("%attributeearth%", &element_value(Element::Earth, true));
    set("%attributedark%", &element_value(Element::Dark, true));
    set("%attributeholy%", &element_value(Element::Holy, true));
    set("%dropListButtons%", &drop_list_buttons(t, npc_object_id));

    // Java `new NpcHtmlMessage()` — the **no-arg** ctor, so the window carries
    // npcObjId 0 and its bypasses are not bound to the NPC (Java's
    // `HtmlActionCache` origin). All three NpcViewMod pages do this.
    send_to_client(world, client_id, server_packets::npc_html_message(0, &html));
}

/// `bypass NpcViewMod <verb> …` router — the `Info.htm` buttons *and* the
/// admin `npcinfo.htm` ones (`view`/`skills`/`aggrolist`). Java's `view`,
/// `skills` and `aggrolist` all take an optional object id and fall back to
/// the player's current target; `dropList` requires its two arguments.
pub(crate) fn handle_npc_view_bypass(world: &World, client_id: u32, object_id: i32, command: &str) {
    let mut it = command.split_whitespace();
    it.next(); // "NpcViewMod"
    let Some(verb) = it.next() else { return };
    let verb = verb.to_ascii_lowercase();
    if verb == "droplist" {
        // `dropList <type> <objId>`: Java bails when fewer than two tokens
        // follow, then skips the type — "The client drop window shows drop
        // and spoil in its own tabs."
        if it.clone().count() < 2 {
            return;
        }
        it.next();
        let Some(npc_object_id) = it.next().and_then(|s| s.parse::<i32>().ok()) else {
            return;
        };
        if world
            .objects
            .has_component::<crate::model::npc::Npc>(&npc_object_id)
        {
            send_monster_drop_list(world, client_id, object_id, npc_object_id);
        }
        return;
    }
    // The shared `target = <objId argument> else player.getTarget()` prologue.
    // A non-NPC target (or a stale id) is Java's `npc == null` → drop.
    let Some(npc_object_id) = it
        .next()
        .and_then(|s| s.parse::<i32>().ok())
        .or_else(|| target::current(world, object_id))
        .filter(|id| world.objects.has_component::<crate::model::npc::Npc>(id))
    else {
        return;
    };
    match verb.as_str() {
        "view" => send_npc_view(world, client_id, npc_object_id),
        "skills" => send_npc_skill_view(world, client_id, npc_object_id),
        "aggrolist" => send_aggro_list_view(world, client_id, npc_object_id),
        _ => {}
    }
}

/// `NpcViewMod.sendNpcSkillView` — `data/html/mods/NpcView/Skills.htm`, one
/// icon/name/id/level row per skill the NPC carries. Java reads
/// `npc.getSkills()`, which the `Creature` ctor filled from the template's
/// `<skillList>`, so the template list is the same set.
fn send_npc_skill_view(world: &World, client_id: u32, npc_object_id: i32) {
    let Some(npc) = world
        .objects
        .get_component::<crate::model::npc::Npc>(&npc_object_id)
    else {
        return;
    };
    let Some(t) = npc.template(world) else { return };

    let mut rows = String::new();
    for &(skill_id, level) in &t.skill_list {
        // An id/level the skill parser didn't produce is simply absent from
        // Java's map too (`addSkill` of a null skill is a no-op).
        let Some(skill) = world.data.skill_data.get(skill_id, level) else {
            continue;
        };
        rows.push_str(&format!(
            "<table width=277 height=32 cellspacing=0 background=\"L2UI_CT1.Windows.Windows_DF_TooltipBG\">\
             <tr><td width=32><img src=\"{}\" width=32 height=32></td>\
             <td width=110>{}</td>\
             <td width=45 align=center>{}</td>\
             <td width=35 align=center>{}</td></tr></table>",
            skill.icon, skill.name, skill.id, skill.level
        ));
    }

    let html = read_view_htm(world, client_id, "Skills.htm")
        .replace("%skills%", &rows)
        .replace("%npc_name%", &t.name)
        .replace("%npcId%", &t.id.to_string());
    send_to_client(world, client_id, server_packets::npc_html_message(0, &html));
}

/// `NpcViewMod.sendAggroListView` — `data/html/mods/NpcView/AggroList.htm`,
/// one name/hate/damage row per aggro entry. Java guards on `isAttackable()`,
/// so a non-Attackable NPC shows an empty list rather than no page.
fn send_aggro_list_view(world: &World, client_id: u32, npc_object_id: i32) {
    let Some(npc) = world
        .objects
        .get_component::<crate::model::npc::Npc>(&npc_object_id)
    else {
        return;
    };
    let Some(t) = npc.template(world) else { return };

    let mut rows = String::new();
    if t.is_attackable_class()
        && let Some(aggro) = world
            .objects
            .get_component::<crate::model::npc::AggroList>(&npc_object_id)
    {
        for (attacker_oid, info) in &aggro.0 {
            // Java prints "NULL" for an attacker reference that has gone away
            // (`a.getAttacker() != null ? … : "NULL"`); ours is an object id,
            // so a despawned/logged-out attacker is the same case.
            let name = attacker_name(world, *attacker_oid).unwrap_or_else(|| "NULL".to_string());
            rows.push_str(&format!(
                "<table width=277 height=32 cellspacing=0 background=\"L2UI_CT1.Windows.Windows_DF_TooltipBG\">\
                 <tr><td width=110>{name}</td>\
                 <td width=60 align=center>{}</td>\
                 <td width=60 align=center>{}</td></tr></table>",
                info.hate as i64, info.damage as i64
            ));
        }
    }

    let html = read_view_htm(world, client_id, "AggroList.htm")
        .replace("%aggrolist%", &rows)
        .replace("%npc_name%", &t.name)
        .replace("%npcId%", &t.id.to_string())
        // The Refresh button re-issues the bypass, so this one *is* the
        // object id, not the template id.
        .replace("%objid%", &npc_object_id.to_string());
    send_to_client(world, client_id, server_packets::npc_html_message(0, &html));
}

/// A player's name, else an NPC's template name — whatever holds the aggro.
fn attacker_name(world: &World, object_id: i32) -> Option<String> {
    if let Some(p) = world
        .objects
        .get_component::<crate::model::Player>(&object_id)
    {
        return Some(p.name.clone());
    }
    let npc = world
        .objects
        .get_component::<crate::model::npc::Npc>(&object_id)?;
    Some(npc.template(world)?.name.clone())
}

/// One of the three `data/html/mods/NpcView/*` files. Java's `setFile` sends
/// the packet even when the file is missing (logged, empty body); mirror the
/// stub fallback the info window already used so a window always opens.
fn read_view_htm(world: &World, client_id: u32, file: &str) -> String {
    crate::data::htm_cache::read_htm_for_client(
        world,
        client_id,
        format!("{}data/html/mods/NpcView/{file}", world.data.root),
    )
    .unwrap_or_else(|| format!("<html><body>{file}<br>%npc_name%</body></html>"))
}

/// `NpcViewMod.getDropListButtons`: one "Show Drop" button whenever the NPC
/// has death drops, drop groups or a spoil list.
fn drop_list_buttons(t: &NpcTemplate, npc_object_id: i32) -> String {
    if t.drop_list_death.is_empty() && t.drop_groups.is_empty() && t.drop_list_spoil.is_empty() {
        return String::new();
    }
    format!(
        "<table width=275 cellpadding=0 cellspacing=0><tr>\
         <td align=center><button value=\"Show Drop\" width=100 height=25 \
         action=\"bypass NpcViewMod dropList DROP {npc_object_id}\" \
         back=\"L2UI_CT1.Button_DF_Calculator_Down\" fore=\"L2UI_CT1.Button_DF_Calculator\"></td>\
         </tr></table>"
    )
}

/// `CreatureStat.getAttackElement` for an NPC (no weapon instance): the first
/// element whose `(int)` attack power beats every earlier one, `NONE` when all
/// are 0.
fn attack_element(world: &World, npc_object_id: i32) -> Option<Element> {
    let mut best = None;
    let mut best_value = 0;
    for el in Element::ALL {
        let v = crate::game_loop::skills::effects::damage::element_stat(
            world,
            npc_object_id,
            el,
            false,
        ) as i32;
        if v > best_value {
            best = Some(el);
            best_value = v;
        }
    }
    best
}

/// `AttributeType.name()`.
fn element_name(el: Element) -> &'static str {
    match el {
        Element::Fire => "FIRE",
        Element::Water => "WATER",
        Element::Wind => "WIND",
        Element::Earth => "EARTH",
        Element::Holy => "HOLY",
        Element::Dark => "DARK",
    }
}

/// `NpcDropListUtil.getDropList`: the spoil list, or the death drops followed
/// by every group's drops with the group chance folded in (`chance / 100`),
/// sorted by item id (a stable sort, so equal ids keep that order).
pub(crate) fn drop_list(t: &NpcTemplate, spoil: bool) -> Vec<DropHolder> {
    let mut list = if spoil {
        t.drop_list_spoil.clone()
    } else {
        let mut list = t.drop_list_death.clone();
        for group in &t.drop_groups {
            let group_chance = group.chance / 100.0;
            for d in &group.items {
                list.push(DropHolder {
                    item_id: d.item_id,
                    min: d.min,
                    max: d.max,
                    chance: d.chance * group_chance,
                });
            }
        }
        list
    };
    list.sort_by_key(|d| d.item_id);
    list
}

/// `NpcDropListUtil.getDropRates`: the chance and amount multipliers `player`
/// sees on one line — the config rates (per-item, herb, raid or death; the
/// spoil pair for spoil), the premium rates, then the player's drop-bonus
/// stats. `BONUS_DROP_AMOUNT` and `BONUS_SPOIL_RATE` are read in Java too, but
/// no skill on this dist writes either, so both are 1. The death branch caps
/// a per-item adena chance at 100 before the other factors.
pub(crate) fn drop_rates(
    world: &World,
    player: i32,
    is_raid: bool,
    spoil: bool,
    item_id: i32,
    herb: bool,
) -> (f64, f64) {
    use crate::data::item_data::{ADENA_ID, LCOIN_ID};
    use crate::game_loop::combat::death::{PremiumDropRate, premium_drop_mult};
    let rates = &world.cfg.rates;
    let premium = world.cfg.premium.enabled
        && crate::game_loop::admin::premium::has_premium_status(world, player);
    let mul = |stat| crate::game_loop::helpers::stat_mul(world, player, stat);
    if spoil {
        let (mut chance, mut amount) = (
            rates.spoil_drop_chance_multiplier,
            rates.spoil_drop_amount_multiplier,
        );
        if premium {
            chance *= world.cfg.premium.rate_spoil_chance;
            amount *= world.cfg.premium.rate_spoil_amount;
        }
        return (chance, amount);
    }
    let mut chance = 1.0;
    if let Some(&by_id) = rates.drop_chance_by_id.get(&item_id) {
        chance *= by_id;
        if item_id == ADENA_ID && chance > 100.0 {
            chance = 100.0;
        }
    } else if herb {
        chance *= rates.herb_drop_chance_multiplier;
    } else if is_raid {
        chance *= rates.raid_drop_chance_multiplier;
    } else {
        chance *= rates.death_drop_chance_multiplier;
    }
    let mut amount = 1.0;
    if let Some(&by_id) = rates.drop_amount_by_id.get(&item_id) {
        amount *= by_id;
    } else if herb {
        amount *= rates.herb_drop_amount_multiplier;
    } else if is_raid {
        amount *= rates.raid_drop_amount_multiplier;
    } else {
        amount *= rates.death_drop_amount_multiplier;
    }
    if premium {
        chance *= premium_drop_mult(world, item_id, is_raid, PremiumDropRate::Chance);
        amount *= premium_drop_mult(world, item_id, is_raid, PremiumDropRate::Amount);
    }
    if item_id == ADENA_ID {
        amount *= mul(Stat::BonusDropAdena);
    }
    chance *= mul(Stat::BonusDropRate);
    if item_id == LCOIN_ID {
        chance *= mul(Stat::BonusDropRateLcoin);
    }
    (chance, amount)
}

/// `NpcDropListUtil.sendMonsterDropList`: the client drop window for
/// `npc_object_id`, its Drop tab then its Spoil tab, each line at `player`'s
/// rates. A line whose item has no template, or whose rate comes to exactly
/// 0, is left out; the chance is capped at 100 and the amounts truncated.
pub(crate) fn send_monster_drop_list(
    world: &World,
    client_id: u32,
    player: i32,
    npc_object_id: i32,
) {
    use server_packets::{MONSTER_DROP_TAB_DROP, MONSTER_DROP_TAB_SPOIL, MonsterDropRow};
    let Some(npc) = world
        .objects
        .get_component::<crate::model::npc::Npc>(&npc_object_id)
    else {
        return;
    };
    let Some(t) = npc.template(world) else { return };
    let mut rows = Vec::new();
    for (spoil, tab) in [
        (false, MONSTER_DROP_TAB_DROP),
        (true, MONSTER_DROP_TAB_SPOIL),
    ] {
        for d in drop_list(t, spoil) {
            let Some(item) = world.data.item_data.get(d.item_id) else {
                continue;
            };
            let (chance, amount) = drop_rates(
                world,
                player,
                t.is_raid(),
                spoil,
                d.item_id,
                item.ex_immediate_effect,
            );
            if chance == 0.0 {
                continue;
            }
            rows.push(MonsterDropRow {
                tab,
                item_id: d.item_id,
                min: (d.min as f64 * amount) as i64,
                max: (d.max as f64 * amount) as i64,
                chance: (d.chance * chance).min(100.0),
            });
        }
    }
    send_to_client(
        world,
        client_id,
        server_packets::ex_monster_drop_list(t.id, &rows),
    );
}

/// `Creature.getAttackType`: the equipped weapon's type, else `FIST`,
/// formatted like Java `CommonUtil.capitalizeFirst(name.toLowerCase())`.
pub(in crate::game_loop) fn attack_type_name(world: &World, t: &NpcTemplate) -> String {
    use crate::data::item_data::kinds::WeaponType;
    let wt = if t.rhand != 0 {
        world.data.item_data.weapon_type(t.rhand)
    } else {
        WeaponType::None
    };
    let wt = if wt == WeaponType::None {
        WeaponType::Fist
    } else {
        wt
    };
    capitalize_first(&format!("{wt:?}").to_ascii_lowercase())
}

fn capitalize_first(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_ascii_uppercase().to_string() + c.as_str(),
        None => String::new(),
    }
}

/// `NpcViewMod.sendNpcView`'s respawn line. `Spawn.setRespawnDelay` keeps
/// `max(1, delay ∓ random)` seconds in ms (0 for no respawn); the unit is the
/// coarsest `TimeUnit` both raw delays convert to exactly, and the delays
/// shown are the raid-multiplied ones, truncated into it.
fn respawn_text(world: &World, npc: &crate::model::npc::Npc) -> String {
    if npc.respawn_secs == 0 {
        return "None".to_string();
    }
    let min_ms = i64::from((npc.respawn_secs - npc.respawn_random_secs).max(1)) * 1000;
    let max_ms = i64::from((npc.respawn_secs + npc.respawn_random_secs).max(1)) * 1000;
    const UNITS: [(i64, &str); 5] = [
        (86_400_000, "Days"),
        (3_600_000, "Hours"),
        (60_000, "Minutes"),
        (1000, "Seconds"),
        (1, "Milliseconds"),
    ];
    let (div, unit) = UNITS
        .into_iter()
        .find(|(u, _)| min_ms % u == 0 && max_ms % u == 0)
        .unwrap_or((1, "Milliseconds"));
    let cfg = &world.cfg.npc;
    let min = (min_ms as f64 * cfg.raid_min_respawn_multiplier) as i64 / div;
    let max = (max_ms as f64 * cfg.raid_max_respawn_multiplier) as i64 / div;
    if min_ms != max_ms {
        format!("{min}-{max} {unit}")
    } else {
        format!("{min} {unit}")
    }
}

pub(crate) enum GaugeKind {
    Hp,
    Mp,
}

/// `HtmlUtil.getGauge` with `displayAsPercentage = false` — a filled bar over a
/// `current / max` label, as `getHpGauge`/`getMpGauge` call it in `sendNpcView`
/// and `DoorShiftClick`. With `max` 0 (a door's MP) Java's fill is
/// `(long) NaN`, so 0, under a `0 / 0` label.
pub(crate) fn gauge(width: i64, current_value: i64, max: i64, kind: GaugeKind) -> String {
    let (bg, fg) = match kind {
        GaugeKind::Hp => (
            "L2UI_CT1.Gauges.Gauge_DF_Large_HP_bg_Center",
            "L2UI_CT1.Gauges.Gauge_DF_Large_HP_Center",
        ),
        GaugeKind::Mp => (
            "L2UI_CT1.Gauges.Gauge_DF_Large_MP_bg_Center",
            "L2UI_CT1.Gauges.Gauge_DF_Large_MP_Center",
        ),
    };
    let image_height = if matches!(kind, GaugeKind::Hp) {
        21
    } else {
        17
    };
    let current = current_value.min(max);
    let fill = if max == 0 {
        0
    } else {
        ((current as f64 / max as f64) * width as f64) as i64
    };
    let td_width = (width - 10) / 2;
    format!(
        "<table width={width} cellpadding=0 cellspacing=0><tr>\
         <td background=\"{bg}\"><img src=\"{fg}\" width={fill} height={image_height}></td></tr>\
         <tr><td align=center><table cellpadding=0 cellspacing=-13><tr><td>\
         <table cellpadding=0 cellspacing=0><tr>\
         <td width={td_width} align=right>{current}</td>\
         <td width=10 align=center>/</td>\
         <td width={td_width}>{max}</td>\
         </tr></table></td></tr></table></td></tr></table>"
    )
}

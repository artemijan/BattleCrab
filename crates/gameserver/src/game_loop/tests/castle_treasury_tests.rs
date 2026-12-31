//! The castle treasury (`Castle.addToTreasury` / `addToTreasuryNoTax`) and the
//! paths that move money through it: merchant/multisell tax inside a `TaxZone`,
//! manor seed sales, and the chamberlain's vault console.

use super::*;
use crate::game_loop::character::inventory;
use commons::number::ToNumber;

use crate::game_loop::commerce::multisell;
use crate::game_loop::commerce::shop;
use crate::game_loop::siege::treasury::{
    add_to_treasury, add_to_treasury_no_tax, castle_function, handle_function_renew,
    npc_tax_castle, tax_percent, trap_upgrade_level, treasury, update_castle_function,
};
use data::item_data::ADENA_ID;
use data::model::castle::{
    Castle, CastleSide, FUNC_RESTORE_HP, FUNC_RESTORE_MP, FUNC_SUPPORT, TaxType,
};
use data::model::components::commerce::ActiveMultisell;
use data::multisell_data::MultisellList;
use data::zone_data::{Zone, ZoneKind};

const GLUDIO: i32 = 1;
const ADEN: i32 = 5;

fn castle(id: i32, name: &str, side: CastleSide) -> Castle {
    Castle {
        side,
        ..castle_row(id, name)
    }
}

/// Gludio + Aden — the vassal/liege pair Java's `addToTreasury` switch names.
fn with_castles(world: &mut World) {
    world.castles = vec![
        castle(GLUDIO, "Gludio", CastleSide::Neutral),
        castle(ADEN, "Aden", CastleSide::Neutral),
    ];
}

/// Give a castle an owner clan (Java `_ownerId > 0`), without touching any
/// player's membership — the treasury only cares that *someone* holds it.
fn own(world: &mut World, castle_id: i32, clan_id: i32) {
    let mut clan = test_clan(clan_id, 0);
    clan.castle_id = castle_id;
    world.clans.insert(clan_id, clan);
}

/// A `castle_id` zone of `kind` over the whole test neighbourhood.
fn insert_castle_zone(world: &mut World, kind: ZoneKind, castle_id: i32) {
    world.data.zone_data.insert(Zone {
        castle_id,
        ..test_zone(kind, test_territory())
    });
}

// ------------------------------------------------------------------- vault

/// **An unowned castle has no vault**: Java returns early on `_ownerId <= 0`,
/// so income aimed at a castle nobody holds is lost. An owned one banks what
/// fits under `MaxAdena` (the overflow branch assigns the ceiling and still
/// reports success) and refuses an overdraw before touching `_treasury`.
/// Every accepted change writes the row (`UPDATE castle SET treasury`), a
/// refused one nothing.
#[test]
fn the_vault_refuses_an_overdraw_clamps_at_the_ceiling_and_writes_each_change() {
    let (mut world, mut db, _link) = quest_test_world();
    with_castles(&mut world);
    assert!(!add_to_treasury_no_tax(&mut world, GLUDIO, 1_000));
    assert_eq!(treasury(&world, GLUDIO), 0, "unowned");

    own(&mut world, GLUDIO, 500);
    drain_db(&mut db);
    let max = world.cfg.character.max_adena;
    for (change, accepted, balance) in [
        (1_000, true, 1_000),
        (-1_001, false, 1_000),
        (-1_000, true, 0),
        (max - 10, true, max - 10),
        (1_000, true, max),
    ] {
        assert_eq!(
            add_to_treasury_no_tax(&mut world, GLUDIO, change),
            accepted,
            "{change}"
        );
        assert_eq!(treasury(&world, GLUDIO), balance, "after {change}");
        let mut writes = Vec::new();
        for command in drain_db(&mut db) {
            if let db::DbCommand::UpdateCastleTreasury {
                castle_id: GLUDIO,
                treasury,
            } = command
            {
                writes.push(treasury);
            }
        }
        let expected = Vec::from_iter(accepted.then_some(balance));
        assert_eq!(writes, expected, "written after {change}");
    }
}

/// **Tax income pays the liege castle first.** Gludio feeds Aden (Java's name
/// `switch`), so a neutral Aden's 15 % takes 150 of a 1000 income and Gludio
/// keeps 850. Java subtracts `adenTax` *outside* the `getOwnerId() > 0` check,
/// so an unowned Aden's cut disappears rather than staying with the vassal —
/// kept verbatim. `addToTreasuryNoTax` bypasses the cascade entirely.
#[test]
fn tax_income_pays_the_liege_castle_even_an_unowned_one() {
    for (aden_owned, cut) in [(true, 150), (false, 0)] {
        let (mut world, ..) = quest_test_world();
        with_castles(&mut world);
        own(&mut world, GLUDIO, 500);
        if aden_owned {
            own(&mut world, ADEN, 501);
        }
        let balances = |world: &World| (treasury(world, GLUDIO), treasury(world, ADEN));
        add_to_treasury(&mut world, GLUDIO, 1_000);
        assert_eq!(
            balances(&world),
            (850, cut),
            "15 % off the top, Aden owned: {aden_owned}"
        );
        add_to_treasury_no_tax(&mut world, GLUDIO, 1_000);
        assert_eq!(
            balances(&world),
            (1_850, cut),
            "the no-tax path skips the liege, Aden owned: {aden_owned}"
        );
    }
}

/// **The tax percent follows the castle's side** (`Feature.ini`: neutral 15,
/// light 0, dark 30), and an unknown castle taxes nothing.
#[test]
fn tax_percent_follows_the_castle_side() {
    let (mut world, ..) = quest_test_world();
    with_castles(&mut world);
    assert_eq!(tax_percent(&world, GLUDIO, TaxType::Buy), 15, "neutral");

    world.castles[0].side = CastleSide::Light;
    assert_eq!(tax_percent(&world, GLUDIO, TaxType::Buy), 0, "light");

    world.castles[0].side = CastleSide::Dark;
    assert_eq!(tax_percent(&world, GLUDIO, TaxType::Buy), 30, "dark");

    assert_eq!(tax_percent(&world, 42, TaxType::Buy), 0, "unknown castle");
}

// ------------------------------------------------------------ merchant tax

/// **A purchase from a merchant inside a tax zone feeds that castle's vault**,
/// through the liege cascade. `shop_world`'s merchant sits at (100, 0, 0) and
/// item 41 costs 100, so at Gludio's neutral 15 %:
///
/// - charged `(long)(100 × 1.15)` = **114** — Java's `(long)` cast truncates,
///   and `100 × 1.15` is `114.99999999999999` in double, so the buyer pays 114
///   rather than the arithmetically expected 115. Quirk kept deliberately.
/// - taxed `(long)(114 × 0.15)` = **17**, of which Aden (Gludio's liege) takes
///   `(long)(17 × 0.15)` = **2** and Gludio keeps **15**.
///
/// The rate comes from the zone the merchant stands in, not from the nearest
/// castle, and off the *side*: ownership only decides whether it is banked, so
/// the buyer pays the same to an unowned castle.
#[test]
fn a_purchase_in_a_tax_zone_feeds_the_treasury() {
    for (label, zone, owned, price, gludio, aden) in [
        ("taxed", true, true, 114, 15, 2),
        ("no tax zone", false, true, 100, 0, 0),
        ("nobody owns the castle", true, false, 114, 0, 0),
    ] {
        let (mut world, _db, _rx) = shop_world();
        with_castles(&mut world);
        if owned {
            own(&mut world, GLUDIO, 500);
            own(&mut world, ADEN, 501);
        }
        if zone {
            insert_castle_zone(&mut world, ZoneKind::Tax, GLUDIO);
        }
        assert_eq!(
            npc_tax_castle(&world, NPC_OID),
            zone.then_some(GLUDIO),
            "{label}"
        );

        world.tick += 20; // past the Transaction flood protector
        shop::handle_request_buy_item(&mut world, 1, &buy_body(3, &[(41, 1)]));

        assert_eq!(adena_of(&world, 3001), 1_000 - price, "{label}: the price");
        assert_eq!(count_of_item(&world, 3001, 41), 1, "{label}: delivered");
        assert_eq!(treasury(&world, GLUDIO), gludio, "{label}: the tax banked");
        assert_eq!(treasury(&world, ADEN), aden, "{label}: the liege's cut");
    }
}

// ----------------------------------------------------------- multisell tax

/// A one-entry list: `adena_cost` adena → one item 41.
fn insert_taxed_multisell(world: &mut World, list_id: i32, adena_cost: i64, apply_taxes: bool) {
    world.data.multisells.insert_for_test(MultisellList {
        apply_taxes,
        ..test_multisell(list_id, -1, &[(&[(ADENA_ID, adena_cost)], (41, 1))])
    });
}

/// **A taxed multisell charges the castle's cut on its adena ingredient and
/// pays it into the vault.** Java rounds here (`Math.round`) instead of
/// truncating like the shop, so 100 adena at Gludio's neutral 15 % costs
/// **115** and the tax is **15** — of which Aden takes 2 and Gludio keeps 13.
/// The remaining 100 is the exchange's own price and simply vanishes: Java
/// banks the tax slice only. A list that doesn't `applyTaxes` is untaxed even
/// inside a tax zone (`getTaxRate()` returns 0).
#[test]
fn a_multisell_feeds_the_treasury_only_when_it_applies_taxes() {
    for (apply_taxes, price, gludio, aden) in [(true, 115, 13, 2), (false, 100, 0, 0)] {
        let label = format!("applyTaxes {apply_taxes}");
        let (mut world, _db, _rx) = shop_world();
        with_castles(&mut world);
        own(&mut world, GLUDIO, 500);
        own(&mut world, ADEN, 501);
        insert_castle_zone(&mut world, ZoneKind::Tax, GLUDIO);
        insert_taxed_multisell(&mut world, 9001, 100, apply_taxes);

        multisell::separate_and_send(&mut world, 1, 3001, Some(NPC_OID), 9001, false);
        assert_eq!(
            world.comp::<ActiveMultisell>(3001).tax_rate,
            0.15,
            "{label}: the window latched the castle's rate"
        );
        multisell::handle_multi_sell_choose(&mut world, 1, &multisell_choose_body(9001, 1, 1));

        assert_eq!(adena_of(&world, 3001), 1_000 - price, "{label}: the price");
        assert_eq!(count_of_item(&world, 3001, 41), 1, "{label}: the product");
        assert_eq!(
            treasury(&world, GLUDIO),
            gludio,
            "{label}: only the tax slice is banked"
        );
        assert_eq!(treasury(&world, ADEN), aden, "{label}: the liege's cut");
    }
}

// ------------------------------------------------------ the chamberlain vault

/// Player 100, holding `adena`, before Gludio's chamberlain (35100, object
/// 701) as the leader of clan 500, which owns Gludio — a leader holds every
/// clan privilege, including `CS_TAXES`.
fn lord_at_chamberlain(adena: i64) -> (World, db::CmdRx, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, mut db, _link) = quest_test_world();
    with_castles(&mut world);
    add_test_npc(&mut world, 701, 35100, "Merchant", 75, 0, 0, 0);
    let mut rx = ingame_player(&mut world, 1, 100, 0, 0, 0);
    own(&mut world, GLUDIO, 500);
    world.clans.get_mut(&500).unwrap().leader_id = 100;
    world.player_mut(100).clan_id = 500;
    if adena > 0 {
        inventory::add_inventory_item(&mut world, 100, ADENA_ID, adena);
    }
    drain(&mut rx);
    drain_db(&mut db);
    (world, db, rx)
}

/// A click on one of the chamberlain's links.
fn chamberlain(world: &mut World, link: &str) {
    event(world, 701, "CastleChamberlain", link);
}

/// The page the chamberlain answers a click on this link with.
#[track_caller]
fn chamberlain_page(
    world: &mut World,
    rx: &mut UnboundedReceiver<bytes::Bytes>,
    link: &str,
) -> String {
    chamberlain(world, link);
    served_html(rx).expect("a page is served")
}

/// **Deposit then withdraw through the chamberlain.** The adena moves both
/// ways, and the vault page shows the balance grouped into thousands
/// (`Util.formatAdena`).
#[test]
fn the_chamberlain_deposits_and_withdraws() {
    let (mut world, _db, mut rx) = lord_at_chamberlain(200_000);

    chamberlain(&mut world, "deposit 150000");
    assert_eq!(treasury(&world, GLUDIO), 150_000, "the vault took it");
    assert_eq!(adena_of(&world, 100), 50_000, "and the player paid it");

    let page = served_html(&mut rx).unwrap_or_default();
    assert!(
        page.contains("CastleChamberlain manage_vault"),
        "the console main page comes back: {page}"
    );

    let page = chamberlain_page(&mut world, &mut rx, "manage_vault");
    assert!(
        page.contains("150,000"),
        "the balance is shown grouped: {page}"
    );

    chamberlain(&mut world, "withdraw 50000");
    assert_eq!(treasury(&world, GLUDIO), 100_000);
    assert_eq!(adena_of(&world, 100), 100_000, "the adena came back");
}

/// The player who pays into the vault is stored first, already without the
/// money, so a crash between the two writes never leaves it with both.
pub(super) fn assert_payer_saved_first(db: &mut db::CmdRx, adena_left: i64) {
    let cmds = drain_db(db);
    let vault = cmds
        .iter()
        .position(|c| matches!(c, db::DbCommand::UpdateCastleTreasury { .. }))
        .expect("the vault is written");
    let saved: Vec<i64> = cmds[..vault]
        .iter()
        .filter_map(|c| match c {
            db::DbCommand::StorePlayer { save } => Some(save),
            _ => None,
        })
        .map(|save| {
            let adena = save.items.iter().filter(|i| i.item_id == ADENA_ID);
            adena.map(|i| i.count).sum()
        })
        .collect();
    assert_eq!(saved, [adena_left]);
}

#[test]
fn a_deposit_leaves_the_purse_before_it_reaches_the_vault() {
    let (mut world, mut db, _rx) = lord_at_chamberlain(200_000);
    chamberlain(&mut world, "deposit 150000");
    assert_payer_saved_first(&mut db, 50_000);
}

/// **An amount the payer does not have moves nothing.** Withdrawing more than
/// the vault holds serves the "not enough balance" page; depositing more than
/// the purse holds is Java's "not enough adena" message.
#[test]
fn the_vault_and_the_purse_refuse_more_than_they_hold() {
    let (mut world, _db, mut rx) = lord_at_chamberlain(100);
    add_to_treasury_no_tax(&mut world, GLUDIO, 1_000);
    drain(&mut rx);

    chamberlain(&mut world, "withdraw 5000");
    let page = served_html(&mut rx).expect("a page is served");
    assert!(
        page.contains("1,000") && page.contains("5,000"),
        "the balance and the request are both shown: {page}"
    );
    assert_eq!(treasury(&world, GLUDIO), 1_000, "nothing left the vault");
    assert_eq!(adena_of(&world, 100), 100, "nothing reached the player");

    chamberlain(&mut world, "deposit 5000");
    assert_eq!(treasury(&world, GLUDIO), 1_000, "the vault is untouched");
    assert_eq!(adena_of(&world, 100), 100, "and so is the purse");
    assert!(
        has_sm(
            &drain(&mut rx),
            server_packets::sm_ids::YOU_DO_NOT_HAVE_ENOUGH_ADENA
        ),
        "the shortfall is reported"
    );
}

/// **The vault is gated on owning *this* castle.** A clan leader who owns Dion
/// gets the refusal page at Gludio's chamberlain, and no adena moves.
#[test]
fn the_vault_gates_on_ownership() {
    let (mut world, _db, mut rx) = lord_at_chamberlain(10_000);
    world.clans.get_mut(&500).unwrap().castle_id = 2; // Dion, not Gludio
    own(&mut world, GLUDIO, 501); // Gludio belongs to someone else

    chamberlain(&mut world, "deposit 5000");

    assert_eq!(treasury(&world, GLUDIO), 0, "a stranger can't deposit");
    assert_eq!(adena_of(&world, 100), 10_000);
    let page = served_html(&mut rx).unwrap_or_default();
    assert!(!page.is_empty(), "the refusal page is served");
}

// ------------------------------------------ the chamberlain console (G24/G26)

/// Renting a castle function: `set_func` takes the lease from the buyer, the
/// renewal task charges the clan warehouse each period, and a warehouse that
/// can't pay loses the function (Java `CastleFunction.FunctionTask`).
#[test]
fn castle_functions_buy_renew_and_lapse() {
    let (mut world, _db, _rx) = lord_at_chamberlain(50_000);

    // Buy HP-regen level 300 (fee 12,000 from Feature.ini defaults).
    chamberlain(&mut world, "set_func 2 300");
    assert_eq!(
        adena_of(&world, 100),
        38_000,
        "the lease came from the buyer"
    );
    let func = castle_function(&world, GLUDIO, FUNC_RESTORE_HP).expect("function active");
    assert_eq!(func.level, 300);

    // The immediate post-purchase run stamps the end time without charging.
    advance_ticks(&mut world, 2);
    let func = castle_function(&world, GLUDIO, FUNC_RESTORE_HP).unwrap();
    assert!(func.end_time > 0, "rental period stamped");

    // A period later the clan warehouse pays…
    world.clans.get_mut(&500).unwrap().warehouse.0.add_item(
        &world.data.item_data,
        9_000_001,
        ADENA_ID,
        20_000,
    );
    handle_function_renew(&mut world, GLUDIO, FUNC_RESTORE_HP, true, func.end_time);
    assert_eq!(
        world.clans[&500].warehouse.0.count_of(ADENA_ID),
        8_000,
        "the renewal charged the warehouse"
    );

    // …and a warehouse that can't pay loses the function.
    let func = castle_function(&world, GLUDIO, FUNC_RESTORE_HP).unwrap();
    handle_function_renew(&mut world, GLUDIO, FUNC_RESTORE_HP, true, func.end_time);
    assert!(
        castle_function(&world, GLUDIO, FUNC_RESTORE_HP).is_none(),
        "the unpaid function lapsed"
    );
}

/// Java `updateFunctions` pays through `destroyItemByItemId` → `reduceAdena`:
/// all or nothing. A purse short of the lease keeps its adena, gets the "not
/// enough adena" message and the refusal page, and no function is rented.
#[test]
fn set_func_with_a_short_purse_takes_nothing() {
    let (mut world, _db, mut rx) = lord_at_chamberlain(5_000);

    // HP regen 300 costs 12,000 (Feature.ini default).
    chamberlain(&mut world, "set_func 2 300");
    let out = drain(&mut rx);
    assert!(has_sm(
        &out,
        server_packets::sm_ids::YOU_DO_NOT_HAVE_ENOUGH_ADENA
    ));
    assert!(
        out.iter().any(|p| decode_npc_html(p).is_some()),
        "the refusal page is served"
    );
    assert_eq!(adena_of(&world, 100), 5_000, "nothing was taken");
    assert!(
        castle_function(&world, GLUDIO, FUNC_RESTORE_HP).is_none(),
        "no function was rented"
    );
}

/// Only the levels on the console's pages are for rent: the level is the percent
/// of regeneration or of the exp given back, and a typed link named any.
#[test]
fn a_function_level_the_console_does_not_offer_is_refused() {
    let (mut world, _db, _rx) = lord_at_chamberlain(5_000_000);
    for link in ["set_func 2 2000000000", "set_func 4 -5", "set_func 99 1"] {
        chamberlain(&mut world, link);
        assert!(world.castle_functions.is_empty(), "{link}");
    }
    assert_eq!(adena_of(&world, 100), 5_000_000, "nothing was taken");
}

/// Java's `goto` gate requires two more tokens; a short bypass gets the
/// refusal page, not the "not activated" one of a function not rented.
#[test]
fn goto_without_a_location_is_refused() {
    let (mut world, _db, mut rx) = lord_at_chamberlain(0);
    let page = chamberlain_page(&mut world, &mut rx, "goto tel1");
    assert!(page.contains("You are not authorized"), "{page}");

    // With both tokens the gate lets him by, and the missing rental answers.
    let page = chamberlain_page(&mut world, &mut rx, "goto tel1 0");
    assert!(page.contains("has not been activated"), "{page}");
}

/// The buffer page is gated on the rented SUPPORT function: disabled page
/// without it, the level's buff menu with it.
#[test]
fn the_buffer_needs_the_rented_support_function() {
    let (mut world, _db, mut rx) = lord_at_chamberlain(100_000);

    chamberlain(&mut world, "buffer");
    let page = served_html(&mut rx).unwrap_or_default();
    assert!(
        page.contains("has not been activated") && !page.contains("cast_buff"),
        "the function-disabled page: {page}"
    );
    assert!(castle_function(&world, GLUDIO, FUNC_SUPPORT).is_none());

    // Rent support level 5 (49,000) and ask again.
    chamberlain(&mut world, "set_func 5 5");
    assert_eq!(adena_of(&world, 100), 51_000);
    chamberlain(&mut world, "buffer");
    let page = served_html(&mut rx).unwrap_or_default();
    assert!(
        page.contains("cast_buff"),
        "the buff menu is served: {page}"
    );
}

/// Trap (flame-tower) upgrades: the confirm pays and stores the level
/// (persisted through a global var), and a level already reached serves the
/// "already at" page instead of charging again.
#[test]
fn trap_upgrade_pays_once_and_remembers_the_level() {
    let (mut world, _db, mut rx) = lord_at_chamberlain(10_000_000);

    chamberlain(&mut world, "upgrade_trap_confirm 0 2");
    assert_eq!(adena_of(&world, 100), 6_000_000, "level 2 costs 4,000,000");
    assert_eq!(trap_upgrade_level(&world, GLUDIO, 0), 2);
    drain(&mut rx);

    // Asking for the same level again charges nothing and serves the
    // "already at this level" page.
    chamberlain(&mut world, "upgrade_trap_confirm 0 2");
    assert_eq!(adena_of(&world, 100), 6_000_000);
    assert!(
        served_html(&mut rx).is_some(),
        "the already-at page is served"
    );
    assert_eq!(trap_upgrade_level(&world, GLUDIO, 0), 2, "level unchanged");
}

/// The regen consumer: HP level 300 → ×3, MP level 40 → ×1.4 (F260).
#[test]
fn the_rented_functions_speed_up_recovery_in_the_castle() {
    let (mut world, _db, _rx) = lord_at_chamberlain(0);
    insert_castle_zone(&mut world, ZoneKind::Castle, GLUDIO);
    for (function, level, lease) in [
        (FUNC_RESTORE_HP, 300, 12_000),
        (FUNC_RESTORE_MP, 40, 45_000),
    ] {
        update_castle_function(&mut world, GLUDIO, function, level, lease, 604_800_000);
    }
    let (hp, mp) = crate::game_loop::stats::regen::residence_regen_mult(&world, 100);
    assert_eq!(hp, 3.0, "300 / 100 = 3");
    assert_eq!(mp, 1.4, "F260: level 40 is 40% more, not nothing");
}

/// The lord's crown is handed out once, with the presentation page.
#[test]
fn the_crown_is_granted_once() {
    let (mut world, _db, _rx) = lord_at_chamberlain(0);

    add_quest_items(&mut world, &[(6841, "Crown of Gludio", false)]);
    chamberlain(&mut world, "give_crown");
    assert_eq!(world.bag(100).count_of(6841), 1, "the crown");
    chamberlain(&mut world, "give_crown");
    assert_eq!(world.bag(100).count_of(6841), 1, "only ever one");
}

/// `RequestBuyItem`'s slot gate — the "same G5 deferral as `shop.rs`" that both
/// the shop and multisell module docs used to describe as absent.
///
/// The refusal must land **before** the charge: a purchase that cannot be
/// carried leaves the adena untouched, which is what separates a real gate from
/// one that takes the money and drops the goods.
#[test]
fn a_purchase_that_does_not_fit_is_refused_before_charging() {
    let (mut world, _db, _rx) = shop_world();

    // Squeeze the bag shut: one free slot short of what the buy needs.
    let used = world
        .bag(3001)
        .non_quest_size(&world.data.item_data)
        .to_i32();
    world.cfg.character.inventory_max_no_dwarf = used;

    let before = adena_of(&world, 3001);
    world.tick += 20; // past the Transaction flood protector
    shop::handle_request_buy_item(&mut world, 1, &buy_body(3, &[(41, 1)]));

    assert_eq!(
        count_of_item(&world, 3001, 41),
        0,
        "nothing delivered when the bag is full"
    );
    assert_eq!(
        adena_of(&world, 3001),
        before,
        "and nothing charged — the gate runs before `reduceAdena`"
    );

    // One more slot and the identical purchase goes through, so the refusal
    // above was the capacity gate and not some unrelated guard.
    world.cfg.character.inventory_max_no_dwarf = used + 1;
    world.tick += 20; // past the Transaction flood protector
    shop::handle_request_buy_item(&mut world, 1, &buy_body(3, &[(41, 1)]));
    assert_eq!(count_of_item(&world, 3001, 41), 1, "fits now");
    assert!(adena_of(&world, 3001) < before, "and was charged");
}

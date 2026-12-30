//! Which `UserInfo` a change of stats sends, masked or full, and what the
//! grade and weight penalties add to it in game and at login. Deterministic:
//! no roll is drawn, no wall clock is read by what is asserted.

use super::*;
use crate::game_loop::stats::{night_stats, options, passive_skills};
use data::enums::UserInfoType;
use data::model::components::stats::{ExpertisePenalty, WeightPenalty};
use data::model::inventory::{Inventory, OpenSlots};
use data::model::skill::effects::SkillEffect;
use data::option_data::OptionEntry;

const ME: i32 = 31_101;
const ETC_STATUS_UPDATE: u8 = 0xF9;
const SKILL_LIST: u8 = 0x5F;
const BRICK: i32 = 9600;
const RUNE: i32 = 9601;

/// The mask bytes `broadcastModifiedStats` builds: SLOTS + ENCHANTLEVEL and
/// `blocks`.
fn mask_of(blocks: &[UserInfoType]) -> [u8; 3] {
    let mut mask = [0u8; 3];
    for t in [UserInfoType::Slots, UserInfoType::EnchantLevel]
        .iter()
        .chain(blocks)
    {
        let i = t.mask();
        mask[i / 8] |= 0x80 >> (i % 8);
    }
    mask
}

fn char_info_pending(world: &World, oid: i32) -> bool {
    world
        .objects
        .get_component::<Player>(&oid)
        .is_some_and(|p| p.char_info_pending)
}

/// A passive skill pumping `stat` by 20 %.
fn passive(id: i32, stat: Stat) -> data::model::skill::Skill {
    let mut pump = test_stat_modifier_effect();
    pump.stat = stat;
    data::model::skill::Skill {
        id,
        level: 1,
        operate_type: data::model::skill::target::OperateType::Passive,
        effects: vec![SkillEffect::StatModifier(pump)],
        ..Default::default()
    }
}

/// The passive pump (`refresh_conditioned_passives`, the port's
/// `recalculateStats(true)` on equip, skill and henna changes): a passive
/// moving pAtk sends the STATS block, not the full `UserInfo`, and a re-pump
/// that moves nothing sends none.
#[test]
fn a_passive_pump_sends_only_the_changed_blocks() {
    const OID: i32 = 2901;
    let (mut world, ..) = cast_test_world();
    let mut rx = ingame_caster(&mut world, 1, OID, 0, 0);
    world
        .data
        .skill_data
        .insert_for_test(passive(29_001, Stat::PhysicalAttack));
    world.comp_mut::<SkillBook>(OID).0.insert(29_001, 1);
    drain(&mut rx);

    passive_skills::refresh_conditioned_passives(&mut world, OID);
    assert_eq!(
        last_user_info_mask(&drain(&mut rx)),
        Some(mask_of(&[UserInfoType::Stats]))
    );
    assert!(char_info_pending(&world, OID), "onlookers get CharInfo");

    passive_skills::refresh_conditioned_passives(&mut world, OID);
    assert_eq!(last_user_info_mask(&drain(&mut rx)), None, "nothing moved");
}

/// `NightStatModify.onDayNightChange` → `recalculateStats(true)`: Shadow
/// Sense's accuracy coming and going is the STATS block.
#[test]
fn the_night_flip_sends_the_stats_block() {
    const OID: i32 = 2902;
    const SHADOW_SENSE: i32 = 294;
    /// Game-minute 0 (night) and 06:00 (day), in real milliseconds.
    const NIGHT: i64 = 0;
    const DAY: i64 = 360 * 10_000;
    let (mut world, ..) = cast_test_world();
    world.data.skill_data = dist::skills_owned();
    let mut rx = ingame_caster(&mut world, 1, OID, 0, 0);
    world.comp_mut::<SkillBook>(OID).0.insert(SHADOW_SENSE, 1);
    world.forced_now_millis = Some(DAY);
    passive_skills::refresh_conditioned_passives(&mut world, OID);
    drain(&mut rx);

    world.forced_now_millis = Some(NIGHT);
    night_stats::on_day_night_change(&mut world, true);
    assert_eq!(
        last_user_info_mask(&drain(&mut rx)),
        Some(mask_of(&[UserInfoType::Stats]))
    );

    world.forced_now_millis = Some(DAY);
    night_stats::on_day_night_change(&mut world, false);
    assert_eq!(
        last_user_info_mask(&drain(&mut rx)),
        Some(mask_of(&[UserInfoType::Stats]))
    );
}

/// `Options.apply` / `Options.remove` end in `recalculateStats(true)`: an
/// option moving max HP sends MAX_HPCPMP when it goes on and when it comes
/// off. The port sent nothing for an option without passive skills.
#[test]
fn an_option_sends_the_blocks_it_moves() {
    const OID: i32 = 2903;
    let (mut world, ..) = test_world();
    world.data.options.insert_for_test(OptionEntry {
        id: 92_901,
        effects: vec![stat_modifier(
            Stat::MaxHp,
            data::model::stats::StatModifierType::Diff,
            100.0,
        )],
        ..Default::default()
    });
    let mut rx = ingame_player(&mut world, 1, OID, 0, 0, 0);
    drain(&mut rx);

    options::apply_option_id(&mut world, OID, 92_901);
    assert_eq!(
        last_user_info_mask(&drain(&mut rx)),
        Some(mask_of(&[UserInfoType::MaxHpCpMp]))
    );

    options::remove_option_ids(&mut world, OID, &[92_901]);
    assert_eq!(
        last_user_info_mask(&drain(&mut rx)),
        Some(mask_of(&[UserInfoType::MaxHpCpMp]))
    );
}

/// `Clan.addNewSkill` → `addSkill(skill, false)` → `recalculateStats(true)`:
/// each online member gets the blocks of the stats the clan passive moved,
/// not the full `UserInfo` the port used to send.
#[test]
fn a_clan_passive_sends_only_the_changed_blocks() {
    const LEADER: i32 = 2904;
    const MEMBER: i32 = 2905;
    const CLAN_ID: i32 = 0x3000_0129;
    let (mut world, _db, _link) = quest_test_world();
    world
        .data
        .skill_data
        .insert_for_test(passive(29_002, Stat::PhysicalAttack));
    let mut a = ingame_player(&mut world, 1, LEADER, 0, 0, 0);
    let mut b = ingame_player(&mut world, 2, MEMBER, 40, 0, 0);
    let mut clan = test_clan(CLAN_ID, LEADER);
    clan.members = vec![clan_leader(LEADER), clan_member_p(MEMBER)];
    world.clans.insert(CLAN_ID, clan);
    for oid in [LEADER, MEMBER] {
        world.player_mut(oid).clan_id = CLAN_ID;
    }
    drain(&mut a);
    drain(&mut b);

    crate::game_loop::clans::add_clan_skill(&mut world, CLAN_ID, 29_002, 1);
    for rx in [&mut a, &mut b] {
        assert_eq!(
            last_user_info_mask(&drain(rx)),
            Some(mask_of(&[UserInfoType::Stats]))
        );
    }
}

// --- The grade and weight penalties -------------------------------------------

/// A stackable of weight 1000, and what weight penalties read.
fn load_brick(world: &mut World) {
    let mut t = data::item_data::template::ItemTemplate::default();
    t.item_id = BRICK;
    t.name = "Brick".into();
    t.weight = 1000;
    t.is_stackable = true;
    world.data.item_data.insert_for_test(t);
    world.data.skill_data = dist::skills_owned();
    world.data.stat_bonus = data::StatBonus::load_from(data::DIST_GAME).into();
}

/// The dist's items and skills, and a rune whose passive lifts expertise a
/// grade.
fn load_rune(world: &mut World) {
    world.data.item_data = dist::items_owned();
    world.data.skill_data = dist::skills_owned();
    let mut t = data::item_data::template::ItemTemplate::default();
    t.item_id = RUNE;
    t.name = "Rune".into();
    t.etc_item_type = data::item_data::kinds::EtcItemType::EnchtAttrRune;
    t.item_skills = vec![(17569, 1)];
    world.data.item_data.insert_for_test(t);
}

fn user_info_masks(pkts: &[Vec<u8>]) -> Vec<(usize, [u8; 3])> {
    pkts.iter()
        .enumerate()
        .filter(|(_, p)| p[0] == network::user_info::OPCODE_USER_INFO)
        .map(|(i, p)| (i, p[11..14].try_into().unwrap()))
        .collect()
}

/// `refreshExpertisePenalty`: the 6209 `addSkill` → `recalculateStats(true)`
/// sends the masked `UserInfo` (pAtk, accuracy, crit → STATS; atk. speed →
/// MULTIPLIER + STATS) and `CharInfo`, then `EtcStatusUpdate`; no full one.
#[test]
fn a_grade_penalty_sends_the_masked_user_info() {
    const PLAYER: i32 = 30_001;
    let (mut world, ..) = combat_test_world();
    world.data.item_data = dist::items_owned();
    world.data.skill_data = dist::skills_owned();
    let mut rx = ingame_caster(&mut world, 1, PLAYER, 0, 0);
    world
        .objects
        .add_components(&PLAYER, ExpertisePenalty::default());
    {
        let World { objects, data, .. } = &mut world;
        let inv = objects.get_component_mut::<Inventory>(&PLAYER).unwrap();
        // A D-grade Bastard Sword on an expertise-less character.
        inv.add_item(&data.item_data, 70_001, 69, 1);
        inv.equip_item(&data.item_data, 70_001, OpenSlots::BEFORE_ENTER_WORLD);
    }
    drain(&mut rx);

    crate::game_loop::skills::expertise::refresh_expertise_penalty(&mut world, PLAYER);

    let pkts = drain(&mut rx);
    let masks = user_info_masks(&pkts);
    assert_eq!(masks.len(), 1, "one UserInfo");
    assert_eq!(
        masks[0].1,
        mask_of(&[UserInfoType::Stats, UserInfoType::Multiplier])
    );
    let etc = pkts
        .iter()
        .position(|p| p[0] == ETC_STATUS_UPDATE)
        .expect("EtcStatusUpdate");
    assert!(masks[0].0 < etc);
    assert!(char_info_pending(&world, PLAYER), "onlookers get CharInfo");
}

/// `refreshOverloaded(true)`: the 4270 `addSkill` → `recalculateStats(true)`
/// sends the masked `UserInfo` (speed → MULTIPLIER), then `EtcStatusUpdate`
/// and `broadcastUserInfo()`'s full one with `CharInfo`.
#[test]
fn a_weight_band_sends_the_masked_then_the_full_user_info() {
    const PLAYER: i32 = 30_002;
    let (mut world, ..) = cast_test_world();
    load_brick(&mut world);
    let mut rx = ingame_caster(&mut world, 1, PLAYER, 0, 0);
    let max = crate::game_loop::stats::weight::max_load(&world, PLAYER);
    {
        let World { data, objects, .. } = &mut world;
        // Past the limit: band 4, `Speed -100%`.
        objects
            .get_component_mut::<Inventory>(&PLAYER)
            .unwrap()
            .add_item(&data.item_data, 7_400_001, BRICK, max as i64 / 1000 + 1);
    }
    drain(&mut rx);

    crate::game_loop::stats::weight::refresh_weight_penalty(&mut world, PLAYER);

    let pkts = drain(&mut rx);
    let masks = user_info_masks(&pkts);
    let full = mask_of(&UserInfoType::VALUES);
    assert_eq!(masks.len(), 2, "the masked UserInfo, then the full one");
    let multiplier = mask_of(&[UserInfoType::Multiplier]);
    assert!(masks[0].1 != full);
    assert!(
        (0..3).all(|i| masks[0].1[i] & multiplier[i] == multiplier[i]),
        "the speed block"
    );
    assert_eq!(masks[1].1, full);
    let etc = pkts
        .iter()
        .position(|p| p[0] == ETC_STATUS_UPDATE)
        .expect("EtcStatusUpdate");
    assert!(masks[0].0 < etc && etc < masks[1].0);
    assert!(char_info_pending(&world, PLAYER), "onlookers get CharInfo");
}

/// A level-1 character (no Expertise) entering the world as client 1 with
/// `items`; the packets of `EnterWorld`.
fn log_in(world: &mut World, items: Vec<data::model::char_data::ItemRow>) -> Vec<Vec<u8>> {
    let mut chr = dummy_char(ME, "Me");
    chr.items = items;
    let bundle = data::model::Player::from_char(&world.data, &chr);
    let (out_tx, mut out_rx) = tokio::sync::mpsc::unbounded_channel();
    world.clients.insert(
        1,
        ClientSession::Entering(Box::new(entering_session(1, out_tx, vec![chr], bundle))),
    );
    handle_enter_world(world, 1);
    drain(&mut out_rx)
}

fn etc_status_updates(pkts: &[Vec<u8>]) -> Vec<&Vec<u8>> {
    pkts.iter().filter(|p| p[0] == ETC_STATUS_UPDATE).collect()
}

/// Every `UserInfo` of the login is a full one (no `broadcastModifiedStats`).
fn all_user_info_full(pkts: &[Vec<u8>]) -> bool {
    let full = mask_of(&UserInfoType::VALUES);
    user_info_masks(pkts).iter().all(|(_, mask)| *mask == full)
}

fn skill_list_has(pkt: &[u8], skill_id: i32, level: i16) -> bool {
    let n = i32::from_le_bytes(pkt[1..5].try_into().unwrap()) as usize;
    (0..n).any(|i| {
        let row = &pkt[5 + i * 18..5 + (i + 1) * 18];
        i16::from_le_bytes(row[4..6].try_into().unwrap()) == level
            && i32::from_le_bytes(row[8..12].try_into().unwrap()) == skill_id
    })
}

/// `Player.restore`'s `refreshExpertisePenalty()` has no client to send to:
/// the login's `SkillList` and its one `EtcStatusUpdate` carry the weapon
/// penalty, and no masked `UserInfo` goes out.
#[test]
fn a_grade_penalty_at_login_rides_the_enter_world_burst() {
    let (mut world, _db_tx, _db_rx, _link_rx) = test_world();
    world.data.item_data = dist::items_owned();
    world.data.skill_data = dist::skills_owned();
    world.cfg.character.expertise_penalty = true;

    // A D-grade Bastard Sword in the right hand.
    let pkts = log_in(&mut world, vec![paperdoll_row(0x3100_0001, 69, 5)]);

    let ep = *world.comp::<ExpertisePenalty>(ME);
    assert_eq!((ep.weapon, ep.armor), (1, 0));
    let etc = etc_status_updates(&pkts);
    assert_eq!(etc.len(), 1, "the burst's EtcStatusUpdate only");
    assert_eq!((etc[0][6], etc[0][7]), (1, 0));
    let lists: Vec<_> = pkts.iter().filter(|p| p[0] == SKILL_LIST).collect();
    assert!(!lists.is_empty());
    assert!(lists.iter().all(|p| skill_list_has(p, 6209, 1)));
    assert!(all_user_info_full(&pkts));
}

/// `refreshOverloaded(false)` at load: the band is in place before the
/// burst, whose one `EtcStatusUpdate` carries it, and no masked `UserInfo`
/// goes out. `addSkill(WEIGHT_PENALTY)` puts 4270 among the skills
/// `sendSkillList` lists: the burst's list carries the band too.
#[test]
fn a_weight_band_at_login_rides_the_enter_world_burst() {
    let (mut world, _db_tx, _db_rx, _link_rx) = test_world();
    load_brick(&mut world);
    // Past any level-1 limit: band 4.
    let pkts = log_in(
        &mut world,
        vec![item_row_at(0x3100_0002, BRICK, 1_000_000, "INVENTORY", 0)],
    );

    let wp = *world.comp::<WeightPenalty>(ME);
    assert_eq!((wp.level, wp.overloaded), (4, true));
    let etc = etc_status_updates(&pkts);
    assert_eq!(etc.len(), 1, "the burst's EtcStatusUpdate only");
    assert_eq!(i32::from_le_bytes(etc[0][2..6].try_into().unwrap()), 4);
    let lists: Vec<_> = pkts.iter().filter(|p| p[0] == SKILL_LIST).collect();
    assert_eq!(lists.len(), 1);
    assert!(skill_list_has(lists[0], 4270, 4));
    assert!(all_user_info_full(&pkts));
}

/// A D-grade Expertise Rune in the bag lifts a level-1 character's
/// expertise a grade, so the D-grade sword in hand carries no penalty. Java's
/// restore grants the rune passive before `refreshExpertisePenalty`: the
/// burst lists the rune skill and no 6209, its one `EtcStatusUpdate` shows
/// no penalty, and no masked `UserInfo` or second skill list follows.
#[test]
fn an_expertise_rune_at_login_is_in_place_before_the_penalty() {
    let (mut world, _db_tx, _db_rx, _link_rx) = test_world();
    load_rune(&mut world);
    world.cfg.character.expertise_penalty = true;

    let pkts = log_in(
        &mut world,
        vec![
            paperdoll_row(0x3200_0001, 69, 5),
            item_row_at(0x3200_0002, RUNE, 1, "INVENTORY", 0),
        ],
    );

    let ep = *world.comp::<ExpertisePenalty>(ME);
    assert_eq!((ep.weapon, ep.armor), (0, 0));
    let etc = etc_status_updates(&pkts);
    assert_eq!(etc.len(), 1, "the burst's EtcStatusUpdate only");
    assert_eq!((etc[0][6], etc[0][7]), (0, 0));
    let lists: Vec<_> = pkts.iter().filter(|p| p[0] == SKILL_LIST).collect();
    assert_eq!(lists.len(), 1, "the burst's SkillList only");
    assert!(skill_list_has(lists[0], 17569, 1));
    assert!(!skill_list_has(lists[0], 6209, 1));
    assert!(all_user_info_full(&pkts));
}

/// In game the list follows the band: 4270 at the band's level while one is
/// on, gone without.
#[test]
fn the_in_game_skill_list_follows_the_weight_band() {
    let (mut world, _db, _l) = combat_test_world();
    world.data.skill_data = dist::skills_owned();
    let _rx = ingame_player(&mut world, 1, ME, 0, 0, 0);
    let has_4270 = |world: &World, level: i32| {
        crate::game_loop::helpers::skill_list_rows(world, ME)
            .unwrap()
            .iter()
            .any(|r| r.id == 4270 && r.level == level)
    };
    world.objects.add_components(
        &ME,
        WeightPenalty {
            level: 2,
            overloaded: false,
        },
    );
    assert!(has_4270(&world, 2));

    world.objects.add_components(&ME, WeightPenalty::default());
    assert!(!(1..=4).any(|l| has_4270(&world, l)));
}

/// `OfflineTraderTable` loads the shop with `Player.load`, which runs the
/// whole `Player.restore`: an item skill (here a rune's passive) is in
/// place on the restored shop.
#[test]
fn a_restored_offline_trader_has_its_item_skills() {
    let (mut world, _db_tx, _db_rx, _link_rx) = test_world();
    load_rune(&mut world);
    let cfg = &mut world.cfg.offline_trade;
    cfg.trade_enable = true;
    cfg.restore_offliners = true;
    cfg.max_days = 0;

    let mut chr = dummy_char(ME, "Shopkeeper");
    chr.x = 100;
    chr.y = 200;
    chr.items = vec![
        item_row_at(0x3300_0001, 1458, 5, "INVENTORY", 0),
        item_row_at(0x3300_0002, RUNE, 1, "INVENTORY", 0),
    ];
    crate::game_loop::commerce::offline_trade::restore_offline_traders(
        &mut world,
        vec![db::OfflineTraderRow {
            char: chr,
            time: 0,
            store_type: 1,
            title: "crystals".into(),
            items: vec![(0x3300_0001, 5, 250)],
        }],
    );

    assert!(world.offline_traders.contains_key(&ME));
    let rows = crate::game_loop::helpers::skill_list_rows(&world, ME).unwrap();
    assert!(
        rows.iter().any(|r| r.id == 17569 && r.level == 1),
        "the rune's skill is granted at restore"
    );
}

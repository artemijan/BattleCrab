//! Passive skills — the weapon and armour masteries, cast speed, the
//! conditional wounded-only bonuses, and the storage caps.

use super::*;

/// A world with the dist's templates, stat bonuses, items and skills, and the
/// ends of its channels.
fn dist_char_world() -> (World, db::CmdRx, UnboundedReceiver<LoginLinkCommand>) {
    let mut data = GameData::for_test();
    data.player_templates = dist::player_templates_owned();
    data.stat_bonus = data::stat_bonus::StatBonus::load_from(data::DIST_GAME).into();
    data.item_data = dist::items_owned();
    data.skill_data = dist::skills_owned();
    let (link_tx, link_rx) = tokio::sync::mpsc::unbounded_channel();
    let (db_tx, db_rx) = tokio::sync::mpsc::unbounded_channel();
    (new_world(link_tx, 7, 3, 0, data, db_tx), db_rx, link_rx)
}

/// Real-data stat parity: a level-1 Human Mystic loaded with the original's
/// starting gear (replayed through the equip-slot logic)
/// and *all* the class's level-1 autoGet skills (`skillTrees`), computed the
/// same way enter-world does, must show exactly the numbers the Java client
/// draws — including the Spellcraft-boosted casting speed of 599. Locks in the
/// finalizer fixes (pDef levelMod + slot-sub, mDef MEN×levelMod, RunSpeedBoost,
/// `(int)` truncation) *and* the armor-conditioned passives end to end.
///
/// The one golden test on shipped data: its numbers were read off the Java
/// client, and move only when the class template or the starting gear does.
#[test]
fn human_mystic_lvl1_full_loadout_matches_java_client() {
    let (mut world, _db, _link) = dist_char_world();
    world.data.skill_trees = dist::skill_trees_owned();

    let class_id = 10; // Human Mystic

    // The original's starting gear (Apprentice's Wand, Tunic and Stockings) —
    // this dist hands out better — through the real equip-slot logic, then the
    // resolved paperdoll goes to `from_char` as stored `ItemRow`s.
    let mut inv = Inventory::new();
    for (i, item_id) in [6, 425, 461].into_iter().enumerate() {
        let oid = 1000 + i as i32;
        inv.add_item(&world.data.item_data, oid, item_id, 1);
        inv.equip_item(
            &world.data.item_data,
            oid,
            data::model::inventory::OpenSlots::BEFORE_ENTER_WORLD,
        );
    }
    let items = inventory_rows(&inv);

    let mut chr = dummy_char(4212, "Mystic");
    chr.class_id = class_id;
    chr.base_class_id = class_id;
    chr.items = items;
    chr.skills = world
        .data
        .skill_trees
        .initial_skills(class_id)
        .into_iter()
        .map(|(id, lvl)| (id, lvl, 0))
        .collect(); // 118, 163, 214, 1177, 1216

    let b = Player::from_char(&world.data, &chr);
    let c = &b.combat;
    // Displayed via `(int)`/`as i32` truncation, matching the Java client panel.
    assert_eq!(c.p_atk as i32, 3, "p.atk");
    assert_eq!(c.m_atk as i32, 9, "m.atk");
    assert_eq!(c.p_def as i32, 52, "p.def");
    assert_eq!(c.accuracy, 34, "p.accuracy");
    assert_eq!(c.evasion, 26, "p.evasion");
    assert_eq!(c.crit_hit as i32, 61, "p.critical");
    assert_eq!(c.p_atk_spd, 392, "atk speed");
    assert_eq!(b.speeds.run_spd as i32, 159, "run speed");
    assert_eq!(c.m_def as i32, 56, "m.def");
    assert_eq!(c.magic_accuracy, 28, "m.accuracy");
    assert_eq!(c.magic_evasion, 28, "m.evasion");
    assert_eq!(c.m_crit_hit as i32, 59, "m.critical");
    assert_eq!(
        c.m_atk_spd, 599,
        "cast speed (333 × WIT 1.197 × CHA 1.002 × Spellcraft 1.5 in a robe)"
    );

    // --- Now drive the real enter-world refresh tail (expertise + conditioned
    // passives, in the order `handle_enter_world` runs them) and confirm the
    // in-world stats still match — this is where the reported 349 shows up. ---
    crate::game_loop::client::lobby::enter_world::spawn_into(b, &mut world);
    expertise::refresh_expertise_penalty(&mut world, 4212);
    passive_skills::refresh_conditioned_passives(&mut world, 4212);
    assert_eq!(
        pcs(&world, 4212).m_atk_spd,
        599,
        "cast speed after enter-world refresh tail"
    );
    assert_eq!(
        pcs(&world, 4212).p_atk as i32,
        3,
        "p.atk after enter-world refresh tail"
    );
}

/// The armor-conditioned passives close the last gap: Spellcraft (163) multiplies
/// a robe mystic's casting speed by 1.5 (399 → 599), while Magician's Movement
/// (118) stays inert (its −20% atk-speed penalty is gated to non-robe armor).
/// Out of the robe Spellcraft's other branch takes 50% off, which Java's 0.7
/// multiplier floor holds at 399 × 0.7 = 279.
#[test]
fn spellcraft_passive_raises_mystic_cast_speed_in_a_robe() {
    let (mut world, _db, _link) = dist_char_world();

    let mut chr = dummy_char(4211, "Robe");
    chr.class_id = 10;
    chr.base_class_id = 10;
    chr.items = vec![
        paperdoll_row(1001, 6, 5),
        paperdoll_row(1002, 425, 6),
        paperdoll_row(1003, 461, 11),
    ];
    // The two autoGet mystic passives.
    chr.skills = vec![(163, 1, 0), (118, 1, 0)];
    let bundle = Player::from_char(&world.data, &chr);
    // `from_char` (Java `restoreCharData`/`addSkill`) already folds the robe
    // passives in: Spellcraft's MAGIC branch (+50%) applies, while Magician's
    // Movement stays inert (its −20% atk-speed penalty is gated to non-robe).
    assert_eq!(
        bundle.combat.m_atk_spd, 599,
        "Spellcraft: 399 × 1.5 in a robe"
    );
    assert_eq!(
        bundle.combat.p_atk_spd, 392,
        "Magician's Movement stays inert in a robe"
    );
    crate::game_loop::client::lobby::enter_world::spawn_into(bundle, &mut world);

    // Take the robe legs off: a robe chest over bare legs reads as NONE, so
    // `refresh_conditioned_passives` swaps Spellcraft's bonus for its penalty.
    world.bag_mut(4211).unequip_item(1003);
    passive_skills::refresh_conditioned_passives(&mut world, 4211);
    assert_eq!(
        pcs(&world, 4211).m_atk_spd,
        279,
        "no robe → Spellcraft's -50%, floored at ×0.7"
    );
}

/// Reproduction of the reported "casting speed 349 at level 7" bug: a Human
/// Mystic learns Weapon Mastery (249) at getLevel 7, whose `-30%
/// MagicalAttackSpeed` is gated to `<weaponType>BOW/POLE`. Wielding a (non
/// bow/pole) staff in a no-grade robe, that effect must NOT apply, so casting
/// speed stays Spellcraft's 599 — but before the `<weaponType>` gate was
/// honored it dropped to 419 (599 × 0.7). Driven through the real relogin path
/// (delevel filter → `from_char` → enter-world refresh tail); the no-grade robe
/// keeps the armor grade-penalty out of it, isolating the weapon-condition bug.
#[test]
fn human_mystic_lvl7_weapon_mastery_does_not_slow_staff_casting() {
    let (mut world, _db, _link) = dist_char_world();
    world.data.skill_trees = dist::skill_trees_owned();

    let class_id = 10; // Human Mystic

    // No-grade MAGIC robe (chest/legs/gloves → Spellcraft applies, no grade
    // penalty) plus a D-grade BLUNT staff (15149) — a weapon that is NOT
    // bow/pole, equipped through the real slot logic.
    let mut inv = Inventory::new();
    for (i, item_id) in [6, 425, 461, 15149].into_iter().enumerate() {
        let oid = 2000 + i as i32;
        inv.add_item(&world.data.item_data, oid, item_id, 1);
        inv.equip_item(
            &world.data.item_data,
            oid,
            data::model::inventory::OpenSlots::BEFORE_ENTER_WORLD,
        );
    }
    let items = inventory_rows(&inv);

    let mut chr = dummy_char(4213, "Mystic7");
    chr.class_id = class_id;
    chr.base_class_id = class_id;
    chr.level = 7;
    chr.items = items;
    // Every skill a level-7 mystic can reach (autoGet + learnable), i.e. what the
    // character would have after "reaching level 7 and getting skills".
    chr.skills = world
        .data
        .skill_trees
        .all_available_skills(class_id, 7, &rustc_hash::FxHashMap::default(), true, true)
        .into_iter()
        .map(|(id, lvl)| (id, lvl, 0))
        .collect();
    assert!(
        chr.skills.iter().any(|&(id, _, _)| id == 163),
        "level-7 mystic has Spellcraft (163)"
    );
    assert!(
        chr.skills.iter().any(|&(id, _, _)| id == 249),
        "level-7 mystic has Weapon Mastery (249)"
    );

    // 1. Character select: the delevel filter (`filter_skills_on_select` →
    // `maybe_skill_remove_on_delevel`), replicated on `chr.skills`.
    let skills_before = chr.skills.len();
    {
        let mut skills_map: rustc_hash::FxHashMap<i32, i32> =
            chr.skills.iter().map(|&(id, lvl, _)| (id, lvl)).collect();
        death::maybe_skill_remove_on_delevel(
            &world,
            chr.object_id,
            chr.class_id,
            chr.level,
            &mut skills_map,
        );
        chr.skills = skills_map
            .into_iter()
            .map(|(id, lvl)| (id, lvl, 0))
            .collect();
    }
    assert!(
        chr.skills.iter().any(|&(id, _, _)| id == 163),
        "delevel filter kept Spellcraft (163)"
    );
    assert_eq!(
        chr.skills.len(),
        skills_before,
        "delevel filter removed no skills at level 7"
    );

    // 2. Build the player from the (filtered) select data.
    let b = Player::from_char(&world.data, &chr);
    assert_eq!(
        b.combat.m_atk_spd, 599,
        "cast speed after from_char (Spellcraft ×1.5 in a robe)"
    );
    crate::game_loop::client::lobby::enter_world::spawn_into(b, &mut world);

    // 3. Enter-world refresh tail, in `handle_enter_world` order.
    expertise::refresh_expertise_penalty(&mut world, 4213);
    assert_eq!(
        pcs(&world, 4213).m_atk_spd,
        599,
        "cast speed after expertise refresh"
    );
    passive_skills::refresh_conditioned_passives(&mut world, 4213);
    assert_eq!(
        pcs(&world, 4213).m_atk_spd,
        599,
        "cast speed after conditioned-passive refresh"
    );
}

/// Real dist passives fold into `StatModifiers` at `Player::from_char` and
/// reach the stat they name; each did nothing before its G19 slice.
///
/// - Shield Mastery (153) level 4: `+60 % ShieldDefence` and `+100 %
///   ShieldDefenceRate` (`PER`) on top of the shield's own `sDef`/`rShld`.
/// - Archery (431): `+50 DIFF PhysicalAttackRange` past the bow's own
///   `pAtkRange`, under `<weaponType>BOW</weaponType>`: unarmed it is inert.
/// - Assassination (432): `FatalBlowRate` `+3 PER` raises `Stat::BlowRate`, the
///   caster-side multiplier of `calc_blow_success` (whose own boundary shift is
///   covered by `formulas::tests::blow_success_rate_cap_and_threshold`).
#[test]
fn shield_bow_and_blow_passives_raise_their_stats() {
    const HOPLON: i32 = 628; // sDef 128, rShld 20
    const BOW: i32 = 14; // pAtkRange 500
    let (mut world, _db, _link) = dist_char_world();
    // A character with `item` in paperdoll `slot` who knows `skills`.
    let build = |world: &World, oid: i32, item: Option<(i32, i32)>, skills: &[(i32, i32)]| {
        let mut chr = dummy_char(oid, &format!("P{oid}"));
        chr.items = item
            .map(|(item_id, slot)| paperdoll_row(oid + 1000, item_id, slot))
            .into_iter()
            .collect();
        chr.skills = skills.iter().map(|&(id, level)| (id, level, 0)).collect();
        Player::from_char(&world.data, &chr)
    };

    let mut shield = |oid: i32, skills: &[(i32, i32)]| {
        let bundle = build(&world, oid, Some((HOPLON, 7)), skills);
        crate::game_loop::client::lobby::enter_world::spawn_into(bundle, &mut world);
        let c = combat::combatant(&world, oid).expect("combatant");
        (c.shield_def, c.shield_rate)
    };
    let (bare_def, bare_rate) = shield(5201, &[]);
    let (def, rate) = shield(5202, &[(153, 4)]);
    assert_eq!(bare_def, 128.0, "no skill: raw sDef unchanged");
    assert_eq!(def, 128.0 * 1.6, "Shield Mastery 4: sDef +60 %");
    assert!(
        (rate - bare_rate * 2.0).abs() < 1e-9,
        "Shield Mastery 4: rShld +100 %, the CON bonus cancels: {rate} vs {bare_rate}"
    );

    let reach = |oid: i32, item: Option<(i32, i32)>, skills: &[(i32, i32)]| {
        build(&world, oid, item, skills).combat.atk_range
    };
    let bow = Some((BOW, 5));
    assert_eq!(reach(5401, bow, &[]), 500, "no skill: raw bow range");
    assert_eq!(reach(5402, bow, &[(431, 1)]), 550, "Archery: +50");
    assert_eq!(
        reach(5404, None, &[(431, 1)]),
        reach(5403, None, &[]),
        "Archery is inert without a bow equipped"
    );

    let blow = |oid: i32, skills: &[(i32, i32)]| {
        let bundle = build(&world, oid, None, skills);
        bundle.stat_modifiers.mul.get(&Stat::BlowRate).copied()
    };
    assert_eq!(blow(5501, &[]), None, "no skill: no modifier at all");
    let mul = blow(5502, &[(432, 1)]).expect("Assassination's modifier");
    assert!((mul - 1.03).abs() < 1e-9, "Assassination: +3 %, got {mul}");
}

/// `ExStorageMaxCount`'s field order: Salvation's Java writes the
/// belt/`EnlargeSlot` bonus as the 9th int and the quest-tab capacity as the
/// 10th. (The protocol-110 client of an earlier chronicle read them the other
/// way round; the swap kept for it is gone.)
///
/// Also pins the three capacity numbers that `Player.ini` owns —
/// `MaximumSlotsForNoDwarf`, `MaximumSlotsForGMPlayer`, and
/// `MaximumSlotsForQuestItems` — so raising a key in the ini moves what the
/// client is told.
#[test]
fn ex_storage_max_count_reports_the_configured_capacities() {
    let (world, _db, _link) = dist_char_world();
    let cfg = world.cfg.character.clone();

    // `ex(0x2F)` = one opcode byte + the two-byte ex id, then 12 ints.
    let fields = |bytes: &[u8]| -> Vec<i32> {
        bytes[3..]
            .as_chunks::<4>()
            .0
            .iter()
            .map(|c| i32::from_le_bytes([c[0], c[1], c[2], c[3]]))
            .collect()
    };

    let mut bare = dummy_char(5303, "Bare");
    bare.race = 0; // human, not a dwarf
    let bare_bundle = Player::from_char(&world.data, &bare);
    let f = fields(&network::enter_world::ex_storage_max_count(
        0,
        false,
        &cfg,
        bare_bundle.view().mods,
    ));
    assert_eq!(f.len(), 12, "12 ints, as Java writes");
    assert_eq!(f[0], cfg.inventory_limit(0), "inventory slots");
    // Salvation's order (round 16): `_inventoryExtraSlots`, then
    // `_inventoryQuestItems`.
    assert_eq!(f[8], 0, "no belt, no Expand Inventory: no extra slots");
    assert_eq!(
        f[9], cfg.inventory_max_quest_items,
        "quest-items capacity is the 10th int"
    );

    // A GM gets `MaximumSlotsForGMPlayer` instead of the race base, exactly as
    // `Player.getInventoryLimit()` orders its branches.
    let gm = fields(&network::enter_world::ex_storage_max_count(
        0,
        true,
        &cfg,
        bare_bundle.view().mods,
    ));
    assert_eq!(gm[0], cfg.inventory_max_gm, "GM bag");
    assert_ne!(cfg.inventory_max_gm, cfg.inventory_limit(0));

    // Expand Inventory lvl3 (+18): the total grows *and* the bonus is reported
    // on its own, which is what Java's `_inventoryExtraSlots` carries.
    let mut expanded = dummy_char(5304, "Expanded");
    expanded.race = 0;
    expanded.skills = vec![(1372, 3, 0)];
    let expanded_bundle = Player::from_char(&world.data, &expanded);
    let e = fields(&network::enter_world::ex_storage_max_count(
        0,
        false,
        &cfg,
        expanded_bundle.view().mods,
    ));
    assert_eq!(
        e[0],
        cfg.inventory_limit(0) + 18,
        "total includes the bonus"
    );
    assert_eq!(e[8], 18, "and the bonus is reported separately");
    assert_eq!(
        e[9], cfg.inventory_max_quest_items,
        "quest tab is untouched"
    );
}

/// A **passive** carrying a rate effect (`MagicMpCost` / `Reuse`) has to reach
/// the rate tables, and the cast.
///
/// `conditioned_passive_buffs` keeps only `StatModifier` effects, so a passive
/// whose *only* effect is a rate produced no buff and reached no table at all:
/// Inner Rhythm (428) advertised "−10 % MP for songs and dances" and did
/// nothing. Six more learnable passives were inert the same way (164, 435, 436,
/// 615, 945, 1527), plus the Clarity/Apella/boss-jewel item skills.
///
/// Driven the way a GM tests it, `//add_skill 428 1` and a real song, so that
/// nothing between the admin command, `RequestMagicSkillUse` and the bar can
/// skip the rate.
#[test]
fn inner_rhythm_discounts_songs_and_nothing_else() {
    /// `MagicMpCost -10 PER`, `magicType 3` (songs and dances).
    const INNER_RHYTHM: i32 = 428;
    /// Champion Song, `magicType 3`.
    const SONG: i32 = 364;
    /// Wind Strike, an ordinary magic skill of a different `magicType`.
    const WIND_STRIKE: i32 = 1177;
    const OID: i32 = 7721;

    let singer = || {
        let (mut world, ..) = test_world();
        world.data = dist::game_data_owned();
        let rx = ingame_player_access(&mut world, 1, OID, 100);
        // Java's `//add_skill` needs a player target (no self fallback).
        world.objects.add_components(&OID, TargetRef(Some(OID)));
        // A real MP pool rather than a hand-set one: `//add_skill` recomputes
        // max vitals, and a level-1 character's ~40 MP would not pay a song.
        death::set_level(&mut world, OID, 78);
        let v = world.vitals_mut(OID);
        v.cur_mp = f64::from(v.max_mp);
        crate::game_loop::admin::use_admin_command(
            &mut world,
            1,
            &format!("admin_add_skill {SONG} 1"),
            false,
        );
        (world, rx)
    };
    let listed = |world: &World| {
        [SONG, WIND_STRIKE].map(|id| {
            let skill = skill_by_id(world, id, 1).expect("on the dist");
            effects::mp_consume_for(world, OID, &skill)
        })
    };
    let sing = |world: &mut World| {
        let before = mp_of(world, OID);
        handle_request_magic_skill_use(world, 1, &magic_skill_use_body(SONG, false));
        advance_world(world, 40); // hitTime 2500 ms
        before - mp_of(world, OID)
    };

    let (mut world, _rx) = singer();
    let price = skill_by_id(&world, SONG, 1).expect("the song").mp_consume;
    let [song, nuke] = listed(&world);
    assert_eq!(song, price, "sanity: no discount yet");
    assert_eq!(sing(&mut world), f64::from(price), "nor in the cast");

    let (mut world, _rx) = singer();
    let discounted = price - price / 10;
    crate::game_loop::admin::use_admin_command(
        &mut world,
        1,
        &format!("admin_add_skill {INNER_RHYTHM} 1"),
        false,
    );
    // The bucket is the *skill's* magicType: a rate that leaked across buckets
    // would look like a working discount too.
    assert_eq!(listed(&world), [discounted, nuke], "10 % off songs only");
    // The rebuild is wholesale, not a one-way merge.
    crate::game_loop::skills::remove_player_skill(&mut world, OID, INNER_RHYTHM);
    passive_skills::refresh_conditioned_passives(&mut world, OID);
    assert_eq!(
        listed(&world),
        [price, nuke],
        "unlearned, it comes back off"
    );

    crate::game_loop::admin::use_admin_command(
        &mut world,
        1,
        &format!("admin_add_skill {INNER_RHYTHM} 1"),
        false,
    );
    assert_eq!(
        sing(&mut world),
        f64::from(discounted),
        "10 % off the MP that actually leaves the bar"
    );
}

/// `AbstractConditionalHpEffect` — a stat effect that counts **only while the
/// wearer's HP is at or below `<hpPercent>`**:
///
/// ```java
/// public boolean canPump(Creature effector, Creature effected, Skill skill)
/// {
///     return (_hpPercent <= 0) || (effected.getCurrentHpPercent() <= _hpPercent);
/// }
/// ```
///
/// Four handlers extend it (`PAtk`, `PhysicalDefence`, `PhysicalEvasion`,
/// `CriticalRate`) and two learnable skills on this dist use it: **Final Frenzy
/// (290)**, +P.Atk below 30 % HP, and **Final Fortress (291)**, +P.Def. The port
/// parsed the effects but not the condition, so both bonuses were up
/// permanently — a flat damage and defence inflation for the classes that learn
/// them.
///
/// The fixture reads its numbers off the **real** skill so it cannot drift from
/// what it is modelling, and drives the whole thing through the same
/// `refresh_conditioned_passives` the equip path uses.
#[test]
fn a_below_thirty_percent_passive_only_counts_while_wounded() {
    use model::components::skills::SkillBook;
    use model::components::stats::Vitals;

    const FINAL_FRENZY: i32 = 290;
    let (mut world, ..) = cast_test_world();
    world.data.skill_data = dist::skills_owned();
    let _rx = ingame_caster(&mut world, 1, 3001, 0, 0);

    // The real skill's own numbers: a DIFF `PAtk` bonus gated at 30 %.
    let frenzy = world
        .data
        .skill_data
        .get(FINAL_FRENZY, 1)
        .expect("Final Frenzy 290 on the dist");
    let (bonus, threshold) = frenzy
        .effects
        .iter()
        .find_map(|e| match e {
            model::skill::effects::SkillEffect::StatModifier(m)
                if m.stat == Stat::PhysicalAttack && m.hp_percent > 0 =>
            {
                Some((m.amount, m.hp_percent))
            }
            _ => None,
        })
        .expect("a PAtk effect carrying an hpPercent");
    assert_eq!(threshold, 30, "Java's `<hpPercent>30</hpPercent>`");
    assert!(bonus > 0.0, "and a positive P.Atk bonus");

    if let Some(book) = world.objects.get_component_mut::<SkillBook>(&3001) {
        book.0.insert(FINAL_FRENZY, 1);
    }

    let set_hp = |world: &mut World, percent: f64| {
        if let Some(v) = world.objects.get_component_mut::<Vitals>(&3001) {
            v.max_hp = 1000;
            v.cur_hp = 1000.0 * percent / 100.0;
        }
        passive_skills::refresh_conditioned_passives(world, 3001);
        pcs(world, 3001).p_atk
    };

    let healthy = set_hp(&mut world, 100.0);
    let wounded = set_hp(&mut world, 25.0);
    assert!(
        (wounded - healthy - bonus).abs() < 1e-9,
        "below 30 % the bonus is up: {wounded} vs {healthy} (+{bonus})"
    );

    // Java's test is `<=`, and `getCurrentHpPercent()` truncates, so 30 % is
    // inside the band and 31 % is not.
    assert!(
        (set_hp(&mut world, 30.0) - healthy - bonus).abs() < 1e-9,
        "exactly 30 % still counts — Java compares with `<=`"
    );
    assert!(
        (set_hp(&mut world, 31.0) - healthy).abs() < 1e-9,
        "31 % does not"
    );

    // And healing back out drops it again, which is the half a one-way hook
    // would miss.
    assert!(
        (set_hp(&mut world, 100.0) - healthy).abs() < 1e-9,
        "back above the band, the bonus is gone"
    );
}

// ---------------------------------------------------------------------------
// Parity round 11: `<passiveConditions>` past the equipment ones
// ---------------------------------------------------------------------------
//
// Java reads a passive's PASSIVE conditions on every `recalculateStats`
// (`CreatureStat.java:995`). The port's gate used to answer only the
// equipment conditions; these pin the rest against real dist skills, each
// switched by the event that re-reads it.

/// Whether the pump has `skill_id`'s passive buff up on `oid`.
pub(crate) fn pumped(world: &World, oid: i32, skill_id: i32) -> bool {
    world
        .objects
        .get_component::<Buffs>(&oid)
        .is_some_and(|b| b.0.iter().any(|x| x.passive && x.skill_id == skill_id))
}

/// `CheckLevel`: Santa's Blessed Weapon (8315) is the level 1–19 band of the
/// event weapon's P.Atk bonus. A level change re-reads it (`rewardSkills`'
/// `addSkill` recalculation in Java), both ways.
#[test]
fn a_level_band_passive_follows_the_level() {
    const SANTAS_WEAPON: i32 = 8315;
    const OID: i32 = 7731;
    let (mut world, ..) = test_world();
    world.data = dist::game_data_owned();
    let _rx = ingame_player_access(&mut world, 1, OID, 0);
    death::set_level(&mut world, OID, 19);
    world.comp_mut::<SkillBook>(OID).0.insert(SANTAS_WEAPON, 1);
    passive_skills::refresh_conditioned_passives(&mut world, OID);
    assert!(
        pumped(&world, OID, SANTAS_WEAPON),
        "level 19 is inside 1–19"
    );

    death::set_level(&mut world, OID, 20);
    assert!(!pumped(&world, OID, SANTAS_WEAPON), "level 20 is past it");

    death::set_level(&mut world, OID, 19);
    assert!(
        pumped(&world, OID, SANTAS_WEAPON),
        "and a delevel brings it back"
    );
}

/// `RemainHpPer` MORE 90: Wondrous Hunt Dye (21366) holds +20 % P.Def and
/// +33 speed only at 90 % HP or more (`>=`, the truncated percentage). The
/// HP paths re-read it — a fix over Java, which waits for the next unrelated
/// recalculation.
#[test]
fn a_remaining_hp_passive_follows_the_bar() {
    const HUNT_DYE: i32 = 21366;
    const OID: i32 = 3011;
    let (mut world, ..) = cast_test_world();
    world.data.skill_data = dist::skills_owned();
    let _rx = ingame_caster(&mut world, 1, OID, 0, 0);
    world.comp_mut::<SkillBook>(OID).0.insert(HUNT_DYE, 1);

    let at_hp = |world: &mut World, percent: f64| {
        let v = world.vitals_mut(OID);
        v.cur_hp = f64::from(v.max_hp) * percent / 100.0;
        passive_skills::refresh_on_hp_change(world, OID);
        pumped(world, OID, HUNT_DYE)
    };
    assert!(at_hp(&mut world, 100.0), "full HP");
    assert!(at_hp(&mut world, 90.0), "90 % still counts: MORE is `>=`");
    assert!(!at_hp(&mut world, 89.0), "89 % does not");
    assert!(
        at_hp(&mut world, 95.0),
        "healed back over the line, it returns"
    );
}

/// `OpCheckAbnormal` CASTER STUN: Guardian Binding Cover (19249) raises
/// critical-hit defence only while its owner is stunned. The stun landing
/// and finishing each re-read it, as `updateEffectList`'s recalculation does.
#[test]
fn an_abnormal_gated_passive_follows_the_stun() {
    use crate::game_loop::skills::effects;
    use data::model::skill::effects::SkillEffect;

    const BINDING_COVER: i32 = 19249;
    const STUN: i32 = 9461;
    const CARRIER: i32 = 3021;
    const STUNNER: i32 = 3022;
    let (mut world, ..) = cast_test_world();
    world.data.skill_data = dist::skills_owned();
    let _a = ingame_caster(&mut world, 1, CARRIER, 0, 0);
    let _b = ingame_caster(&mut world, 2, STUNNER, 40, 0);
    let stun = Skill {
        id: STUN,
        level: 1,
        name: "Test stun".into(),
        operate_type: OperateType::Active,
        target_type: TargetType::Enemy,
        effect_point: -100,
        abnormal_time: 9,
        abnormal_level: 1,
        abnormal_type: "STUN".into(),
        is_debuff: true,
        activate_rate: 100,
        effects: vec![SkillEffect::BlockActions {
            allowed_skills: vec![],
        }],
        ..Skill::default()
    };
    world.data.skill_data.insert_for_test(stun.clone());
    world
        .comp_mut::<SkillBook>(CARRIER)
        .0
        .insert(BINDING_COVER, 1);
    passive_skills::refresh_conditioned_passives(&mut world, CARRIER);
    assert!(!pumped(&world, CARRIER, BINDING_COVER), "not stunned: off");

    world.clear_forced_rolls();
    world.force_rolls([0; 8]);
    effects::apply_skill_effects(&mut world, STUNNER, CARRIER, &stun);
    assert!(has_buff(&world, CARRIER, STUN), "sanity: the stun landed");
    assert!(pumped(&world, CARRIER, BINDING_COVER), "stunned: on");

    effects::handle_buff_expire(&mut world, CARRIER, STUN);
    assert!(
        !pumped(&world, CARRIER, BINDING_COVER),
        "the stun gone: off"
    );
}

/// `OpCheckSkillList` CASTER: Momentum Master (10324) needs one of the
/// listed momentum attacks (Triple Sonic Slash 261 among them). Removing the
/// attack re-reads it (`Creature.removeSkill`'s recalculation). And the list
/// is read against all the skills Java's one map holds: Topaz Augment (27804)
/// names Topaz: Spiritshot (17701), a jewel's item skill, which the port
/// keeps in `OptionSkills`.
#[test]
fn a_skill_list_passive_needs_one_of_its_skills() {
    use data::model::components::skills::OptionSkills;

    const MOMENTUM_MASTER: i32 = 10324;
    const TRIPLE_SONIC_SLASH: i32 = 261;
    const TOPAZ_AUGMENT: i32 = 27804;
    const TOPAZ_SPIRITSHOT: i32 = 17701;
    const OID: i32 = 3031;
    let (mut world, ..) = cast_test_world();
    world.data.skill_data = dist::skills_owned();
    let _rx = ingame_caster(&mut world, 1, OID, 0, 0);

    world
        .comp_mut::<SkillBook>(OID)
        .0
        .insert(MOMENTUM_MASTER, 1);
    passive_skills::refresh_conditioned_passives(&mut world, OID);
    assert!(
        !pumped(&world, OID, MOMENTUM_MASTER),
        "no listed attack: off"
    );

    world
        .comp_mut::<SkillBook>(OID)
        .0
        .insert(TRIPLE_SONIC_SLASH, 1);
    passive_skills::refresh_conditioned_passives(&mut world, OID);
    assert!(
        pumped(&world, OID, MOMENTUM_MASTER),
        "Triple Sonic Slash known: on"
    );

    crate::game_loop::skills::remove_player_skill(&mut world, OID, TRIPLE_SONIC_SLASH);
    assert!(
        !pumped(&world, OID, MOMENTUM_MASTER),
        "the attack removed: off"
    );

    world
        .comp_mut::<OptionSkills>(OID)
        .0
        .insert(TOPAZ_AUGMENT, 1);
    passive_skills::refresh_conditioned_passives(&mut world, OID);
    assert!(!pumped(&world, OID, TOPAZ_AUGMENT), "no Topaz jewel: off");
    world
        .comp_mut::<OptionSkills>(OID)
        .0
        .insert(TOPAZ_SPIRITSHOT, 1);
    passive_skills::refresh_conditioned_passives(&mut world, OID);
    assert!(
        pumped(&world, OID, TOPAZ_AUGMENT),
        "the jewel's skill is an option grant, and it counts"
    );
}

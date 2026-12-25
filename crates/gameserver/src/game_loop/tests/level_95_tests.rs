//! Levels 95 and 97: Strategic Reconciliation (10571) with Ruine's teleports,
//! and Fergason's Scheme (10594).

use super::ai_others_tests::first_talk;
use super::level_74_to_79_tests::kill_until;
use super::penny_missions_tests::page;
use super::talking_island_tests::{PLAYER, kill, npc_here, ti_world};
use super::*;
use data::model::components::social::Quests;

const TARTI: i32 = 34360;
const RUINE: i32 = 34229;
const FERGASON: i32 = 33681;
const SIZRAK: i32 = 33669;
const AKU: i32 = 33671;
const Q10571: &str = "Q10571_StrategicReconciliation";
const Q10594: &str = "Q10594_FergasonsScheme";

/// Fifty traces from either place, and Tarti pays once.
#[test]
fn q10571_strategic_reconciliation() {
    let (mut world, mut rx) = ti_world(94);
    let tarti = npc_here(&mut world, TARTI);
    talk(&mut world, tarti, Q10571);
    event(&mut world, tarti, Q10571, "34360-04.htm");
    assert_ne!(quest_cond(&world, PLAYER, Q10571), Some(1), "level 95");
    set_level(&mut world, PLAYER, 95);
    assert!(page(&mut world, &mut rx, tarti, Q10571).contains("34360-02.htm"));
    event(&mut world, tarti, Q10571, "34360-04.htm");
    give_item(&mut world, PLAYER, 990_001, 48162, 49);
    event(&mut world, tarti, Q10571, "34360-07.html");
    assert_eq!(quest_cond(&world, PLAYER, Q10571), Some(1));
    kill_until(&mut world, Q10571, 23755, 1);
    assert_eq!(quest_cond(&world, PLAYER, Q10571), Some(2));
    assert_eq!(item_count(&world, PLAYER, 48162), 50);
    set_level(&mut world, PLAYER, 94);
    event(&mut world, tarti, Q10571, "34360-07.html");
    assert_eq!(quest_cond(&world, PLAYER, Q10571), Some(2), "below 95");
    set_level(&mut world, PLAYER, 95);
    event(&mut world, tarti, Q10571, "34360-07.html");
    assert!(quest_completed(&world, PLAYER, Q10571));
    assert_eq!(item_count(&world, PLAYER, 48162), 0);
    assert_eq!(
        game_loop::helpers::player_var_int(&world, PLAYER, "UNWORLDLY_VISITORS", 0),
        100
    );
}

/// The crack from 95, the rift from 100.
#[test]
fn ruine_teleports() {
    let (mut world, mut rx) = ti_world(94);
    let at = |world: &World| {
        let p = world.objects.get_component::<Position>(&PLAYER).unwrap();
        (p.x, p.y)
    };
    let ruine = npc_here(&mut world, RUINE);
    drain(&mut rx);
    first_talk(&mut world, ruine);
    assert!(any_html(&mut rx).contains("crack_teleport"));
    let stood = at(&world);
    event(&mut world, ruine, "Ruine", "crack_teleport");
    assert!(any_html(&mut rx).contains("level is too low"));
    set_level(&mut world, PLAYER, 99);
    event(&mut world, ruine, "Ruine", "rift_teleport");
    assert_eq!(at(&world), stood);
    event(&mut world, ruine, "Ruine", "crack_teleport");
    assert_eq!(at(&world), (-119304, -182456));
    set_level(&mut world, PLAYER, 100);
    let ruine =
        game_loop::npc::spawn::spawn_npc_at(&mut world, RUINE, -119304, -182456, -6752, 0).unwrap();
    event(&mut world, ruine, "Ruine", "rift_teleport");
    assert_eq!(at(&world), (140629, 79672));
}

/// Sizrak, Fergason, Aku, 200 kills (the plain Kundas too, F225), Fergason.
#[test]
fn q10594_fergasons_scheme() {
    let (mut world, mut rx) = ti_world(97);
    let [fergason, sizrak, aku] = [FERGASON, SIZRAK, AKU].map(|n| npc_here(&mut world, n));
    talk(&mut world, fergason, Q10594);
    event(
        &mut world,
        fergason,
        Q10594,
        "maestro_ferguson_q10594_05.htm",
    );
    event(&mut world, aku, Q10594, "sofa_aku_q10594_02.htm");
    assert_eq!(quest_cond(&world, PLAYER, Q10594), Some(1));
    event(&mut world, sizrak, Q10594, "sofa_sizraku_q10594_02.htm");
    assert!(page(&mut world, &mut rx, aku, Q10594).contains("Fergason is involved"));
    talk(&mut world, fergason, Q10594);
    assert_eq!(quest_cond(&world, PLAYER, Q10594), Some(3));
    kill(&mut world, 23213);
    event(&mut world, aku, Q10594, "sofa_aku_q10594_02.htm");
    kill(&mut world, 23213);
    let quests = world.objects.get_component_mut::<Quests>(&PLAYER).unwrap();
    let qs = quests.0.get_mut(Q10594).unwrap();
    assert_eq!(
        qs.vars
            .insert("KILLED_COUNT".into(), "198".into())
            .as_deref(),
        Some("1")
    );
    kill(&mut world, 23235);
    event(
        &mut world,
        fergason,
        Q10594,
        "maestro_ferguson_q10594_11.htm",
    );
    assert_eq!(quest_cond(&world, PLAYER, Q10594), Some(4));
    kill(&mut world, 23236);
    assert_eq!(quest_cond(&world, PLAYER, Q10594), Some(5));
    let adena = item_count(&world, PLAYER, 57);
    event(
        &mut world,
        fergason,
        Q10594,
        "maestro_ferguson_q10594_11.htm",
    );
    assert!(quest_completed(&world, PLAYER, Q10594));
    assert_eq!(item_count(&world, PLAYER, 57), adena + 2_344_896);
}

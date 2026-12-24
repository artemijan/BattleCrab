//! Forgotten Power Start Of Fate (10556) — port of
//! `dist/game/data/scripts/quests/Q10556_ForgottenPowerStartOfFate/`: a
//! Balthus Knight's awakening: Stig Mach sends each to the place of their own
//! god's power, whose keeper makes them what their people may become, once
//! after "Charge at Antharas", for all but the Ertheia. F176 on the start
//! button. F237: the keepers changed anyone into any class, at any step. Java
//! calls the first gift a griffin agathion, but its number is the chaos
//! pomander's. The eight places are those of `balthus_powers.rs`.

use crate::game_loop::quests::{QuestCtx, QuestScript};

const STIG: i32 = 34361;
const MASTER_DEFENDER: i32 = 34386;
const MEELE_DAMAGE_DEALER: i32 = 34387;
const DAGGER_MASTER: i32 = 34388;
const BOW_MASTER: i32 = 34389;
const BUFF_MASTER: i32 = 34391;
const MASTER_WIZARD: i32 = 34390;
const MASTER_SUMMONER: i32 = 34392;
const MASTER_HEALER: i32 = 34393;
const AGATHION_GRIFFIN: i32 = 37374;
const CHAOS_POMANDER: i32 = 37374;
const GRADUATION_GIFT: i32 = 46782;
const PAULINA_EQUIPMENT_SET_R: i32 = 46919;
const ABELIUS_POWER: i32 = 32264;
const SAPYROS_POWER: i32 = 32265;
const ASHAGEN_POWER: i32 = 32266;
const CRANIGG_POWER: i32 = 32267;
const SOLTKREIG_POWER: i32 = 32268;
const NAVIAROPE_POWER: i32 = 32269;
const LEISTER_POWER: i32 = 32270;
const LAKCIS_POWER: i32 = 32271;
const TALK_TO_THE_MONK_OF_CHAOS_NYOU_CAN_LEARN_ABOUT_THE_REVELATION_SKILLS: i32 = 1803438;

/// The place of each god's power and the Balthus class it is for; the button is 272 + the place, the step 2 + the place.
const PLACES: [(&str, i32); 8] = [
    ("PowerOfAbelius", 139),
    ("PowerOfSapyros", 140),
    ("PowerOfKashnaga", 141),
    ("PowerOfCranigg", 142),
    ("PowerOfNaviarope", 145),
    ("PowerOfRaister", 144),
    ("PowerOfSoltkreig", 143),
    ("PowerOfLakcis", 146),
];
/// The button, the race, the class it gives.
const AWAKENINGS: [(i32, i32, i32); 34] = [
    (1, 0, 148),
    (1, 1, 150),
    (1, 2, 151),
    (10, 0, 149),
    (2, 0, 152),
    (2, 3, 154),
    (2, 4, 156),
    (2, 5, 157),
    (20, 0, 153),
    (21, 3, 155),
    (3, 0, 158),
    (3, 1, 159),
    (3, 2, 160),
    (3, 4, 161),
    (4, 0, 162),
    (4, 1, 163),
    (4, 2, 164),
    (4, 5, 165),
    (5, 0, 166),
    (5, 1, 168),
    (5, 2, 169),
    (5, 5, 170),
    (50, 0, 167),
    (6, 0, 171),
    (6, 1, 172),
    (6, 2, 173),
    (6, 3, 174),
    (60, 3, 175),
    (7, 0, 176),
    (7, 1, 177),
    (7, 2, 178),
    (8, 0, 179),
    (8, 1, 180),
    (8, 2, 181),
];
/// Where the player's class has its power.
fn place(ctx: &QuestCtx) -> Option<usize> {
    let class = ctx.player_class_id();
    PLACES.iter().position(|(_, of)| *of == class)
}
/// The page of the player's class: a to h, in the order of the places.
fn page(ctx: &QuestCtx, number: &str) -> Option<String> {
    let letter = char::from(b'a' + place(ctx)? as u8);
    Some(format!("stig_q10556_{number}{letter}.htm"))
}
/// The power of the god of an awakened class.
fn power(class_id: i32) -> i32 {
    match class_id {
        148..=151 => ABELIUS_POWER,
        152..=157 => SAPYROS_POWER,
        158..=161 => ASHAGEN_POWER,
        162..=165 => CRANIGG_POWER,
        166..=170 => SOLTKREIG_POWER,
        171..=175 => LEISTER_POWER,
        176..=178 => NAVIAROPE_POWER,
        _ => LAKCIS_POWER,
    }
}
/// `CommonSkill.PRODUCTION_CLAN_TRANSFER`: the awakening's flash.
const PRODUCTION_CLAN_TRANSFER: i32 = 5103;
/// `changeBalthusClass`: the awakened class, its gifts with `power` among them, and a minute to leave.
pub(super) fn change_balthus_class(ctx: &mut QuestCtx, class_id: i32, power: i32) {
    let player = ctx.player;
    ctx.set_class_id(class_id);
    ctx.unset_player_var("PLAYER_RACE");
    ctx.send_screen_message_npc_string_effect(
        TALK_TO_THE_MONK_OF_CHAOS_NYOU_CAN_LEARN_ABOUT_THE_REVELATION_SKILLS,
        2,
        5000,
        true,
    );
    // `MagicSkillUse(player, PRODUCTION_CLAN_TRANSFER, 1, 1000, 0)`.
    ctx.cast_visual_at(player, player, PRODUCTION_CLAN_TRANSFER, 1, 1000, 0);
    ctx.broadcast_social_action(20);
    ctx.give_items(AGATHION_GRIFFIN, 1);
    ctx.give_items(power, 1);
    ctx.give_items(CHAOS_POMANDER, 2);
    ctx.give_items(GRADUATION_GIFT, 1);
    ctx.give_items(PAULINA_EQUIPMENT_SET_R, 1);
    ctx.clean_skills_upon_awakening();
    ctx.send_skill_list();
    crate::game_loop::skills::ability::reset_abilities(ctx.world, player);
    crate::game_loop::character::player_info::broadcast_user_info(ctx.world, player);
    let instance = ctx.player_instance();
    if instance != 0 {
        ctx.finish_instance(instance, 1);
    }
}
/// The ask of the keepers' pages, "Seize Your Destiny"'s.
const AWAKENING_ASK: i32 = 10338;
/// The powers, in the order of the places.
const POWERS: [i32; 8] = [
    ABELIUS_POWER,
    SAPYROS_POWER,
    ASHAGEN_POWER,
    CRANIGG_POWER,
    NAVIAROPE_POWER,
    LEISTER_POWER,
    SOLTKREIG_POWER,
    LAKCIS_POWER,
];
pub struct Q10556ForgottenPowerStartOfFate;

impl QuestScript for Q10556ForgottenPowerStartOfFate {
    fn id(&self) -> i32 {
        10556
    }

    fn name(&self) -> &'static str {
        "Q10556_ForgottenPowerStartOfFate"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10556_ForgottenPowerStartOfFate"
    }

    fn start_npcs(&self) -> &[i32] {
        &[STIG]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[STIG]
    }

    fn menu_select_npcs(&self) -> &[i32] {
        &[
            STIG,
            MASTER_DEFENDER,
            MEELE_DAMAGE_DEALER,
            DAGGER_MASTER,
            BOW_MASTER,
            BUFF_MASTER,
            MASTER_WIZARD,
            MASTER_SUMMONER,
            MASTER_HEALER,
        ]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.player_race() == 6 {
            Some(ctx.no_quest_html())
        } else if !ctx.other_quest_completed("Q10555_ChargeAtAntharas") {
            Some("stig_q10556_02.htm".to_string())
        } else {
            None
        }
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "quest_accept" => {
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
                page(ctx, "04")
            }
            _ => None,
        }
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if ctx.is_completed() {
            return Some(ctx.already_completed_html());
        }
        let page = match (ctx.npc_id, ctx.cond()) {
            (_, _) if ctx.is_created() => "stig_q10556_01.htm",
            (_, _) if ctx.is_started() => {
                return page(ctx, "05");
            }
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }

    fn on_menu_select(&self, ctx: &mut QuestCtx, ask: i32, reply: i32) {
        if !ctx.has_qs() {
            return;
        }
        if ask == self.id() {
            if reply == 1 {
                ctx.show_html_file("stig_q10556_03.htm");
            } else if ctx.is_started()
                && let Some(place) = place(ctx)
                && reply == 272 + place as i32
            {
                ctx.set_cond(2 + place as i32, false);
                ctx.forward_script_event(PLACES[place].0, "enterInstance");
            }
            return;
        }
        if ask != AWAKENING_ASK || !ctx.is_started() {
            return;
        }
        let race = ctx.player_race();
        let Some(&(.., class_id)) = AWAKENINGS
            .iter()
            .find(|(button, of, _)| *button == reply && *of == race)
        else {
            return;
        };
        let gift = power(class_id);
        let mine =
            place(ctx).is_some_and(|place| ctx.cond() == 2 + place as i32 && gift == POWERS[place]);
        if mine {
            ctx.exit_quest(false, true);
            change_balthus_class(ctx, class_id, gift);
        }
    }
}

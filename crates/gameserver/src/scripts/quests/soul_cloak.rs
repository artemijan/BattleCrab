//! Olf Adams' three soul cloak quests: Zaken (10501), Freya (10502) and
//! Frintezza (10503) Embroidered Soul Cloak, ports of
//! `dist/game/data/scripts/quests/Q1050N_*EmbroideredSoulCloak/`.
//!
//! Each wants twenty soul fragments of one raid boss; every player of the
//! command channel (or party) on the quest and in range gets one to three
//! when the boss dies, and Olf Adams trades the twenty for the cloak. They
//! differ in the boss, the fragment, the cloak and the level.
//!
//! Each quest file holds its `SoulCloak` as `QUEST`; the logic is here once.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use network::server_packets::quest_sounds;

const OLF_ADAMS: i32 = 32612;
const FRAGMENT_COUNT: i64 = 20;

/// What one of the three differs from the others in.
pub(in crate::scripts) struct SoulCloak {
    pub id: i32,
    pub name: &'static str,
    pub html_dir: &'static str,
    /// The bosses whose death gives fragments: one, or Freya's two modes.
    pub bosses: &'static [i32],
    pub soul_fragment: i32,
    pub soul_cloak: i32,
    pub min_level: i32,
}

impl QuestScript for SoulCloak {
    fn id(&self) -> i32 {
        self.id
    }
    fn name(&self) -> &'static str {
        self.name
    }
    fn html_dir(&self) -> &'static str {
        self.html_dir
    }
    fn start_npcs(&self) -> &[i32] {
        &[OLF_ADAMS]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[OLF_ADAMS]
    }
    fn kill_npcs(&self) -> &[i32] {
        self.bosses
    }
    fn quest_items(&self) -> &[i32] {
        std::slice::from_ref(&self.soul_fragment)
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs()
            || !ctx.is_created()
            || ctx.player_level() < self.min_level
            || event != "32612-04.html"
        {
            return None;
        }
        ctx.start_quest();
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let page = if ctx.is_created() {
            if ctx.player_level() < self.min_level {
                "32612-02.html"
            } else {
                "32612-01.htm"
            }
        } else if ctx.is_completed() {
            "32612-03.html"
        } else if ctx.is_cond(1) {
            "32612-05.html"
        } else if ctx.is_cond(2) && ctx.quest_items_count(self.soul_fragment) >= FRAGMENT_COUNT {
            ctx.give_items(self.soul_cloak, 1);
            ctx.play_sound(quest_sounds::ITEMGET);
            ctx.exit_quest(false, true);
            "32612-06.html"
        } else {
            return Some(ctx.no_quest_html());
        };
        Some(page.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        // Java's `checkIfInRange(ALT_PARTY_RANGE, npc, player, false)`: the
        // height is not counted, so a member a floor above or below the boss
        // collects too.
        let range = ctx.world.cfg.character.alt_party_range;
        for player in ctx.players_for_each(true, true) {
            ctx.retarget(player);
            if !ctx.has_qs()
                || !ctx.is_started()
                || !ctx.is_cond(1)
                || !ctx.check_if_in_range(player, range, false)
            {
                continue;
            }
            let current = ctx.quest_items_count(self.soul_fragment);
            let count = i64::from(1 + ctx.roll(3));
            if count >= FRAGMENT_COUNT - current {
                ctx.give_items(self.soul_fragment, FRAGMENT_COUNT - current);
                ctx.set_cond(2, true);
            } else {
                ctx.give_items(self.soul_fragment, count);
                ctx.play_sound(quest_sounds::ITEMGET);
            }
        }
    }
}

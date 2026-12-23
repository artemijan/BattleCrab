//! `QuestCtx` item and reward primitives (`AbstractScript` ports): give,
//! take, drop-rate rolls, and the quest-flow combinators built on them.

use super::QuestCtx;
use super::add_quest_exp_and_sp;
use crate::data::item_data::ADENA_ID;
use crate::game_loop::character::faction::Faction;
use crate::game_loop::character::inventory::give_item_with_earned_message;
use crate::game_loop::character::inventory::take_items;
use crate::model::inventory::Inventory;
use crate::network::server_packets;
use crate::network::server_packets::quest_sounds;
use crate::world::World;
use tracing::warn;

impl<'w> QuestCtx<'w> {
    // --- item / reward primitives (AbstractScript ports) ------------------

    /// `getQuestItemsCount`.
    pub fn quest_items_count(&self, item_id: i32) -> i64 {
        self.world
            .objects
            .get_component::<Inventory>(&self.player)
            .map(|inv| inv.count_of(item_id))
            .unwrap_or(0)
    }

    /// `Quest.ownsAtLeastOneItem`; see [`owns_at_least_one_item`].
    pub fn owns_at_least_one_item(&self, item_ids: &[i32]) -> bool {
        owns_at_least_one_item(self.world, self.player, item_ids)
    }

    /// `Quest.giveItems(player, id, count)`: a quest-item template's count is
    /// scaled by `QuestItemDropAmountMultiplier` first.
    pub fn give_items(&mut self, item_id: i32, count: i64) {
        if self.simulated || count <= 0 {
            return;
        }
        // `ItemContainer.addItem` logs `Invalid ItemId` and returns null when
        // the datapack declares no template, so the player receives nothing.
        // The port's shared add path is lenient and would mint the item, which
        // matters whenever a script *checks* for what it just gave: `Q11000`'s
        // Rolento hands over two ids this dist does not define, and it is
        // precisely their absence that strands the quest at cond 8. Validating
        // here keeps quest scripts honest without touching the other give
        // paths (loot, admin…), whose fixtures rely on the leniency.
        let Some(template) = self.world.data.item_data.get(item_id) else {
            warn!("Invalid ItemId ({item_id}) requested by quest give_items");
            return;
        };
        let count = if template.is_quest_item {
            (count as f64 * self.world.cfg.rates.quest_item_drop_amount_multiplier) as i64
        } else {
            count
        };
        give_item_with_earned_message(self.world, self.client_id, self.player, item_id, count);
    }

    /// `AbstractScript.rewardItems` — the turn-in variant with the reward
    /// multipliers (`RateQuestRewardAdena` for adena, `RateQuestReward`
    /// otherwise; the per-EtcItem-type multiplier split is unported).
    pub fn reward_items(&mut self, item_id: i32, count: i64) {
        if self.simulated || count <= 0 {
            return;
        }
        let rate = if item_id == ADENA_ID {
            self.world.cfg.rates.rate_quest_reward_adena
        } else {
            self.world.cfg.rates.rate_quest_reward
        };
        let count = (count as f64 * rate) as i64;
        give_item_with_earned_message(self.world, self.client_id, self.player, item_id, count);
    }

    /// `AbstractScript.giveAdena`.
    pub fn give_adena(&mut self, count: i64, apply_rates: bool) {
        if apply_rates {
            self.reward_items(ADENA_ID, count);
        } else {
            self.give_items(ADENA_ID, count);
        }
    }

    /// The champion arm of `AbstractScript.giveItemRandomly` as a
    /// `(chance multiplier, amount multiplier)` pair — `(1.0, 1.0)` whenever
    /// the notifying NPC is absent, is not a champion, or the master gate is
    /// off. Adena and ancient adena take the `ADENAS_` pair, everything else
    /// the plain one; Java splits them because a 10× adena rate on a normal
    /// item would dwarf the intended reward.
    fn champion_quest_drop_mods(&self, item_id: i32) -> (f64, f64) {
        const ANCIENT_ADENA_ID: i32 = 5575;
        let cfg = &self.world.cfg.champion;
        // `npc != null` — `self.npc` is 0 for the script-driven calls that
        // have no NPC (timers, bypass handlers), and the component lookup also
        // fails once the corpse has decayed.
        let is_champion = cfg.enable
            && self
                .world
                .objects
                .get_component::<crate::model::npc::Npc>(&self.npc)
                .is_some_and(|n| n.champion);
        if !is_champion {
            return (1.0, 1.0);
        }
        if item_id == ADENA_ID || item_id == ANCIENT_ADENA_ID {
            (cfg.adenas_rewards_chance, cfg.adenas_rewards_amount)
        } else {
            (cfg.rewards_chance, cfg.rewards_amount)
        }
    }

    /// `AbstractScript.giveItemRandomly(player, npc, id, amount, limit,
    /// chance, playSound)`: chance and amount ×`RateQuestDrop`, capped at
    /// `limit`; returns true when the limit is (already) reached — the
    /// "collection finished" signal quests key `setCond` off.
    ///
    /// A champion kill multiplies both on top of the quest rate, exactly as
    /// the death-drop path does — Java repeats the whole champion arm here
    /// because quest items never pass through `NpcTemplate.calculateDrops`.
    /// Without it a champion was a pure penalty on a collection quest: ten
    /// times the HP for the same drop rate.
    pub fn give_item_randomly(
        &mut self,
        item_id: i32,
        amount: i64,
        limit: i64,
        chance: f64,
        play_sound: bool,
    ) -> bool {
        self.give_item_randomly_range(item_id, amount, amount, limit, chance, play_sound)
    }

    /// The `giveItemRandomly(player, itemId, amount, limit, chance,
    /// playSound)` overload, which passes no NPC: a champion's kill brings
    /// no champion bonus.
    pub fn give_item_randomly_without_npc(
        &mut self,
        item_id: i32,
        amount: i64,
        limit: i64,
        chance: f64,
        play_sound: bool,
    ) -> bool {
        let npc = std::mem::replace(&mut self.npc, 0);
        let given = self.give_item_randomly(item_id, amount, limit, chance, play_sound);
        self.npc = npc;
        given
    }

    /// The `minAmount, maxAmount` overload of [`Self::give_item_randomly`]:
    /// the amount is rolled in `min..=max` (both ×`RateQuestDrop` and the
    /// champion amount) before the chance roll, unless the two are equal.
    pub fn give_item_randomly_range(
        &mut self,
        item_id: i32,
        min: i64,
        max: i64,
        limit: i64,
        chance: f64,
        play_sound: bool,
    ) -> bool {
        if self.simulated {
            return false;
        }
        let current = self.quest_items_count(item_id);
        if limit > 0 && current >= limit {
            return true;
        }
        let rate = self.world.cfg.rates.quest_item_drop_amount_multiplier;
        // Java truncates to `long` *before* the champion multiply and again
        // after (`long *= double` is a narrowing compound assignment), so the
        // two casts below are both load-bearing for byte-parity on the amount.
        // The multiplier scales the amount only; the chance is the script's.
        let mut min = (min as f64 * rate) as i64;
        let mut max = (max as f64 * rate) as i64;
        let mut chance_with_bonus = chance;
        // `(npc != null) && Config.CHAMPION_ENABLE && npc.isChampion()`.
        let (champ_chance, champ_amount) = self.champion_quest_drop_mods(item_id);
        chance_with_bonus *= champ_chance;
        min = (min as f64 * champ_amount) as i64;
        max = (max as f64 * champ_amount) as i64;
        // `Rnd.get(min, max)`, inclusive.
        let mut amount_to_give = if min == max {
            min
        } else {
            min + i64::from(self.world.roll((max - min + 1) as i32))
        };
        let random = self.world.roll_f64();
        if chance_with_bonus >= random && amount_to_give > 0 {
            if limit > 0 && current + amount_to_give > limit {
                amount_to_give = limit - current;
            }
            give_item_with_earned_message(
                self.world,
                self.client_id,
                self.player,
                item_id,
                amount_to_give,
            );
            if current + amount_to_give == limit {
                if play_sound {
                    self.play_sound(quest_sounds::MIDDLE);
                }
                return true;
            }
            if play_sound {
                self.play_sound(quest_sounds::ITEMGET);
            }
            return limit <= 0;
        }
        false
    }

    /// `AbstractScript.takeItems` (negative count = all). Returns whether
    /// anything was taken.
    pub fn take_items(&mut self, item_id: i32, count: i64) -> bool {
        if self.simulated {
            return false;
        }
        take_items(self.world, self.client_id, self.player, item_id, count)
    }

    /// `AbstractScript.addExpAndSp` — quest XP/SP with the
    /// `RateQuestRewardXP/SP` multipliers.
    pub fn add_exp_and_sp(&mut self, exp: i64, sp: i64) {
        if self.simulated {
            return;
        }
        add_quest_exp_and_sp(self.world, self.player, exp, sp);
    }

    /// `player.addExpAndSp(exp, sp)`: as they are, without the quest rates.
    pub fn add_plain_exp_and_sp(&mut self, exp: i64, sp: i64) {
        if self.simulated {
            return;
        }
        crate::game_loop::death::add_exp_and_sp(
            self.world,
            self.player,
            exp as f64,
            sp as f64,
            false,
        );
    }

    /// `player.getFactionLevel(faction)`.
    pub fn faction_level(&self, faction: Faction) -> i32 {
        crate::game_loop::character::faction::level(self.world, self.player, faction)
    }

    /// `Quest.addFactionPoints(player, faction, points)`, with the
    /// `RateQuestRewardFP` multiplier.
    pub fn add_faction_points(&mut self, faction: Faction, points: i32) {
        if self.simulated {
            return;
        }
        let points = (f64::from(points) * self.world.cfg.rates.rate_quest_reward_fp) as i32;
        crate::game_loop::character::faction::add_points(self.world, self.player, faction, points);
    }

    // --- misc --------------------------------------------------------------

    pub fn play_sound(&mut self, sound: &str) {
        let pkt = server_packets::play_sound(sound);
        self.send(pkt);
    }

    /// `player.sendPacket(new SocialAction(player.getObjectId(), id))` — the
    /// victory animation the class-path quests play on completion. Java uses
    /// `sendPacket`, not a broadcast, so only the player sees it.
    pub fn social_action(&mut self, action_id: i32) {
        let pkt = server_packets::social_action(self.player, action_id);
        self.send(pkt);
    }

    /// `player.broadcastSocialAction(id)`: the emote to everyone around,
    /// the player included.
    pub fn broadcast_social_action(&mut self, action_id: i32) {
        if self.simulated {
            return;
        }
        let pkt = server_packets::social_action(self.player, action_id);
        crate::game_loop::net::broadcast::broadcast_from(self.world, self.player, &pkt);
    }

    /// `Rnd.get(bound)` through the world RNG (test-forceable).
    pub fn roll(&self, bound: i32) -> i32 {
        self.world.roll(bound)
    }

    pub fn player_level(&self) -> i32 {
        self.world
            .objects
            .get_component::<crate::model::Player>(&self.player)
            .map(|p| p.level)
            .unwrap_or(0)
    }

    /// Hand over one `item_id` and advance to `next_cond` once `target` of them
    /// have been collected — the body of every "kill things until you have N"
    /// quest's `onKill`.
    ///
    /// The sound is the tell that this is one pattern rather than a dozen
    /// similar ones: `ITEMGET` plays on every drop **except** the last, because
    /// [`set_cond`](Self::set_cond) plays `MIDDLE` itself and Java never stacks
    /// the two. A hand-written copy that plays `ITEMGET` unconditionally is
    /// audibly wrong at exactly one moment per quest, which is precisely the
    /// kind of thing that survives review.
    ///
    /// The `==` is Java's, not a `>=`: an inventory already over the target
    /// (a second quest that shares the item, a GM `//give`) does not advance
    /// the condition here.
    pub fn collect_toward(&mut self, item_id: i32, target: i64, next_cond: i32) {
        self.give_items(item_id, 1);
        if self.quest_items_count(item_id) == target {
            self.set_cond(next_cond, true);
        } else {
            self.play_sound(quest_sounds::ITEMGET);
        }
    }

    /// [`collect_toward`](Self::collect_toward) behind the guard every farming
    /// `onKill` opens with: a live state sitting on exactly `cond`. The whole
    /// body of the Pet Ticket trio's (42/43/44) `onKill`, where the item id is
    /// the only thing that differs between them.
    pub fn collect_toward_on_cond(&mut self, cond: i32, item_id: i32, target: i64, next_cond: i32) {
        if !self.has_qs() || !self.is_cond(cond) {
            return;
        }
        self.collect_toward(item_id, target, next_cond);
    }

    /// Java `addCondLevel(min, max, html)` — a two-sided level gate, shaped as
    /// the `Some(html)` a `start_condition_html` returns when the gate refuses.
    ///
    /// Both bounds are inclusive, matching Java.
    pub fn cond_level(&self, min: i32, max: i32, html: &str) -> Option<String> {
        let level = self.player_level();
        (level < min || level > max).then(|| html.to_string())
    }
}

/// `Quest.ownsAtLeastOneItem`: any of `item_ids` held anywhere the player owns
/// things: the inventory, the warehouse, the summoned pet, a letter in the
/// inbox or outbox (with mail allowed), or an auction house listing. Java's
/// servitors carry no inventory, so they add nothing.
pub(crate) fn owns_at_least_one_item(w: &World, player: i32, item_ids: &[i32]) -> bool {
    let holds = |inv: &Inventory| item_ids.iter().any(|&id| inv.first_of_item(id).is_some());
    if w.objects
        .get_component::<Inventory>(&player)
        .is_some_and(holds)
        || w.objects
            .get_component::<crate::model::inventory::Warehouse>(&player)
            .is_some_and(|wh| holds(&wh.0))
    {
        return true;
    }
    if crate::game_loop::servitor::active_pet_collar(w, player).is_some()
        && w.objects
            .get_component::<crate::model::inventory::PetInventory>(&player)
            .is_some_and(|pet| holds(&pet.0))
    {
        return true;
    }
    if w.cfg.general.allow_mail {
        let letters = w
            .mail
            .inbox(player)
            .into_iter()
            .chain(w.mail.outbox(player));
        for m in letters {
            if w.mail.attachments.get(&m.id).is_some_and(holds) {
                return true;
            }
        }
    }
    item_ids
        .iter()
        .any(|&id| w.commission.has_item_id(player, id))
}

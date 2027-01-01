use super::QuestCtx;
use super::add_quest_exp_and_sp;
use crate::game_loop::character::inventory::earned_line;
use crate::game_loop::character::inventory::give_item_carrying;
use crate::game_loop::character::inventory::give_item_with_earned_message;
use crate::game_loop::character::inventory::send_disappeared;
use crate::game_loop::character::inventory::take_items;
use crate::game_loop::world::World;
use commons::number::ToNumber;
use data::enums::Faction;
use data::item_data::ADENA_ID;
use data::model::inventory::Inventory;
use network::server_packets;
use network::server_packets::SmParam;
use network::server_packets::quest_sounds;
use network::server_packets::sm_ids;
use tracing::warn;

impl QuestCtx<'_> {
    pub fn quest_items_count(&self, item_id: i32) -> i64 {
        self.world
            .comp_opt::<Inventory>(self.player)
            .map_or(0, |inv| inv.count_of(item_id))
    }

    pub fn holds_all(&self, items: &[i32]) -> bool {
        items.iter().all(|&item| self.quest_items_count(item) > 0)
    }

    pub fn holds_each(&self, items: &[(i32, i64)]) -> bool {
        let held = |&(item, count): &(i32, i64)| self.quest_items_count(item) >= count;
        items.iter().all(held)
    }

    pub fn give_missing(&mut self, item: i32) {
        if self.quest_items_count(item) == 0 {
            self.give_items(item, 1);
        }
    }

    pub fn owns_at_least_one_item(&self, item_ids: &[i32]) -> bool {
        owns_at_least_one_item(self.world, self.player, item_ids)
    }

    pub fn give_items(&mut self, item_id: i32, count: i64) {
        if self.simulated || count <= 0 {
            return;
        }
        // An id without a template gives nothing: quests check for what they
        // were just given.
        let Some(template) = self.world.data.item_data.get(item_id) else {
            warn!("Invalid ItemId ({item_id}) requested by quest give_items");
            return;
        };
        let count = if template.is_quest_item {
            (count.to_f64() * self.world.cfg.rates.quest_item_drop_amount_multiplier).to_i64()
        } else {
            count
        };
        give_item_with_earned_message(self.world, self.client_id, self.player, item_id, count);
    }

    /// With `UseQuestRewardMultipliers` on, weapons and armor are never
    /// multiplied.
    pub fn reward_items(&mut self, item_id: i32, count: i64) {
        use data::item_data::kinds::{EtcItemType, ItemKind};
        if self.simulated || count <= 0 {
            return;
        }
        let Some(template) = self.world.data.item_data.get(item_id) else {
            return;
        };
        let rates = &self.world.cfg.rates;
        let rate = if item_id == ADENA_ID {
            Some(rates.rate_quest_reward_adena)
        } else if rates.use_quest_reward_multipliers {
            (template.kind == ItemKind::Etc).then_some(match template.etc_item_type {
                EtcItemType::Potion => rates.rate_quest_reward_potion,
                EtcItemType::EnchtWp | EtcItemType::EnchtAm | EtcItemType::Scroll => {
                    rates.rate_quest_reward_scroll
                }
                EtcItemType::Recipe => rates.rate_quest_reward_recipe,
                EtcItemType::Material => rates.rate_quest_reward_material,
                _ => rates.rate_quest_reward,
            })
        } else {
            Some(rates.rate_quest_reward)
        };
        let count = rate.map_or(count, |r| (count.to_f64() * r).to_i64());
        give_item_with_earned_message(self.world, self.client_id, self.player, item_id, count);
    }

    pub fn give_adena(&mut self, count: i64, apply_rates: bool) {
        if apply_rates {
            self.reward_items(ADENA_ID, count);
        } else {
            self.give_items(ADENA_ID, count);
        }
    }

    fn champion_quest_drop_mods(&self, item_id: i32) -> (f64, f64) {
        const ANCIENT_ADENA_ID: i32 = 5575;
        let cfg = &self.world.cfg.champion;
        let is_champion = cfg.enable
            && self
                .world
                .comp_is::<data::model::npc::Npc>(self.npc, |n| n.champion);
        if !is_champion {
            return (1.0, 1.0);
        }
        if item_id == ADENA_ID || item_id == ANCIENT_ADENA_ID {
            (cfg.adenas_rewards_chance, cfg.adenas_rewards_amount)
        } else {
            (cfg.rewards_chance, cfg.rewards_amount)
        }
    }

    /// Returns true when `limit` is (already) reached.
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
        // Truncate both before and after the champion multiply; it scales the
        // amount only, not the chance.
        let mut min = (min.to_f64() * rate).to_i64();
        let mut max = (max.to_f64() * rate).to_i64();
        let mut chance_with_bonus = chance;
        let (champ_chance, champ_amount) = self.champion_quest_drop_mods(item_id);
        chance_with_bonus *= champ_chance;
        min = (min.to_f64() * champ_amount).to_i64();
        max = (max.to_f64() * champ_amount).to_i64();
        let mut amount_to_give = if min == max {
            min
        } else {
            min + i64::from(self.world.roll((max - min + 1).to_i32()))
        };
        let random = self.world.roll_f64();
        if chance_with_bonus >= random && amount_to_give > 0 && self.has_room_for(item_id) {
            if limit > 0 && current + amount_to_give > limit {
                amount_to_give = limit - current;
            }
            let sm = earned_line(item_id, amount_to_give);
            let src = data::model::inventory::ItemInstance::detached(0, item_id, amount_to_give, 0);
            give_item_carrying(
                self.world,
                self.client_id,
                self.player,
                item_id,
                amount_to_give,
                &src,
                sm,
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

    fn has_room_for(&self, item_id: i32) -> bool {
        let stack_held = self
            .world
            .comp_opt::<Inventory>(self.player)
            .and_then(|inv| inv.first_of_item(item_id))
            .is_some()
            && self
                .world
                .data
                .item_data
                .get(item_id)
                .is_some_and(|t| t.is_stackable);
        let quest_item = self
            .world
            .data
            .item_data
            .get(item_id)
            .is_some_and(|t| t.is_quest_item);
        crate::game_loop::stats::weight::validate_capacity_of(
            self.world,
            self.player,
            i64::from(!stack_held),
            quest_item,
        )
    }

    /// A negative `count` takes all. Returns whether anything was taken.
    pub fn take_items(&mut self, item_id: i32, count: i64) -> bool {
        if self.simulated {
            return false;
        }
        let before = self.quest_items_count(item_id);
        if !take_items(self.world, self.client_id, self.player, item_id, count) {
            return false;
        }
        let removed = before - self.quest_items_count(item_id);
        if item_id == ADENA_ID {
            crate::game_loop::helpers::send_sm_to_client(
                self.world,
                self.client_id,
                sm_ids::S1_ADENA_DISAPPEARED,
                &[SmParam::Long(removed)],
            );
        } else {
            send_disappeared(self.world, self.client_id, item_id, removed);
        }
        true
    }

    pub fn add_exp_and_sp(&mut self, exp: i64, sp: i64) {
        self.act(|ctx| add_quest_exp_and_sp(ctx.world, ctx.player, exp, sp));
    }

    pub fn add_plain_exp_and_sp(&mut self, exp: i64, sp: i64) {
        self.act(|ctx| {
            crate::game_loop::death::add_exp_and_sp(
                ctx.world,
                ctx.player,
                exp.to_f64(),
                sp.to_f64(),
                false,
            );
        });
    }

    pub fn faction_level(&self, faction: Faction) -> i32 {
        crate::game_loop::character::faction::level(self.world, self.player, faction)
    }

    /// For a check that closes something: met while the factions are off, as
    /// nobody could raise the level.
    pub fn faction_trusts(&self, faction: Faction, level: i32) -> bool {
        !self.world.cfg.character.factions_enabled || self.faction_level(faction) >= level
    }

    pub fn add_faction_points(&mut self, faction: Faction, points: i32) {
        self.act(|ctx| {
            let points = (f64::from(points) * ctx.world.cfg.rates.rate_quest_reward_fp).to_i32();
            crate::game_loop::character::faction::add_points(
                ctx.world, ctx.player, faction, points,
            );
        });
    }

    pub fn play_sound(&mut self, sound: &str) {
        let pkt = server_packets::play_sound(sound);
        self.send(pkt);
    }

    pub fn social_action(&mut self, action_id: i32) {
        let pkt = server_packets::social_action(self.player, action_id);
        self.send(pkt);
    }

    pub fn broadcast_social_action(&mut self, action_id: i32) {
        self.act(|ctx| {
            let pkt = server_packets::social_action(ctx.player, action_id);
            crate::game_loop::net::broadcast::broadcast_from(ctx.world, ctx.player, &pkt);
        });
    }

    pub fn roll(&self, bound: i32) -> i32 {
        self.world.roll(bound)
    }

    pub fn pick<'a, T>(&self, among: &'a [T]) -> &'a T {
        self.world.pick(among)
    }

    pub fn player_level(&self) -> i32 {
        self.world
            .comp_or(self.player, 0, |p: &data::model::Player| p.level)
    }

    /// The sound differs on the last item because `set_cond` plays its own.
    /// `==`, not `>=`: an inventory already past `target` does not advance the
    /// cond.
    pub fn collect_toward(&mut self, item_id: i32, target: i64, next_cond: i32) {
        self.give_items(item_id, 1);
        if self.quest_items_count(item_id) == target {
            self.set_cond(next_cond, true);
        } else {
            self.play_sound(quest_sounds::ITEMGET);
        }
    }

    pub fn collect_toward_on_cond(&mut self, cond: i32, item_id: i32, target: i64, next_cond: i32) {
        if !self.has_qs() || !self.is_cond(cond) {
            return;
        }
        self.collect_toward(item_id, target, next_cond);
    }

    /// `Some(html)` when the player's level is outside `min..=max`.
    pub fn cond_level(&self, min: i32, max: i32, html: &str) -> Option<String> {
        let level = self.player_level();
        (level < min || level > max).then(|| html.to_string())
    }
}

/// Looks everywhere the player keeps items: inventory, warehouse, pet, mail and
/// auction listings.
pub(crate) fn owns_at_least_one_item(w: &World, player: i32, item_ids: &[i32]) -> bool {
    let holds = |inv: &Inventory| item_ids.iter().any(|&id| inv.first_of_item(id).is_some());
    if w.objects
        .get_component::<Inventory>(&player)
        .is_some_and(holds)
        || w.objects
            .get_component::<data::model::inventory::Warehouse>(&player)
            .is_some_and(|wh| holds(&wh.0))
    {
        return true;
    }
    if crate::game_loop::servitor::active_pet_collar(w, player).is_some()
        && w.objects
            .get_component::<data::model::inventory::PetInventory>(&player)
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

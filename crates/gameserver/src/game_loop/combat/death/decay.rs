//! The player half of `DecayTaskManager` and `Creature.onDecay`.
//!
//! `Player.doDie` gives a corpse a clock only in a timed hunting zone (ten
//! minutes, `TimeRestrictFieldDieLimitTime`) or with `DisconnectAfterDeath`
//! (an hour, `ExFieldDieLimitTime(3600)`). An offline player's corpse gets ten
//! seconds instead with `OfflinePlayLogoutOnDeath`. That option rides on the
//! same two gates, so outside a timed zone with `DisconnectAfterDeath` off it
//! does nothing, and in a timed zone its corpse goes to town rather than
//! leaving. When the clock runs out, a corpse in a timed zone is sent to town;
//! otherwise, with `DisconnectAfterDeath`, the player is disconnected with
//! "60 min. have passed…" whatever the delay was. A revive cancels the clock
//! and, with `DisconnectAfterDeath`, clears the client's with
//! `ExFieldDieLimitTime(0)`.

use crate::game_loop::helpers;
use crate::model::components::player::PlayerCorpse;
use crate::network::server_packets as sp;
use crate::scheduler::{ScheduledTask, ms_to_ticks};
use crate::world::World;

/// `DecayTaskManager.PLAYER_DEATH_DISCONNECT_TIME`.
const PLAYER_DEATH_DISCONNECT_TIME_S: i32 = 3600;
/// The timed zones' corpse time.
const TIMED_HUNTING_DECAY_S: i32 = 600;
/// `OfflinePlayLogoutOnDeath`'s corpse time.
const OFFLINE_PLAY_DECAY_S: i32 = 10;

/// `Player.doDie`'s tail: `DecayTaskManager.add` and the client's clock.
pub(crate) fn on_player_death(world: &mut World, oid: i32) {
    let timed = crate::game_loop::space::timed_hunting::in_timed_hunting_zone(world, oid);
    let disconnect_after_death = world.cfg.character.disconnect_after_death;
    if !timed && !disconnect_after_death {
        return;
    }
    let seconds = if world.cfg.offline_play.logout_on_death
        && crate::game_loop::automation::offline_play::is_offline_play(world, oid)
    {
        OFFLINE_PLAY_DECAY_S
    } else if timed {
        TIMED_HUNTING_DECAY_S
    } else {
        PLAYER_DEATH_DISCONNECT_TIME_S
    };
    let seq = world.next_request_seq();
    world.objects.add_components(&oid, PlayerCorpse(seq));
    world.scheduler.schedule(
        world.tick + ms_to_ticks(i64::from(seconds) * 1000),
        ScheduledTask::PlayerDecay {
            player_oid: oid,
            seq,
        },
    );
    let clock = if timed {
        sp::ex_time_restrict_field_die_limit_time()
    } else {
        sp::ex_field_die_limit_time(PLAYER_DEATH_DISCONNECT_TIME_S)
    };
    helpers::send_to_player(world, oid, clock);
}

/// `Player.doRevive`: `DecayTaskManager.cancel`, and the client's clock
/// cleared with `DisconnectAfterDeath`.
pub(crate) fn on_player_revive(world: &mut World, oid: i32) {
    world.objects.remove_component::<PlayerCorpse>(&oid);
    if world.cfg.character.disconnect_after_death {
        helpers::send_to_player(world, oid, sp::ex_field_die_limit_time(0));
    }
}

/// `Creature.onDecay` for a player: to town from a timed zone, or with
/// `DisconnectAfterDeath` out of the game (`isOnline()` holds for anyone in
/// the world).
pub(crate) fn handle_player_decay(world: &mut World, oid: i32, seq: u64) {
    if !world
        .objects
        .get_component::<PlayerCorpse>(&oid)
        .is_some_and(|c| c.0 == seq)
    {
        return;
    }
    world.objects.remove_component::<PlayerCorpse>(&oid);
    if !helpers::is_dead(world, oid) {
        return;
    }
    if crate::game_loop::space::timed_hunting::in_timed_hunting_zone(world, oid) {
        crate::game_loop::space::timed_hunting::decay_to_town(world, oid);
    } else if world.cfg.character.disconnect_after_death {
        crate::game_loop::net::store_and_delete(
            world,
            oid,
            Some(sp::system_message_with(
                sp::sm_ids::SIXTY_MIN_HAVE_PASSED_AFTER_THE_DEATH_OF_YOUR_CHARACTER_SO_YOU_WERE_DISCONNECTED_FROM_THE_GAME,
                &[],
            )),
        );
    }
}

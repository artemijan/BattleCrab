//! Guard clauses for admin and bypass handlers: resolvers return `Option` and
//! pick no message, because the refusal message differs per call site.

use crate::game_loop::helpers;
use crate::game_loop::world::World;
use network::server_packets::{SmParam, sm_ids};

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Reject {
    Sm(i16),
    Msg(String),
}

pub(crate) type Guard<T> = Result<T, Reject>;

pub(crate) trait OrReject<T> {
    fn or_sm(self, message_id: i16) -> Guard<T>;
    fn or_msg(self, text: impl Into<String>) -> Guard<T>;
}

impl<T> OrReject<T> for Option<T> {
    fn or_sm(self, message_id: i16) -> Guard<T> {
        self.ok_or(Reject::Sm(message_id))
    }

    fn or_msg(self, text: impl Into<String>) -> Guard<T> {
        self.ok_or_else(|| Reject::Msg(text.into()))
    }
}

pub(crate) fn report(world: &World, client_id: u32, reject: Reject) {
    match reject {
        Reject::Sm(id) => helpers::send_sm_to_client(world, client_id, id, &[]),
        Reject::Msg(text) => {
            helpers::send_sm_to_client(world, client_id, sm_ids::S1_2, &[SmParam::Text(text)]);
        }
    }
}

pub(crate) type Command = fn(&mut World, u32, i32, &[&str]) -> Guard<()>;

pub(crate) fn run(world: &mut World, client_id: u32, object_id: i32, args: &[&str], cmd: Command) {
    let result = cmd(world, client_id, object_id, args);
    finish(world, client_id, result);
}

pub(crate) fn finish(world: &World, client_id: u32, result: Guard<()>) {
    if let Err(reject) = result {
        report(world, client_id, reject);
    }
}

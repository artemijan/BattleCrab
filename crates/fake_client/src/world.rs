//! What the client knows of the world, kept from the packets alone.
//!
//! The decoders follow Java's `writeImpl`s field by field and must consume a
//! packet to its last byte: a field too many or too few is what crashes the real
//! client, so it is recorded as a fault and fails the run.

use std::collections::{BTreeMap, HashMap};

use commons::network::PacketReader;
use commons::unsigned::ToUnsigned;

use crate::opcodes;

#[derive(Default, Clone, Debug)]
pub struct Npc {
    pub id: i32,
    pub name: String,
    pub title: String,
    pub pos: [i32; 3],
    pub attackable: bool,
    pub hp: i32,
    pub max_hp: i32,
    pub dead: bool,
}

#[derive(Clone, Debug)]
pub struct Item {
    pub id: i32,
    pub count: i64,
    pub equipped: bool,
    pub enchant: u8,
}

#[derive(Default, Clone, Debug)]
pub struct Stats {
    pub p_atk: i32,
    pub p_def: i32,
    pub m_atk: i32,
    pub m_def: i32,
    pub p_atk_spd: i32,
    pub m_atk_spd: i32,
}

/// Something that happened, as opposed to a state. `expect` looks at those since
/// the last action.
#[derive(Clone, Debug)]
pub enum Event {
    Html(String),
    Tutorial(String),
    Sm(i32, Vec<String>),
    Say(String, String),
    NpcSay(i32, String),
    Screen(i32, String),
    Teleport([i32; 3]),
    Died(i32),
    /// attacker, target, damage (0 on a miss)
    Hit(i32, i32, i32),
    /// caster, target, skill, level
    Cast(i32, i32, i32, i32),
    Dialog(i32),
    PartyAsk(String),
    TradeAsk(i32),
    Packet(String),
}

#[derive(Default)]
pub struct World {
    pub oid: i32,
    pub name: String,
    pub level: i32,
    pub class: i32,
    pub pos: [i32; 3],
    pub hp: i32,
    pub mp: i32,
    pub cp: i32,
    pub max_hp: i32,
    pub max_mp: i32,
    pub max_cp: i32,
    pub exp: i64,
    pub sp: i64,
    pub run_speed: i32,
    pub speed_mult: f64,
    pub stats: Stats,
    pub dead: bool,
    pub target: i32,
    pub npcs: HashMap<i32, Npc>,
    pub players: HashMap<i32, (String, [i32; 3])>,
    /// Doors, town maps and flagpoles: object id to their id in the datapack.
    pub statics: HashMap<i32, i32>,
    pub ground: HashMap<i32, (i32, i64, [i32; 3])>,
    pub items: BTreeMap<i32, Item>,
    pub skills: BTreeMap<i32, i32>,
    /// quest id to its condition bit set
    pub quests: BTreeMap<i32, i32>,
    pub buffs: BTreeMap<i32, i32>,
    pub party: BTreeMap<i32, String>,
    /// The open dialog window and the NPC that owns it.
    pub html: Option<(i32, String)>,
    pub tutorial: Option<String>,
    pub dialog: Option<(i32, i32)>,
    pub shop: Option<(i32, Vec<(i32, i64)>)>,
    /// A teleport the client has not answered with `Appearing` yet.
    pub appearing: bool,
    pub events: Vec<Event>,
    /// Packets the layouts here cannot account for to the byte.
    pub faults: Vec<String>,
}

type R<'a, 'b> = &'a mut PacketReader<'b>;

fn pos(r: R) -> Option<[i32; 3]> {
    r.read_i32_array::<3>()
}

fn skip(r: R, n: usize) -> Option<()> {
    r.read_bytes(n).map(|_| ())
}

/// `AbstractItemPacket.writeItem`.
fn item(r: R) -> Option<(i32, Item)> {
    let mask = r.read_u8()?;
    let oid = r.read_i32()?;
    let id = r.read_i32()?;
    r.read_u8()?; // location
    let count = r.read_i64()?;
    skip(r, 2)?; // type 2, custom type
    let equipped = r.read_i16()? != 0;
    r.read_i64()?; // body part
    let enchant = r.read_u8()?;
    skip(r, 1 + 4 + 4 + 3)?; // custom type 2, mana, time, available, two zeros
    if mask & 1 != 0 {
        skip(r, 8)?; // augmentation
    }
    if mask & 2 != 0 {
        skip(r, 16)?; // attributes
    }
    if mask & 4 != 0 {
        skip(r, 12)?; // enchant options
    }
    if mask & 8 != 0 {
        skip(r, 4)?; // appearance
    }
    if mask & 16 != 0 {
        for _ in 0..2 {
            let n = r.read_u8()?;
            skip(r, usize::from(n) * 4)?;
        }
    }
    Some((
        oid,
        Item {
            id,
            count,
            equipped,
            enchant,
        },
    ))
}

fn inventory_block(r: R) -> Option<()> {
    let n = r.read_i16()?;
    if n > 0 {
        skip(r, 1 + n.to_usize() * 4)?;
    }
    Some(())
}

/// The parameters of a `SystemMessage` (byte types) or a `ConfirmDlg` (int).
fn params(r: R, n: i32, wide: bool) -> Option<Vec<String>> {
    let mut out = Vec::new();
    for _ in 0..n {
        let kind = if wide {
            r.read_i32()?
        } else {
            i32::from(r.read_u8()?)
        };
        out.push(match kind {
            0 | 12 => r.read_string()?,
            1 => r.read_i32()?.to_string(),
            2 => format!("npc:{}", r.read_i32()? - 1_000_000),
            3 => format!("item:{}", r.read_i32()?),
            4 => {
                let id = r.read_i32()?;
                let level = r.read_i16()?;
                r.read_i16()?;
                format!("skill:{id}-{level}")
            }
            5 | 10 | 13 | 15 => r.read_i16()?.to_string(),
            6 => r.read_i64()?.to_string(),
            7 | 16 => format!("{:?}", pos(r)?),
            9 | 20 | 24 => r.read_u8()?.to_string(),
            11 => format!("door:{}", r.read_i32()?),
            _ => return None,
        });
    }
    Some(out)
}

impl World {
    pub fn push(&mut self, e: Event) {
        self.events.push(e);
    }

    /// Takes a packet in. A layout that does not fit is noted in `faults`.
    pub fn take(&mut self, p: &[u8]) {
        let name = opcodes::name(p);
        self.push(Event::Packet(name.clone()));
        if p.is_empty() {
            self.faults.push("an empty packet".into());
            return;
        }
        let mut r = PacketReader::new(&p[1..]);
        let known = self.decode(p[0], &mut r);
        let left = r.remaining();
        match known {
            Some(true) if left == 0 => {}
            Some(false) => {}
            Some(true) => self.faults.push(format!(
                "{name}: {left} byte(s) after the last field ({} in all)",
                p.len()
            )),
            None => self.faults.push(format!(
                "{name}: ends before its last field ({} bytes): {:02x?}",
                p.len(),
                &p[..p.len().min(64)]
            )),
        }
    }

    /// `Some(true)` decoded, `Some(false)` not a packet this follows, `None` cut
    /// short.
    fn decode(&mut self, op: u8, r: R) -> Option<bool> {
        match op {
            0x00 => {
                let oid = r.read_i32()?;
                skip(r, 9 * 4 + 1 + 4)?;
                let n = r.read_i32()?;
                skip(r, n.to_usize() * 4)?;
                if oid == self.oid {
                    self.dead = true;
                }
                if let Some(n) = self.npcs.get_mut(&oid) {
                    n.dead = true;
                }
                self.push(Event::Died(oid));
            }
            0x01 => {
                let oid = r.read_i32()?;
                if oid == self.oid {
                    self.dead = false;
                }
            }
            0x05 => {
                let (oid, id, at) = (r.read_i32()?, r.read_i32()?, pos(r)?);
                r.read_i32()?;
                let count = r.read_i64()?;
                skip(r, 4 + 3)?;
                self.ground.insert(oid, (id, count, at));
            }
            0x16 => {
                r.read_i32()?;
                let (oid, id, at) = (r.read_i32()?, r.read_i32()?, pos(r)?);
                r.read_u8()?;
                let count = r.read_i64()?;
                skip(r, 4)?;
                self.ground.insert(oid, (id, count, at));
            }
            0x17 => {
                r.read_i32()?;
                let oid = r.read_i32()?;
                pos(r)?;
                self.ground.remove(&oid);
            }
            0x08 => {
                let oid = r.read_i32()?;
                r.read_u8()?;
                self.npcs.remove(&oid);
                self.players.remove(&oid);
                self.ground.remove(&oid);
                self.statics.remove(&oid);
            }
            0x9F => {
                let id = r.read_i32()?;
                let oid = r.read_i32()?;
                r.read_i32_array::<9>()?;
                self.statics.insert(oid, id);
            }
            0x0C => self.npc_info(r)?,
            0x11 => self.item_list(r)?,
            0x21 => {
                skip(r, 5)?;
                let n = r.read_i32()?;
                for _ in 0..n {
                    let change = r.read_i16()?;
                    let (oid, i) = item(r)?;
                    if change == 3 {
                        self.items.remove(&oid);
                    } else {
                        self.items.insert(oid, i);
                    }
                }
            }
            0x18 => self.status_update(r)?,
            0x19 => {
                let npc = r.read_i32()?;
                let html = r.read_string()?;
                skip(r, 8)?;
                self.html = Some((npc, html.clone()));
                self.push(Event::Html(html));
            }
            0x22 => {
                let oid = r.read_i32()?;
                let at = pos(r)?;
                skip(r, 12)?;
                if oid == self.oid {
                    self.pos = at;
                    self.appearing = true;
                    self.npcs.clear();
                    self.players.clear();
                    self.ground.clear();
                    self.target = 0;
                    self.push(Event::Teleport(at));
                }
            }
            0x24 => {
                let oid = r.read_i32()?;
                skip(r, 16)?;
                if oid == self.oid {
                    self.target = 0;
                }
            }
            0x2F => {
                let oid = r.read_i32()?;
                let to = pos(r)?;
                pos(r)?;
                self.moved(oid, to);
            }
            0x47 => {
                let oid = r.read_i32()?;
                let at = pos(r)?;
                r.read_i32()?;
                self.moved(oid, at);
            }
            0x79 => {
                let oid = r.read_i32()?;
                let at = pos(r)?;
                skip(r, 5)?;
                self.moved(oid, at);
            }
            0x72 => {
                let oid = r.read_i32()?;
                skip(r, 8)?;
                pos(r)?;
                let to = pos(r)?;
                self.moved(oid, to);
            }
            0x30 => {
                skip(r, 12)?; // object, channel, npc id
                let id = r.read_i32()?;
                // The parameters of an npc string follow, as many as it has.
                let mut text = Vec::new();
                while r.remaining() > 0 {
                    text.push(r.read_string()?);
                }
                self.push(Event::NpcSay(id, text.join("|")));
            }
            0x31 => {
                r.read_u8()?;
                let at = pos(r)?;
                r.read_i32()?;
                let oid = r.read_i32()?;
                let name = r.read_string()?;
                self.players.insert(oid, (name, at));
                return Some(false);
            }
            0x32 => self.user_info(r)?,
            0x33 => {
                let attacker = r.read_i32()?;
                let target = r.read_i32()?;
                r.read_i32()?;
                let damage = r.read_i32()?;
                skip(r, 8)?;
                pos(r)?;
                let more = r.read_i16()?;
                // Hit: target, damage, flags, grade.
                skip(r, more.to_usize() * 16)?;
                pos(r)?;
                self.push(Event::Hit(attacker, target, damage));
            }
            0x39 => {
                let from = r.read_string()?;
                r.read_i32()?;
                self.push(Event::PartyAsk(from));
            }
            0x48 => {
                r.read_i32()?;
                let [caster, target, skill, level] = r.read_i32_array::<4>()?;
                skip(r, 12)?;
                pos(r)?;
                r.read_i16()?;
                if r.read_i16()? != 0 {
                    pos(r)?;
                }
                pos(r)?;
                skip(r, 8)?;
                self.push(Event::Cast(caster, target, skill, level));
            }
            0x4A => {
                r.read_i32()?;
                r.read_i32()?;
                let from = r.read_string()?;
                r.read_i32()?;
                let text = r.read_string().unwrap_or_default();
                self.push(Event::Say(from, text));
                return Some(false);
            }
            0x4E => self.party_small_window_all(r)?,
            0x50 => self.party.clear(),
            0x4F => {
                skip(r, 8)?;
                let oid = r.read_i32()?;
                let name = r.read_string()?;
                skip(r, 7 * 4 + 1 + 2 + 1 + 2)?;
                self.party.insert(oid, name);
            }
            0x51 => {
                let oid = r.read_i32()?;
                r.read_string()?;
                self.party.remove(&oid);
            }
            0x5F => {
                let n = r.read_i32()?;
                self.skills.clear();
                for _ in 0..n {
                    r.read_i32()?;
                    let level = r.read_i16()?;
                    r.read_i16()?;
                    let id = r.read_i32()?;
                    skip(r, 6)?;
                    self.skills.insert(id, i32::from(level));
                }
                r.read_i32()?;
            }
            0x62 => {
                // An unsigned short: ids run past 32767 nowhere, but the mask
                // keeps a bad one readable.
                let id = i32::from(r.read_i16()?) & 0xFFFF;
                let n = r.read_u8()?;
                let p = params(r, i32::from(n), false)?;
                self.push(Event::Sm(id, p));
            }
            0x70 => {
                let from = r.read_i32()?;
                self.push(Event::TradeAsk(from));
            }
            0x85 => {
                let n = r.read_i16()?;
                self.buffs.clear();
                for _ in 0..n {
                    let id = r.read_i32()?;
                    let level = r.read_i16()?;
                    skip(r, 6)?;
                    if r.read_i16()? == i16::MAX {
                        r.read_i32()?;
                    }
                    self.buffs.insert(id, i32::from(level));
                }
            }
            0x86 => {
                let n = r.read_i16()?;
                self.quests.clear();
                for _ in 0..n {
                    let (id, cond) = (r.read_i32()?, r.read_i32()?);
                    self.quests.insert(id, cond);
                }
                skip(r, 128)?;
            }
            0xA6 => {
                r.read_i32()?;
                let html = r.read_string()?;
                self.tutorial = Some(html.clone());
                self.push(Event::Tutorial(html));
            }
            0xA9 => {
                self.tutorial = None;
                return Some(false);
            }
            0xB9 => {
                r.read_i32()?;
                self.target = r.read_i32()?;
                skip(r, 6)?;
            }
            0xF3 => {
                let id = r.read_i32()?;
                let n = r.read_i32()?;
                params(r, n, true)?;
                r.read_i32()?;
                let requester = r.read_i32()?;
                self.dialog = Some((id, requester));
                self.push(Event::Dialog(id));
            }
            0xFE => return self.decode_ex(r),
            _ => return Some(false),
        }
        Some(true)
    }

    /// `ItemList`: the inventory (and quest items) window.
    fn item_list(&mut self, r: R) -> Option<()> {
        // Type 1 opens the window and carries no items; type 2 has them.
        let kind = r.read_u8()?;
        r.read_i32()?;
        let n = r.read_i32()?;
        if kind == 2 {
            // `ExQuestItemList` follows with the quest items.
            self.items.clear();
            for _ in 0..n {
                let (oid, i) = item(r)?;
                self.items.insert(oid, i);
            }
        }
        inventory_block(r)?;
        Some(())
    }

    /// `StatusUpdate`: our own vitals and level, or a known NPC's HP.
    fn status_update(&mut self, r: R) -> Option<()> {
        let oid = r.read_i32()?;
        skip(r, 5)?;
        let n = r.read_u8()?;
        for _ in 0..n {
            let (kind, v) = (r.read_u8()?, r.read_i32()?);
            if oid == self.oid {
                match kind {
                    0x01 => self.level = v,
                    0x09 => self.hp = v,
                    0x0A => self.max_hp = v,
                    0x0B => self.mp = v,
                    0x0C => self.max_mp = v,
                    0x21 => self.cp = v,
                    0x22 => self.max_cp = v,
                    _ => {}
                }
            } else if let Some(n) = self.npcs.get_mut(&oid) {
                match kind {
                    0x09 => n.hp = v,
                    0x0A => n.max_hp = v,
                    _ => {}
                }
            }
        }
        Some(())
    }

    /// `PartySmallWindowAll`: the whole party, replacing what we had.
    fn party_small_window_all(&mut self, r: R) -> Option<()> {
        r.read_i32()?;
        r.read_u8()?;
        let n = r.read_u8()?;
        self.party.clear();
        for _ in 0..n {
            let oid = r.read_i32()?;
            let name = r.read_string()?;
            skip(r, 7 * 4 + 1 + 2 + 1 + 2)?;
            let summons = r.read_i32()?;
            for _ in 0..summons {
                skip(r, 9)?;
                r.read_string()?;
                skip(r, 17)?;
            }
            self.party.insert(oid, name);
        }
        Some(())
    }

    fn decode_ex(&mut self, r: R) -> Option<bool> {
        match r.read_i16()?.cast_unsigned() {
            // ExColosseumFenceInfo, the lifts' ExShuttleGetOn, GetOff, Move,
            // ExMoveToLocationInShuttle and ExStopMoveInShuttle.
            0x03 => skip(r, 7 * 4)?,
            0xCB => {
                skip(r, 6 * 4)?;
                let stops = r.read_i32()?;
                for _ in 0..stops {
                    skip(r, 12 * 4)?;
                }
            }
            0xCC => skip(r, 5 * 4)?,
            0xCD => {
                let who = r.read_i32()?;
                r.read_i32()?;
                let at = pos(r)?;
                if who == self.oid {
                    self.pos = at;
                }
            }
            0xCE | 0xD0 => skip(r, 6 * 4)?,
            0xCF => skip(r, 8 * 4)?,
            // ExShowScreenMessage; a message's parameters follow its id.
            0x39 => {
                skip(r, 10 * 4)?;
                let id = r.read_i32()?;
                let mut text = Vec::new();
                while r.remaining() > 0 {
                    text.push(r.read_string()?);
                }
                self.push(Event::Screen(id, text.join("|")));
            }
            0x8E => {
                let npc = r.read_i32()?;
                let html = r.read_string()?;
                r.read_i32()?;
                self.html = Some((npc, html.clone()));
                self.push(Event::Html(html));
            }
            0xB8 => {
                if r.read_i32()? == 0 {
                    r.read_i64()?;
                    let list = r.read_i32()?;
                    r.read_i32()?;
                    let n = r.read_i16()?;
                    let mut rows = Vec::new();
                    for _ in 0..n {
                        let (_, i) = item(r)?;
                        rows.push((i.id, r.read_i64()?));
                    }
                    self.shop = Some((list, rows));
                } else {
                    r.read_i32()?;
                    let n = r.read_i16()?;
                    for _ in 0..n {
                        item(r)?;
                        r.read_i64()?;
                    }
                    let n = r.read_i16()?;
                    for _ in 0..n {
                        item(r)?;
                        skip(r, 12)?;
                    }
                    r.read_u8()?;
                }
            }
            0xC7 => {
                if r.read_u8()? == 2 {
                    r.read_i32()?;
                    let n = r.read_i32()?;
                    for _ in 0..n {
                        let (oid, i) = item(r)?;
                        self.items.insert(oid, i);
                    }
                } else {
                    r.read_i16()?;
                    r.read_i32()?;
                }
                inventory_block(r)?;
            }
            _ => return Some(false),
        }
        Some(true)
    }

    fn moved(&mut self, oid: i32, at: [i32; 3]) {
        if oid == self.oid {
            self.pos = at;
        } else if let Some(n) = self.npcs.get_mut(&oid) {
            n.pos = at;
        } else if let Some(p) = self.players.get_mut(&oid) {
            p.1 = at;
        }
    }

    fn npc_info(&mut self, r: R) -> Option<()> {
        let oid = r.read_i32()?;
        r.read_u8()?;
        if r.read_i16()? != 37 {
            return None;
        }
        let mask = r.read_bytes(5)?.to_vec();
        let has = |bit: usize| mask[bit >> 3] & (0x80 >> (bit & 7)) != 0;
        let mut n = self.npcs.remove(&oid).unwrap_or_default();
        let len = usize::from(r.read_u8()?);
        let before = r.remaining();
        if has(0x01) {
            n.attackable = r.read_u8()? != 0;
        }
        if has(0x02) {
            r.read_i32()?;
        }
        if has(0x1E) {
            n.title = r.read_string()?;
        }
        let mut short = before - r.remaining() != len;
        let len = usize::from(r.read_i16()?.cast_unsigned());
        let before = r.remaining();
        if has(0x00) {
            n.id = r.read_i32()? - 1_000_000;
        }
        if has(0x04) {
            n.pos = pos(r)?;
        }
        // Heading, vehicle, speeds, multipliers, equipment, stop, move, swim,
        // team, enchant, flying, clone, evolution, display effect, transform.
        for (bit, size) in [
            (0x05, 4),
            (0x06, 4),
            (0x07, 8),
            (0x08, 8),
            (0x09, 12),
            (0x0A, 1),
            (0x0B, 1),
            (0x0E, 1),
            (0x0F, 1),
            (0x10, 4),
            (0x11, 4),
            (0x12, 4),
            (0x13, 4),
            (0x16, 4),
            (0x17, 4),
        ] {
            if has(bit) {
                skip(r, size)?;
            }
        }
        if has(0x18) {
            n.hp = r.read_i32()?;
        }
        if has(0x19) {
            r.read_i32()?;
        }
        if has(0x1A) {
            n.max_hp = r.read_i32()?;
        }
        if has(0x1B) {
            r.read_i32()?;
        }
        if has(0x1C) {
            r.read_u8()?;
        }
        if has(0x1D) {
            skip(r, 8)?;
        }
        if has(0x03) {
            n.name = r.read_string()?;
        }
        for (bit, size) in [(0x1F, 4), (0x20, 4), (0x21, 1), (0x22, 4), (0x23, 20)] {
            if has(bit) {
                skip(r, size)?;
            }
        }
        if has(0x25) {
            n.dead = r.read_u8()? & 2 != 0;
        }
        // Java counts nothing for the abnormals in the block's size.
        short |= before - r.remaining() != len;
        if has(0x24) {
            let k = r.read_i16()?;
            skip(r, k.to_usize() * 2)?;
        }
        if short {
            self.faults
                .push(format!("NPC_INFO of npc {}: a block size is wrong", n.id));
        }
        self.npcs.insert(oid, n);
        Some(())
    }

    fn user_info(&mut self, r: R) -> Option<()> {
        let oid = r.read_i32()?;
        if oid != self.oid {
            self.faults
                .push(format!("USER_INFO for another object {oid}"));
        }
        r.read_i32()?;
        if r.read_i16()? != 24 {
            return None;
        }
        let mask = r.read_bytes(3)?.to_vec();
        for bit in 0..23 {
            if mask[bit >> 3] & (0x80 >> (bit & 7)) == 0 {
                continue;
            }
            if bit == 0 {
                r.read_i32()?; // the relation has no size
                continue;
            }
            let size = r.read_i16()?;
            let block = r.read_bytes(size.to_usize().checked_sub(2)?)?;
            let mut b = PacketReader::new(block);
            let fits = self.user_block(bit, &mut b).is_some() && b.remaining() == 0;
            if !fits {
                self.faults
                    .push(format!("USER_INFO block {bit}: {size} bytes do not fit"));
            }
        }
        Some(())
    }

    fn user_block(&mut self, bit: usize, b: R) -> Option<()> {
        match bit {
            1 => {
                self.name = b.read_sized_string()?;
                skip(b, 3 + 4)?;
                self.class = b.read_i32()?;
                self.level = i32::from(b.read_u8()?);
            }
            3 => [self.max_hp, self.max_mp, self.max_cp] = b.read_i32_array::<3>()?,
            4 => {
                [self.hp, self.mp, self.cp] = b.read_i32_array::<3>()?;
                self.sp = b.read_i64()?;
                self.exp = b.read_i64()?;
                b.read_f64()?;
            }
            8 => {
                b.read_i16()?;
                let v = b.read_i32_array::<13>()?;
                self.stats = Stats {
                    p_atk: v[0],
                    p_atk_spd: v[1],
                    p_def: v[2],
                    m_atk: v[6],
                    m_atk_spd: v[7],
                    m_def: v[10],
                };
            }
            10 => {
                self.pos = pos(b)?;
                b.read_i32()?;
            }
            11 => {
                self.run_speed = i32::from(b.read_i16()?);
                skip(b, 14)?;
            }
            12 => {
                self.speed_mult = b.read_f64()?;
                b.read_f64()?;
            }
            15 => {
                b.read_sized_string()?;
                skip(b, 2 + 16 + 1 + 8 + 1)?;
            }
            // The size each block has in Java, less its own two bytes.
            _ => {
                let n = match bit {
                    2 | 13 => 16,
                    5 | 19 => 2,
                    6 | 17 => 13,
                    7 => 4,
                    9 => 12,
                    14 => 3,
                    16 => 20,
                    18 => 9,
                    20 => 8,
                    21 | 22 => 7,
                    _ => return None,
                };
                skip(b, n)?;
            }
        }
        Some(())
    }
}

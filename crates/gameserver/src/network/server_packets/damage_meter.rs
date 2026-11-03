//! The EX2 packets behind the client's optional UI windows: `ExUiFeatures`
//! (which windows the server unlocks) and `ExDamageMeter` (the Damage Meter
//! update, Java `MeterData.write`). Both ride `EX_UI_FEATURES` (0xFE:0x114),
//! whose first byte is a sub-opcode.

use commons::network::PacketWriter;

use super::opcodes;
use crate::model::damage_meter::{
    BLOCK_DETAIL, BLOCK_ROSTER, BLOCK_SEGMENTS, BLOCK_TIP, BLOCK_TOTALS, FLAG_LIVE, FLAG_PVP,
    FLAG_RAID, KIND_PLAYER, MAX_DETAIL_ROWS, MAX_SOURCES, MAX_TIP_ROWS, MeterData, OPEN_DETAIL,
    OPTION_MERGED_PETS, ROSTER_HAS_PET, ROSTER_HAS_SERVITOR, RowStats, SELECT_CURRENT,
    SELECT_FIGHT, SELECT_OVERALL, Segment, SourceStats, ViewSettings,
};

/// `ExUiFeatures.DAMAGE_METER`.
pub const UI_FEATURE_DAMAGE_METER: i64 = 1 << 5;

/// EX2 sub-opcodes.
const SERVER_SETTINGS: u8 = 0x09;
const DAMAGE_METER: u8 = 0x0F;
const DAMAGE_METER_VERSION: u8 = 2;
const STATUS_OK: u8 = 0;
const STATUS_DISABLED: u8 = 1;

fn ex2(sub: u8) -> PacketWriter {
    let mut w = PacketWriter::new();
    w.write_u8(opcodes::EX);
    w.write_i16(opcodes::EX_UI_FEATURES);
    w.write_u8(sub);
    w
}

/// `ExUiFeatures(flags)`: unlocks the optional client windows.
pub fn ex_ui_features(flags: i64) -> Vec<u8> {
    let mut w = ex2(SERVER_SETTINGS);
    w.write_i64(flags);
    w.into_bytes()
}

/// `ExDamageMeter.DISABLED`.
pub fn ex_damage_meter_disabled() -> Vec<u8> {
    let mut w = ex2(DAMAGE_METER);
    w.write_u8(DAMAGE_METER_VERSION);
    w.write_u8(STATUS_DISABLED);
    w.into_bytes()
}

/// `ExDamageMeter(data, view)` with status OK: `MeterData.write`.
pub fn ex_damage_meter(data: &MeterData, view: &ViewSettings, now: i64) -> Vec<u8> {
    let mut w = ex2(DAMAGE_METER);
    w.write_u8(DAMAGE_METER_VERSION);
    w.write_u8(STATUS_OK);

    let merged = view.options & OPTION_MERGED_PETS != 0;

    // Pick the shown segment.
    let mut live = false;
    let (shown, select): (Option<&Segment>, i32) = if view.segment == -1 {
        (data.overall.as_ref(), SELECT_OVERALL)
    } else {
        let fight = if view.segment != 0 {
            data.fights.iter().find(|f| f.seq == view.segment)
        } else {
            None
        };
        match fight {
            Some(f) => (Some(f), SELECT_FIGHT),
            None => {
                // Current fight, or the last finished one between fights.
                live = data.current.is_some();
                (data.current.as_ref().or(data.fights.last()), SELECT_CURRENT)
            }
        }
    };

    let source_ok = |s: i32| s >= 0 && (s as usize) < MAX_SOURCES;
    let tip_valid = source_ok(view.tip_source);
    let detail_valid = view.open & OPEN_DETAIL != 0 && source_ok(view.detail_source);
    let blocks = BLOCK_ROSTER
        | BLOCK_SEGMENTS
        | BLOCK_TOTALS
        | if tip_valid { BLOCK_TIP } else { 0 }
        | if detail_valid { BLOCK_DETAIL } else { 0 };

    w.write_u8(blocks as u8);
    w.write_i16((data.roster_version & 0xFFFF) as i16);
    w.write_u8(select as u8);
    if select == SELECT_OVERALL {
        w.write_i32(-1);
        let live_flag = if data.current.is_some() { FLAG_LIVE } else { 0 };
        w.write_u8(shown.map_or(0, |s| (s.flags & (FLAG_RAID | FLAG_PVP)) | live_flag) as u8);
        w.write_i32(data.overall_ms(now));
    } else {
        let live_flag = if live { FLAG_LIVE } else { 0 };
        w.write_i32(shown.map_or(0, |s| s.seq));
        w.write_u8(shown.map_or(0, |s| s.flags | live_flag) as u8);
        w.write_i32(shown.map_or(0, |s| s.duration(now, live)));
    }
    w.write_u8(view.reset_seq as u8);

    write_roster(&mut w, data);
    write_segments(&mut w, data, now);
    write_totals(&mut w, shown, merged);
    if tip_valid {
        let rows = sorted_rows(&source_parts(shown, view.tip_source as usize, merged));
        let count = rows.len().min(MAX_TIP_ROWS);
        w.write_u8(view.tip_source as u8);
        w.write_u8(u8::from(merged));
        w.write_u8(count as u8);
        for row in &rows[..count] {
            write_row(&mut w, row, false);
        }
    }
    if detail_valid {
        let parts = source_parts(shown, view.detail_source as usize, merged);
        let (mut hits, mut non_dot_hits, mut crits, mut max_hit) = (0, 0, 0, 0);
        for part in &parts {
            hits += part.hits;
            non_dot_hits += part.non_dot_hits;
            crits += part.crits;
            max_hit = max_hit.max(part.max_hit);
        }
        let rows = sorted_rows(&parts);
        let count = rows.len().min(MAX_DETAIL_ROWS);
        w.write_u8(view.detail_source as u8);
        w.write_u8(u8::from(merged));
        w.write_i32(hits);
        w.write_i32(non_dot_hits);
        w.write_i32(crits);
        w.write_i64(max_hit);
        w.write_i16(rows.len().min(0xFFFF) as u16 as i16);
        w.write_u8(count as u8);
        for row in &rows[..count] {
            write_row(&mut w, row, true);
        }
    }
    w.into_bytes()
}

fn write_roster(w: &mut PacketWriter, data: &MeterData) {
    w.write_u8(data.roster.iter().flatten().count() as u8);
    for (slot, entry) in data.roster.iter().enumerate() {
        let Some(entry) = entry else {
            continue;
        };
        let flags = entry.flags();
        w.write_u8(slot as u8);
        w.write_u8(flags as u8);
        w.write_i32(entry.object_id);
        w.write_i16(entry.class_id as i16);
        w.write_u8(entry.level as u8);
        w.write_sized_string(&entry.name);
        if flags & ROSTER_HAS_PET != 0 {
            w.write_i32(entry.pet_npc_id);
            w.write_i16(entry.pet_index as i16);
            w.write_u8(entry.pet_level as u8);
            w.write_sized_string(entry.pet_name.as_deref().unwrap_or(""));
        }
        if flags & ROSTER_HAS_SERVITOR != 0 {
            w.write_i32(entry.servitor_npc_id);
            w.write_u8(entry.servitor_level as u8);
            w.write_sized_string(entry.servitor_name.as_deref().unwrap_or(""));
        }
    }
}

fn write_segments(w: &mut PacketWriter, data: &MeterData, now: i64) {
    let count = data.fights.len() + usize::from(data.current.is_some());
    w.write_u8(count as u8);
    for (segment, live) in data
        .fights
        .iter()
        .map(|f| (f, false))
        .chain(data.current.iter().map(|c| (c, true)))
    {
        w.write_i32(segment.seq);
        w.write_u8((segment.flags | if live { FLAG_LIVE } else { 0 }) as u8);
        w.write_i32(segment.label_npc_id());
        w.write_i32(segment.duration(now, live));
    }
    w.write_i32(data.overall_ms(now));
    w.write_i32(data.overall.as_ref().map_or(0, |o| (o.start / 1000) as i32));
}

fn write_totals(w: &mut PacketWriter, shown: Option<&Segment>, merged: bool) {
    // (source, damage, npc id)
    let mut totals: Vec<(usize, i64, i32)> = Vec::new();
    if let Some(shown) = shown {
        for source in 0..MAX_SOURCES {
            let kind = (source % 3) as i32;
            if merged {
                // Pets and servitors are added to their owner.
                if kind != KIND_PLAYER {
                    continue;
                }
                let damage: i64 = shown.sources[source..source + 3]
                    .iter()
                    .flatten()
                    .map(|p| p.damage)
                    .sum();
                if damage > 0 {
                    totals.push((source, damage, 0));
                }
            } else if let Some(stats) = &shown.sources[source]
                && stats.damage > 0
            {
                totals.push((source, stats.damage, stats.npc_id));
            }
        }
    }
    w.write_u8(totals.len() as u8);
    for (source, damage, npc_id) in totals {
        w.write_u8(source as u8);
        w.write_i64(damage);
        if (source % 3) as i32 != KIND_PLAYER {
            w.write_i32(npc_id);
        }
    }
}

/// The sources whose rows belong to `source`: with `merged`, a player source
/// takes in its pet and servitor.
fn source_parts(shown: Option<&Segment>, source: usize, merged: bool) -> Vec<&SourceStats> {
    let Some(shown) = shown else {
        return Vec::new();
    };
    if merged && (source % 3) as i32 == KIND_PLAYER {
        shown.sources[source..source + 3].iter().flatten().collect()
    } else {
        shown.sources[source].iter().collect()
    }
}

fn sorted_rows<'a>(parts: &[&'a SourceStats]) -> Vec<&'a RowStats> {
    let mut rows: Vec<&RowStats> = parts.iter().flat_map(|p| p.rows.iter()).collect();
    rows.sort_by_key(|r| std::cmp::Reverse(r.damage));
    rows
}

fn write_row(w: &mut PacketWriter, row: &RowStats, full: bool) {
    w.write_u8(row.key.kind as u8);
    w.write_i32(row.key.skill_id);
    w.write_i16(row.key.level as i16);
    w.write_i16(row.key.sub_level as i16);
    w.write_u8(u8::from(row.key.dot));
    w.write_i64(row.damage);
    if full {
        w.write_i32(row.hits);
        w.write_i32(row.crits);
        w.write_i64(row.max_hit);
    }
}

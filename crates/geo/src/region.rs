use commons::number::ToNumber;
use rustc_hash::FxHashMap;
use std::fs::File;
use std::io;
use std::io::Write;
use std::path::Path;

pub const BLOCK_CELLS_X: i32 = 8;
pub const BLOCK_CELLS_Y: i32 = 8;
pub const BLOCK_CELLS: i32 = BLOCK_CELLS_X * BLOCK_CELLS_Y;
pub const REGION_BLOCKS_X: i32 = 256;
pub const REGION_BLOCKS_Y: i32 = 256;
pub const REGION_BLOCKS: i32 = REGION_BLOCKS_X * REGION_BLOCKS_Y;
pub const REGION_CELLS_X: i32 = REGION_BLOCKS_X * BLOCK_CELLS_X;
pub const REGION_CELLS_Y: i32 = REGION_BLOCKS_Y * BLOCK_CELLS_Y;

const TYPE_FLAT: u8 = 0;
const TYPE_COMPLEX: u8 = 1;
const TYPE_MULTILAYER: u8 = 2;

enum Bytes {
    Mapped(memmap2::Mmap),
    Owned(Vec<u8>),
}

impl Bytes {
    fn as_slice(&self) -> &[u8] {
        match self {
            Bytes::Mapped(m) => m,
            Bytes::Owned(v) => v,
        }
    }
}

pub struct Region {
    bytes: Bytes,
    block_offsets: Box<[u32]>,
}

impl Region {
    /// # Errors
    ///
    /// When the file cannot be opened or mapped, or is not a whole `.l2j` image.
    pub fn load(path: &Path) -> io::Result<Self> {
        let file = File::open(path)?;
        // SAFETY: the geodata files are opened read-only and never truncated
        // or rewritten while the server runs (read-only reference data).
        let mmap = unsafe { memmap2::Mmap::map(&file)? };
        Self::from_bytes(Bytes::Mapped(mmap))
    }

    /// # Errors
    ///
    /// When the bytes are not a whole `.l2j` image.
    pub fn from_owned(data: Vec<u8>) -> io::Result<Self> {
        Self::from_bytes(Bytes::Owned(data))
    }

    fn from_bytes(bytes: Bytes) -> io::Result<Self> {
        let data = bytes.as_slice();
        let mut offsets = vec![0u32; REGION_BLOCKS as usize];
        let mut pos: usize = 0;
        let bad = |msg: &str| io::Error::new(io::ErrorKind::InvalidData, msg.to_string());
        for offset in &mut offsets {
            *offset = pos.to_u32();
            let &block_type = data.get(pos).ok_or_else(|| bad("truncated region file"))?;
            pos += 1;
            match block_type {
                TYPE_FLAT => pos += 2,
                TYPE_COMPLEX => pos += BLOCK_CELLS as usize * 2,
                TYPE_MULTILAYER => {
                    for _ in 0..BLOCK_CELLS {
                        let &layers = data.get(pos).ok_or_else(|| bad("truncated region file"))?;
                        if layers == 0 || layers > 125 {
                            return Err(bad("invalid layer count in multilayer block"));
                        }
                        pos += 1 + layers as usize * 2;
                    }
                }
                _ => return Err(bad("invalid block type")),
            }
            if pos > data.len() {
                return Err(bad("truncated region file"));
            }
        }
        Ok(Self {
            bytes,
            block_offsets: offsets.into_boxed_slice(),
        })
    }

    fn i16_at(&self, pos: usize) -> i16 {
        let d = self.bytes.as_slice();
        i16::from_le_bytes([d[pos], d[pos + 1]])
    }

    fn block_index(geo_x: i32, geo_y: i32) -> usize {
        ((((geo_x / BLOCK_CELLS_X) % REGION_BLOCKS_X) * REGION_BLOCKS_Y)
            + ((geo_y / BLOCK_CELLS_Y) % REGION_BLOCKS_Y))
            .cast_unsigned() as usize
    }

    fn block_offset(&self, geo_x: i32, geo_y: i32) -> usize {
        self.block_offsets[Self::block_index(geo_x, geo_y)] as usize
    }

    fn cell_index(geo_x: i32, geo_y: i32) -> usize {
        ((geo_x % BLOCK_CELLS_X) * BLOCK_CELLS_Y + (geo_y % BLOCK_CELLS_Y)).cast_unsigned() as usize
    }

    fn multilayer_cell_offset(&self, block_data_start: usize, geo_x: i32, geo_y: i32) -> usize {
        let data = self.bytes.as_slice();
        let mut pos = block_data_start;
        for _ in 0..Self::cell_index(geo_x, geo_y) {
            pos += 1 + data[pos] as usize * 2;
        }
        pos
    }

    #[must_use]
    pub fn check_nearest_nswe(&self, geo_x: i32, geo_y: i32, world_z: i32, nswe: u8) -> bool {
        let pos = self.block_offset(geo_x, geo_y);
        match self.bytes.as_slice()[pos] {
            TYPE_FLAT => true,
            TYPE_COMPLEX => {
                let data = self.i16_at(pos + 1 + Self::cell_index(geo_x, geo_y) * 2);
                (cell_nswe(data) & nswe) == nswe
            }
            _ => {
                let cell = self.multilayer_cell_offset(pos + 1, geo_x, geo_y);
                (cell_nswe(self.nearest_layer(cell, world_z)) & nswe) == nswe
            }
        }
    }

    #[must_use]
    pub fn nearest_nswe(&self, geo_x: i32, geo_y: i32, world_z: i32) -> u8 {
        let pos = self.block_offset(geo_x, geo_y);
        match self.bytes.as_slice()[pos] {
            TYPE_FLAT => super::NSWE_ALL,
            TYPE_COMPLEX => cell_nswe(self.i16_at(pos + 1 + Self::cell_index(geo_x, geo_y) * 2)),
            _ => {
                let cell = self.multilayer_cell_offset(pos + 1, geo_x, geo_y);
                cell_nswe(self.nearest_layer(cell, world_z))
            }
        }
    }

    /// A nearest layer more than 1000 above `world_z` is another floor: the
    /// next lower one is returned.
    #[must_use]
    pub fn nearest_z(&self, geo_x: i32, geo_y: i32, world_z: i32) -> i32 {
        let nearest = self.nearest_layer_z(geo_x, geo_y, world_z);
        let pos = self.block_offset(geo_x, geo_y);
        if self.bytes.as_slice()[pos] == TYPE_MULTILAYER && nearest - world_z > 1000 {
            return self.next_lower_z(geo_x, geo_y, world_z);
        }
        nearest
    }

    /// Without the far-floor rule of `nearest_z`. NSWE reads and edits work on
    /// this layer.
    #[must_use]
    pub fn nearest_layer_z(&self, geo_x: i32, geo_y: i32, world_z: i32) -> i32 {
        let pos = self.block_offset(geo_x, geo_y);
        match self.bytes.as_slice()[pos] {
            TYPE_FLAT => i32::from(self.i16_at(pos + 1)),
            TYPE_COMPLEX => cell_height(self.i16_at(pos + 1 + Self::cell_index(geo_x, geo_y) * 2)),
            _ => {
                let cell = self.multilayer_cell_offset(pos + 1, geo_x, geo_y);
                cell_height(self.nearest_layer(cell, world_z))
            }
        }
    }

    #[must_use]
    pub fn next_lower_z(&self, geo_x: i32, geo_y: i32, world_z: i32) -> i32 {
        self.next_z(geo_x, geo_y, world_z, true)
    }

    #[must_use]
    pub fn next_higher_z(&self, geo_x: i32, geo_y: i32, world_z: i32) -> i32 {
        self.next_z(geo_x, geo_y, world_z, false)
    }

    fn next_z(&self, geo_x: i32, geo_y: i32, world_z: i32, lower: bool) -> i32 {
        let clamped = |height: i32| {
            if lower {
                height.min(world_z)
            } else {
                height.max(world_z)
            }
        };
        let pos = self.block_offset(geo_x, geo_y);
        match self.bytes.as_slice()[pos] {
            TYPE_FLAT => clamped(i32::from(self.i16_at(pos + 1))),
            TYPE_COMPLEX => clamped(cell_height(
                self.i16_at(pos + 1 + Self::cell_index(geo_x, geo_y) * 2),
            )),
            _ => {
                let cell = self.multilayer_cell_offset(pos + 1, geo_x, geo_y);
                let mut best: Option<i32> = None;
                for layer in self.layers(cell) {
                    let layer_z = cell_height(layer);
                    if layer_z == world_z {
                        return layer_z;
                    }
                    let on_wanted_side = if lower {
                        layer_z < world_z
                    } else {
                        layer_z > world_z
                    };
                    let closer = best.is_none_or(|b| if lower { layer_z > b } else { layer_z < b });
                    if on_wanted_side && closer {
                        best = Some(layer_z);
                    }
                }
                best.unwrap_or(world_z)
            }
        }
    }

    fn nearest_layer(&self, cell_offset: usize, world_z: i32) -> i16 {
        let mut nearest_dz = 0;
        let mut nearest = 0i16;
        for (i, layer) in self.layers(cell_offset).enumerate() {
            let layer_z = cell_height(layer);
            if layer_z == world_z {
                return layer;
            }
            let dz = (layer_z - world_z).abs();
            if i == 0 || dz < nearest_dz {
                nearest_dz = dz;
                nearest = layer;
            }
        }
        nearest
    }

    fn layers(&self, cell_offset: usize) -> impl Iterator<Item = i16> + '_ {
        let count = self.bytes.as_slice()[cell_offset] as usize;
        (0..count).map(move |i| self.i16_at(cell_offset + 1 + i * 2))
    }

    /// Includes the type byte.
    fn block_len(&self, pos: usize) -> usize {
        let data = self.bytes.as_slice();
        match data[pos] {
            TYPE_FLAT => 3,
            TYPE_COMPLEX => 1 + BLOCK_CELLS as usize * 2,
            _ => {
                let mut cur = pos + 1;
                for _ in 0..BLOCK_CELLS {
                    cur += 1 + data[cur] as usize * 2;
                }
                cur - pos
            }
        }
    }

    /// `edits` maps `(geo_x, geo_y, layer z)` to NSWE bits. Untouched blocks
    /// are copied verbatim.
    ///
    /// # Errors
    ///
    /// When `out` refuses the bytes.
    pub fn write_to(
        &self,
        out: &mut impl Write,
        edits: &FxHashMap<(i32, i32, i32), u8>,
    ) -> io::Result<()> {
        let mut by_block: FxHashMap<usize, Vec<((i32, i32, i32), u8)>> = FxHashMap::default();
        for (&key, &nswe) in edits {
            by_block
                .entry(Self::block_index(key.0, key.1))
                .or_default()
                .push((key, nswe));
        }
        let data = self.bytes.as_slice();
        for index in 0..REGION_BLOCKS as usize {
            let pos = self.block_offsets[index] as usize;
            match by_block.get(&index) {
                None => out.write_all(&data[pos..pos + self.block_len(pos)])?,
                Some(cells) => self.write_edited_block(out, pos, cells)?,
            }
        }
        Ok(())
    }

    fn write_edited_block(
        &self,
        out: &mut impl Write,
        pos: usize,
        cells: &[((i32, i32, i32), u8)],
    ) -> io::Result<()> {
        let data = self.bytes.as_slice();
        let edit_at = |index: usize| {
            cells
                .iter()
                .find(|((gx, gy, _), _)| Self::cell_index(*gx, *gy) == index)
                .copied()
        };
        match data[pos] {
            TYPE_FLAT => {
                let height = self.i16_at(pos + 1);
                // An edit that leaves the cell fully open never turns a flat
                // block into a complex one.
                if cells.iter().all(|&(_, nswe)| nswe == super::NSWE_ALL) {
                    return out.write_all(&data[pos..pos + 3]);
                }
                out.write_all(&[TYPE_COMPLEX])?;
                for index in 0..BLOCK_CELLS as usize {
                    let nswe = edit_at(index).map_or(super::NSWE_ALL, |(_, nswe)| nswe);
                    out.write_all(&encode_cell(height, nswe).to_le_bytes())?;
                }
                Ok(())
            }
            TYPE_COMPLEX => {
                out.write_all(&[TYPE_COMPLEX])?;
                for index in 0..BLOCK_CELLS as usize {
                    let mut cell = self.i16_at(pos + 1 + index * 2);
                    if let Some((_, nswe)) = edit_at(index) {
                        cell = with_nswe(cell, nswe);
                    }
                    out.write_all(&cell.to_le_bytes())?;
                }
                Ok(())
            }
            _ => {
                out.write_all(&[TYPE_MULTILAYER])?;
                let mut cur = pos + 1;
                for index in 0..BLOCK_CELLS as usize {
                    let count = data[cur] as usize;
                    out.write_all(&[data[cur]])?;
                    let edit = edit_at(index);
                    let mut patched = false;
                    for i in 0..count {
                        let mut layer = self.i16_at(cur + 1 + i * 2);
                        if let Some(((.., z), nswe)) = edit
                            && !patched
                            && cell_height(layer) == z
                        {
                            layer = with_nswe(layer, nswe);
                            patched = true;
                        }
                        out.write_all(&layer.to_le_bytes())?;
                    }
                    cur += 1 + count * 2;
                }
                Ok(())
            }
        }
    }

    /// The old file is removed first, not truncated: it may be the one that is
    /// memory-mapped.
    #[must_use]
    pub fn save_to_file(&self, path: &Path, edits: &FxHashMap<(i32, i32, i32), u8>) -> bool {
        if path.exists() && std::fs::remove_file(path).is_err() {
            return false;
        }
        let Ok(file) = File::create(path) else {
            return false;
        };
        let mut out = io::BufWriter::new(file);
        self.write_to(&mut out, edits).is_ok() && out.flush().is_ok()
    }
}

/// The height doubled into bits 4..15, NSWE in the low nibble; heights are
/// multiples of 8.
pub(crate) fn encode_cell(height: i16, nswe: u8) -> i16 {
    ((height << 1) & !0x000F) | i16::from(nswe)
}

fn with_nswe(cell: i16, nswe: u8) -> i16 {
    (cell & !0x000F) | i16::from(nswe)
}

fn cell_nswe(data: i16) -> u8 {
    (data & 0x000F).to_le_bytes()[0]
}

fn cell_height(data: i16) -> i32 {
    i32::from((data & !0x000F) >> 1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::NSWE_ALL;

    #[test]
    fn cell_encoding_round_trips() {
        for h in [-16384, -3480, -8, 0, 8, 1000, 16376] {
            let cell = encode_cell(h, 0b1010);
            assert_eq!(cell_height(cell), i32::from(h), "height {h}");
            assert_eq!(cell_nswe(cell), 0b1010);
        }
    }

    #[test]
    fn flat_complex_and_multilayer_blocks_answer_queries() {
        let region = Region::from_owned(mixed_region_image()).unwrap();

        assert_eq!(region.nearest_z(0, 0, 12345), -100);
        assert!(region.check_nearest_nswe(0, 0, 0, NSWE_ALL));
        assert_eq!(
            region.next_lower_z(0, 0, -200),
            -200,
            "flat above worldZ → worldZ"
        );
        assert_eq!(region.next_higher_z(0, 0, -200), -100);

        assert_eq!(region.nearest_z(3, 9, 0), 48);
        assert_eq!(region.next_higher_z(3, 9, 60), 60);

        assert_eq!(region.nearest_z(0, 16, 900), 1000, "picks the closer layer");
        assert_eq!(region.nearest_z(0, 16, 100), 0);
        assert_eq!(region.next_higher_z(0, 16, 10), 1000);
        assert_eq!(region.next_lower_z(0, 16, 900), 0);
        // On a tie the first layer wins.
        assert_eq!(region.nearest_z(0, 16, 500), 0);
    }

    fn mixed_region_image() -> Vec<u8> {
        let mut img = Vec::new();
        img.push(TYPE_FLAT);
        img.extend_from_slice(&(-100i16).to_le_bytes());
        img.push(TYPE_COMPLEX);
        for _ in 0..BLOCK_CELLS {
            img.extend_from_slice(&encode_cell(48, NSWE_ALL).to_le_bytes());
        }
        push_dual_layer_block(&mut img, [0, 1000]);
        push_flat_blocks(&mut img, REGION_BLOCKS - 3);
        img
    }

    fn push_dual_layer_block(img: &mut Vec<u8>, layers: [i16; 2]) {
        img.push(TYPE_MULTILAYER);
        img.push(2u8);
        for z in layers {
            img.extend_from_slice(&encode_cell(z, NSWE_ALL).to_le_bytes());
        }
        for _ in 1..BLOCK_CELLS {
            img.push(1u8);
            img.extend_from_slice(&encode_cell(0, NSWE_ALL).to_le_bytes());
        }
    }

    fn push_flat_blocks(img: &mut Vec<u8>, count: i32) {
        for _ in 0..count {
            img.push(TYPE_FLAT);
            img.extend_from_slice(&0i16.to_le_bytes());
        }
    }

    fn written(region: &Region, edits: &[((i32, i32, i32), u8)]) -> Vec<u8> {
        let map: FxHashMap<(i32, i32, i32), u8> = edits.iter().copied().collect();
        let mut out = Vec::new();
        region.write_to(&mut out, &map).expect("write");
        out
    }

    #[test]
    fn unedited_region_round_trips_byte_for_byte() {
        let img = mixed_region_image();
        let region = Region::from_owned(img.clone()).unwrap();
        assert_eq!(written(&region, &[]), img);
    }

    #[test]
    fn complex_cell_edit_patches_only_the_nswe_nibble() {
        let region = Region::from_owned(mixed_region_image()).unwrap();
        let edited = written(&region, &[((3, 9, 48), NSWE_ALL & !crate::NSWE_NORTH)]);
        let reloaded = Region::from_owned(edited.clone()).unwrap();
        assert_eq!(reloaded.nearest_z(3, 9, 0), 48, "height preserved");
        assert_eq!(
            reloaded.nearest_nswe(3, 9, 0),
            NSWE_ALL & !crate::NSWE_NORTH
        );
        assert_eq!(reloaded.nearest_nswe(3, 10, 0), NSWE_ALL);
        assert_eq!(
            edited.len(),
            mixed_region_image().len(),
            "same block layout"
        );
    }

    #[test]
    fn flat_block_is_promoted_to_complex_by_a_disable() {
        let region = Region::from_owned(mixed_region_image()).unwrap();
        let edited = written(&region, &[((2, 3, -100), NSWE_ALL & !crate::NSWE_WEST)]);
        assert_eq!(edited[0], TYPE_COMPLEX, "block 0 promoted");
        let reloaded = Region::from_owned(edited).unwrap();
        assert_eq!(reloaded.nearest_nswe(2, 3, 0), NSWE_ALL & !crate::NSWE_WEST);
        // A flat block stores its height raw but a complex cell doubled, so
        // promotion truncates a height that is not a multiple of 8: -100 reads
        // back as -104.
        assert_eq!(reloaded.nearest_z(2, 3, 0), -104);
        assert_eq!(reloaded.nearest_nswe(0, 0, 0), NSWE_ALL);
        assert_eq!(reloaded.nearest_z(0, 0, 0), -104);
    }

    #[test]
    fn flat_block_survives_an_enable_only_edit() {
        let img = mixed_region_image();
        let region = Region::from_owned(img.clone()).unwrap();
        assert_eq!(written(&region, &[((2, 3, -100), NSWE_ALL)]), img);
    }

    #[test]
    fn multilayer_edit_patches_only_the_keyed_layer() {
        let region = Region::from_owned(mixed_region_image()).unwrap();
        let edited = written(&region, &[((0, 16, 1000), NSWE_ALL & !crate::NSWE_EAST)]);
        let reloaded = Region::from_owned(edited).unwrap();
        assert_eq!(
            reloaded.nearest_nswe(0, 16, 1000),
            NSWE_ALL & !crate::NSWE_EAST,
            "the z=1000 layer lost its east exit"
        );
        assert_eq!(
            reloaded.nearest_nswe(0, 16, 0),
            NSWE_ALL,
            "the z=0 layer is untouched"
        );
        assert_eq!(reloaded.nearest_z(0, 16, 900), 1000, "layer heights intact");
    }

    #[test]
    fn round12_multilayer_nearest_z_skips_a_floor_far_above() {
        let mut img = Vec::new();
        push_dual_layer_block(&mut img, [2000, -1504]);
        push_flat_blocks(&mut img, REGION_BLOCKS - 1);
        let region = Region::from_owned(img).unwrap();
        assert_eq!(region.nearest_layer_z(0, 0, 500), 2000);
        assert_eq!(region.nearest_z(0, 0, 500), -1504);
        assert_eq!(region.nearest_z(0, 0, 1200), 2000);
        assert_eq!(region.nearest_z(0, 0, -1600), -1504);
        assert_eq!(region.nearest_z(0, 0, -3000), -3000);
        assert_eq!(region.nearest_z(8, 0, -5000), 0);
    }

    #[test]
    fn corrupt_region_is_rejected() {
        assert!(Region::from_owned(vec![]).is_err());
        assert!(Region::from_owned(vec![7]).is_err(), "unknown block type");
        assert!(Region::from_owned(vec![2, 0]).is_err());
    }
}

use super::GameText;
use super::Tag;
use crate::ProvinceId;
use crate::ShieldFlagColor;
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Query {
    pub target: Tag,
    pub is_new: bool,
    pub flag: Option<Flag>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Snapshot {
    pub name: GameText,
    pub adjective: GameText,
    pub title: GameText,
    pub description: GameText,
    pub capital: Option<ProvinceId>,
    pub flag: Flag,
    pub catalog: Catalog,
    pub unique: bool,
}

impl Snapshot {
    pub fn variable_bytes(&self) -> usize {
        self.name.byte_len() + self.adjective.byte_len() + self.title.byte_len() + self.description.byte_len() + size_of_val(self.catalog.taken.as_ref())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    pub target: Tag,
    pub is_new: bool,
    pub name: GameText,
    pub adjective: GameText,
    pub flag: Flag,
    pub preview_only: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Flag {
    pub kind: u32,
    pub map: i32,
    pub pattern: i32,
    pub emblem: i32,
    pub colors: [i32; 3],
    // Previews change the live color. Decline needs the color at opening.
    pub original: ShieldFlagColor,
}

impl Default for Flag {
    fn default() -> Self {
        Self { kind: 0x165, map: -1, pattern: -1, emblem: 0, colors: [0; 3], original: ShieldFlagColor::DEFAULT }
    }
}

impl Flag {
    pub fn key(self) -> Design {
        Design { pattern: self.pattern, emblem: self.emblem, first: self.colors[0], second: self.colors[1] }
    }

    pub fn field(&mut self, index: usize) -> Option<&mut i32> {
        match index {
            0 => Some(&mut self.map),
            1 => Some(&mut self.emblem),
            2 => Some(&mut self.pattern),
            3..=5 => Some(&mut self.colors[index - 3]),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Catalog {
    pub maps: i32,
    pub emblems: i32,
    pub patterns: i32,
    pub colors: i32,
    pub fixed_seed: Option<i32>,
    pub taken: Box<[Design]>,
}

impl Catalog {
    pub fn count(&self, index: usize) -> i32 {
        match index {
            0 => self.maps,
            1 => self.emblems,
            2 => self.patterns,
            3..=5 => self.colors,
            _ => 0,
        }
    }

    pub fn unique(&self, flag: Flag) -> bool {
        self.taken.binary_search(&flag.key()).is_err()
    }

    pub fn counter(&self, mut flag: Flag, index: usize) -> Vec<u8> {
        let Some(&mut value) = flag.field(index) else { return Vec::new() };
        let shown = if index == 0 { value.max(0) } else { value };
        format!("{}/{}", i64::from(shown) + 1, self.count(index)).into_bytes()
    }

    pub fn step(&self, mut flag: Flag, index: usize, right: bool) -> Flag {
        let count = self.count(index);
        if count == 0 {
            return flag;
        }
        let Some(value) = flag.field(index) else { return flag };
        *value = if right {
            value.saturating_add(1).rem_euclid(count)
        } else if *value <= 0 {
            count - 1
        } else {
            *value - 1
        };
        flag.map = flag.map.max(0);
        flag
    }

    pub fn random(&self, mut flag: Flag, seed: u64) -> Flag {
        let mut draw = draws(self.fixed_seed.unwrap_or(seed as i32));
        for _ in 0..=RETRIES {
            // The map color is independent of random_flag.
            for index in [2, 3, 4, 5, 1] {
                let count = self.count(index);
                if count > 0 {
                    *flag.field(index).unwrap() = draw() % count;
                }
            }
            if self.unique(flag) {
                break;
            }
        }
        flag
    }
}

pub const RETRIES: usize = 20;

// 0x451ed0 replaces the candidate's map and third color with the registered
// values before comparing. They therefore cannot distinguish two flags.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Design {
    pub pattern: i32,
    pub emblem: i32,
    pub first: i32,
    pub second: i32,
}

// The window creates a private generator. At most 105 draws are needed,
// all from the first twist before the offset wraps. Use the game's signed
// shifts and remainder without touching the world's random sequence.
pub fn draws(seed: i32) -> impl FnMut() -> i32 {
    const DRAWS: usize = (RETRIES + 1) * 5;
    const OFFSET: usize = 397;
    const _: () = assert!(OFFSET + DRAWS <= 624);
    let mut state = [seed; OFFSET + DRAWS];
    for i in 1..state.len() {
        let last = state[i - 1];
        state[i] = (last ^ (last >> 30)).wrapping_mul(0x6c078965).wrapping_add(i as i32);
    }
    let mut i = 0;
    move || {
        let word = (state[i] & i32::MIN) | (state[i + 1] & i32::MAX);
        let mut value = (word >> 1) ^ state[i + OFFSET];
        i += 1;
        if word % 2 == 1 {
            value ^= 0x9908b0dfu32 as i32;
        }
        value ^= value >> 11;
        value ^= (value & 0xff3a58adu32 as i32) << 7;
        value ^= (value & 0xffffdf8cu32 as i32) << 15;
        value ^ (value >> 18)
    }
}

pub fn trimmed(text: &GameText) -> Option<&[u8]> {
    let bytes = text.as_bytes();
    let keep = |b: &u8| !matches!(b, b'\n' | b'\t' | b'\r' | b' ');
    let first = bytes.iter().position(keep)?;
    let last = bytes.iter().rposition(keep)?;
    (!bytes.contains(&0)).then_some(&bytes[first..=last])
}

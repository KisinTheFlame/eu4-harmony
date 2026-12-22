//! Search never publishes a province address or a hidden capital.
use super::*;
use crate::domain::{self, ProvinceVisibility};
use eu4_harmony_core_native::{game_text, objects::Province};

pub const MAX_INPUT: usize = 256;
const MAX_RESULTS: usize = 128;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Destination {
    pub x: i16,
    pub y: i16,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Match {
    pub name: GameText,
    pub position: Destination,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Results {
    pub home: Option<Destination>,
    pub entries: Box<[Match]>,
}

impl Results {
    pub(super) fn variable_bytes(&self) -> usize {
        size_of_val(self.entries.as_ref()) + self.entries.iter().map(|r| len(&r.name)).sum::<usize>()
    }
}

pub(super) fn position(m: &Memory, ctx: &World, p: Province) -> GResult<Option<Destination>> {
    if domain::visibility(m, p, ctx.player.acting())? == ProvinceVisibility::TerraIncognita {
        return Ok(None);
    }
    let Some(g) = p.geometry(m)? else { return Ok(None) };
    // The province camera path reads one packed pair from its geometry.
    let xy = m.u32(g.addr() + 0x7c)?;
    Ok(Some(Destination { x: xy as i16, y: (xy >> 16) as i16 }))
}

fn rank(input: &str, name: &[u8], exact: bool) -> Option<usize> {
    if input.is_empty() {
        return None;
    }
    let candidate = game_text::to_utf8(name).to_lowercase();
    if input == candidate {
        return Some(0);
    }
    if exact {
        return None;
    }
    candidate.find(input).map(|offset| offset + 1)
}

pub(super) fn search(m: &Memory, ctx: &World, query: &GameText, exact: bool) -> GResult<Snapshot> {
    if len(query) > MAX_INPUT {
        return Err("search input too long".to_owned().into());
    }
    let mut result = Results::default();
    if let Some(actor) = ctx.player.acting() {
        if let Some(home) = crate::country(m, ctx, actor)?.capital(m)? {
            result.home = position(m, ctx, home)?;
        }
    }
    let input = game_text::to_utf8(query.as_bytes()).trim().to_lowercase();
    if input.is_empty() {
        return Ok(Snapshot::Find(result));
    }
    let provinces = crate::province_array(m, ctx.world)?;
    let mut rows = Vec::new();
    let mut add = |p: Province, name: Vec<u8>, score: usize| -> GResult<()> {
        let at = rows.partition_point(|(r, _)| *r <= score);
        if at < MAX_RESULTS {
            if let Some(position) = position(m, ctx, p)? {
                rows.insert(at, (score, Match { name: text(name)?, position }));
                rows.truncate(MAX_RESULTS);
            }
        }
        Ok(())
    };
    if let Ok(id) = input.parse::<usize>() {
        if let Some(p) = provinces.get(id).filter(|_| id != 0) {
            if let Some(g) = p.geometry(m)? {
                add(p, g.name().read(m)?, 0)?;
            }
        }
    } else {
        for id in 1..provinces.count {
            let Some(p) = provinces.get(id) else { continue };
            let Some(g) = p.geometry(m)? else { continue };
            let name = g.name().read(m)?;
            if let Some(score) = rank(&input, &name, exact) {
                add(p, name, score)?;
            }
        }
        for tag in crate::countries(m, ctx)? {
            let Some(p) = crate::country(m, ctx, tag)?.capital(m)? else { continue };
            let name = country_name(m, ctx, tag)?;
            if let Some(score) = rank(&input, name.as_bytes(), exact) {
                add(p, name.as_bytes().to_vec(), score)?;
            }
        }
    }
    result.entries = rows.into_iter().map(|(_, item)| item).collect();
    Ok(Snapshot::Find(result))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn search_orders_full_names_before_prefixes_and_substrings() {
        assert_eq!(rank("paris", b"Paris", true), Some(0));
        assert_eq!(rank("par", b"Paris", true), None);
        assert!(rank("par", b"Paris", false) < rank("par", b"Grand Paris", false));
        assert_eq!(rank("", b"Paris", false), None);
        let name = text(b"Paris".to_vec()).unwrap();
        assert_eq!(Query::Find { input: name.clone(), exact: false }.variable_bytes(), 5);
        let hit = Match { name, position: Destination { x: 0, y: 1 } };
        assert_eq!(Snapshot::Find(Results { home: None, entries: Box::new([hit]) }).variable_bytes(), size_of::<Match>() + 5);
    }
}

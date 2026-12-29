use super::*;
pub struct MapRows<'a> {
    pub root: HostWindowId,
    pub actor: Tag,
    pub query: Query,
    pub tab: Tab,
    pub groups: u16,
    pub rows: &'a [Row],
}
impl MapRows<'_> {
    pub fn includes(&self, row: &Row) -> bool {
        match self.tab {
            Tab::Autonomy => row.autonomy > 0 || row.unrest > 0,
            Tab::Development | Tab::Exploit => true,
            _ => !row.territory || construction::territories(self.tab, self.groups),
        }
    }
}

pub fn temporary_map_mode(m: &Memory, idler: usize, base: u32) -> Result<Option<Option<u32>>> {
    let owner = m.ptr(idler + MACRO)?;
    if owner == 0 {
        return Ok(None);
    }
    let root = m.ptr(owner + Kind::Builder.root())?;
    if !WidgetPass::new(m, &|| true).is_sliding_open(root)? {
        return Ok(None);
    }
    let hosted = panels::uses_ordered_inputs()
        .then(|| {
            HOSTS.with_borrow(|hosts| {
                let host = &hosts.get(&Kind::Builder)?.host;
                (host.owner == owner && host.root.addr() == root).then_some(host.query?)
            })
        })
        .flatten();
    if let Some(current) = hosted {
        let active = construction::query(m.u32(owner + TAB)?, Some(current)).unwrap_or(current);
        let mode = match active {
            Query::Tab(Tab::States) | Query::Estates => Some(0x23),
            Query::Edicts | Query::PickEdict(_) => Some(0x24),
            Query::Investments | Query::Invest(_) => Some(0x48),
            Query::Companies | Query::Hire(_) => Some(0x49),
            Query::Tab(Tab::Diplomacy) | Query::DiplomacyGroup(_) => Some(1),
            Query::Diplomacy(_, _) => (base != 0x3b).then_some(0x30),
            _ => (base != 0x3b).then_some(0x30),
        };
        return Ok(Some(mode));
    }
    let index = m.u32(owner + TAB)? as usize;
    let Some(&tab) = Tab::ALL.get(index) else { return Ok(Some(None)) };
    if tab == Tab::States {
        return Ok(Some(Some(0x23)));
    }
    let tools = m.ptr(owner + 8)?;
    if tools == 0 {
        return Ok(Some(None));
    }
    let tool = m.ptr(tools + index * 8)?;
    if tool == 0 {
        return Ok(Some(None));
    }
    if tab == Tab::Diplomacy {
        let dialog = m.ptr(tool + 0x138)?;
        if dialog == 0 || m.u8(dialog + GuiWindow::OPEN)? == 0 || m.i32(tool + 0x150)? == 0x165 {
            return Ok(Some(Some(1)));
        }
    } else if m.i32(tool + 0xd8)? == 1 {
        return Ok(Some(Some(0x49)));
    }
    Ok(Some((base != 0x3b).then_some(0x30)))
}

pub enum MapBuilder<'a> {
    Closed,
    Open(Option<MapRows<'a>>),
}
pub fn map_rows<'a>(m: &Memory, idler: usize, lease: Option<&'a PublicationLease<'_>>) -> Result<MapBuilder<'a>> {
    let owner = m.ptr(idler + MACRO)?;
    if owner == 0 {
        return Ok(MapBuilder::Closed);
    }
    let root = m.ptr(owner + Kind::Builder.root())?;
    if !WidgetPass::new(m, &|| lease.is_none_or(|l| !l.is_revoked())).is_sliding_open(root)? {
        return Ok(MapBuilder::Closed);
    }
    let page = HOSTS.with_borrow(|hosts| {
        let lease = lease?;
        let host = &hosts.get(&Kind::Builder)?.host;
        if host.owner != owner || host.root.addr() != root || !host.context.same_context(&lease.root()) {
            return None;
        }
        let query = construction::demand(host.query?, host.groups, &host.plans);
        let tab = construction::tab(query)?;
        let rows = match DEMANDS.read(&Kind::Builder, lease) {
            Some(ResolvedDemand::Builders(data)) => data.rows().unwrap_or_default(),
            _ => &[],
        };
        Some(MapRows { root: host.root, actor: lease.root().viewer.seen_as(), query, tab, groups: host.groups, rows })
    });
    Ok(MapBuilder::Open(page))
}

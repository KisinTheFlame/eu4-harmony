use super::*;
use std::ffi::CString;

impl<I> Scope<'_, '_, I> {
    /// The war strip constructs its entries with the idler's shield helper.
    pub(crate) fn shield_group_at<'t>(
        &mut self,
        at: usize,
        rows: impl IntoIterator<Item = RowSpec<'t>>,
        render: impl FnMut(&mut Scope<I>, usize) -> Result<()>,
    ) -> Result<()> {
        self.populate(
            at,
            ListSpec { kind: Kind::ShieldGroup, ..ListSpec::list(b"") },
            &rows.into_iter().take(LIMIT + 1).collect::<Vec<_>>(),
            &|_, _| Ok(()),
            render,
        )
    }

    /// Drop missing data immediately, including rows left by a previous owner.
    pub(crate) fn clear_group(&mut self, at: usize) -> Result<()> {
        self.tree.containers.remove(&at);
        self.w.set(at, overlapping::CLEAR, &[at])
    }

    /// Ledger columns allocate their own boxes and set the width before formatting.
    pub(crate) fn group_at<'t>(
        &mut self,
        at: usize,
        rows: impl IntoIterator<Item = RowSpec<'t>>,
        render: impl FnMut(&mut Scope<I>, usize) -> Result<()>,
    ) -> Result<()> {
        self.populate(
            at,
            ListSpec { kind: Kind::Overlap, ..ListSpec::list(b"") },
            &rows.into_iter().take(LIMIT + 1).collect::<Vec<_>>(),
            &|_, _| Ok(()),
            render,
        )?;
        if at != 0 {
            self.w.set(at, overlapping::FORMAT, &[at])?;
        }
        Ok(())
    }
    pub fn overlapping<'t, T>(
        &mut self,
        prefix: &str,
        per_box: usize,
        items: &'t [T],
        spec: impl Fn(usize, &'t T) -> RowSpec<'t>,
        mut render: impl FnMut(&mut Scope<I>, &T) -> Result<()>,
    ) -> Result<()> {
        let w = self.w;
        chunked(w, self.root, prefix, per_box, items, |at, group| {
            let rows: Vec<_> = group.iter().enumerate().map(|(i, t)| spec(i, t)).collect();
            self.populate(at, ListSpec { kind: Kind::Overlap, ..ListSpec::list(b"") }, &rows, &|_, _| Ok(()), |row, i| render(row, &group[i]))
        })
    }
}

pub(crate) fn chunked<'t, T>(
    w: &WidgetPass,
    root: usize,
    prefix: &str,
    per_box: usize,
    items: &'t [T],
    mut fill: impl FnMut(usize, &'t [T]) -> Result<()>,
) -> Result<()> {
    if per_box == 0 || per_box > LIMIT {
        return Err("invalid overlapping box capacity".into());
    }
    let mut groups = items.chunks(per_box);
    for index in 1..=LIMIT {
        let name = CString::new(format!("{prefix}{index}")).map_err(|_| "invalid box name")?;
        let at = w.overlapping_box(root, &name)?;
        if at == 0 {
            break;
        }
        let group = groups.next().unwrap_or_default();
        fill(at, group)?;
        if !group.is_empty() {
            w.set(at, overlapping::FORMAT, &[at])?;
            if w.m.u8(at + GuiElement::VISIBLE)? != 0 {
                w.visible(at, true)?;
            }
        }
    }
    Ok(())
}

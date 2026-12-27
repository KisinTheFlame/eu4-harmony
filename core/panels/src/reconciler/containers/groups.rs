use super::*;
use std::ffi::CString;

pub(super) fn format_group(w: &WidgetPass, at: usize) -> Result<()> {
    if w.m.u8(at + GuiElement::VISIBLE)? != 0 {
        w.visible(at, true)
    } else {
        w.set(at, overlapping::FORMAT, &[at])
    }
}

impl<I> Scope<'_, '_, I> {
    /// Technology and idea rows depend on the assigned image dimensions.
    /// Format them after painting, without showing a clipped box.
    pub(crate) fn artwork_group<'t>(
        &mut self,
        name: &CStr,
        rows: impl IntoIterator<Item = RowSpec<'t>>,
        render: impl FnMut(&mut Scope<I>, usize) -> Result<()>,
    ) -> Result<()> {
        let at = self.w.overlapping_box(self.root, name)?;
        if at == 0 {
            return Ok(());
        }
        self.populate(at, ListSpec::overlap(name), &rows.into_iter().take(LIMIT + 1).collect::<Vec<_>>(), &|_, _| Ok(()), render)?;
        format_group(self.w, at)
    }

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

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_a_visible_box_opens_its_new_entries() {
        use eu4_harmony_core_native::{
            objects::gui::classes,
            test_image::{Image, Object},
        };

        extern "C" fn show(list: usize) -> usize {
            unsafe { *((list + 8) as *mut u8) = 1 };
            0
        }
        extern "C" fn layout(list: usize) -> usize {
            unsafe { *((list + 8) as *mut u8) = 2 };
            0
        }

        let image = Image::new();
        let m = image.memory();
        image
            .u64(classes::OVERLAPPING_BOX + GuiElement::SHOW, show as *const () as u64)
            .u64(classes::OVERLAPPING_BOX + overlapping::FORMAT, layout as *const () as u64);
        let list = Object::new(0x100).u64(0, m.at(classes::OVERLAPPING_BOX) as u64);
        let pass = WidgetPass::new(m, &|| true);
        for (visible, expected) in [(0, 2), (1, 1), (0, 2)] {
            list.set(GuiElement::VISIBLE, &[visible]);
            format_group(&pass, list.at()).unwrap();
            assert_eq!(m.u8(list.at() + 8).unwrap(), expected);
        }
    }
}

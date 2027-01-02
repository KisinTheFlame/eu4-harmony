use super::*;

impl View<'_, '_> {
    pub(super) fn vassals(&mut self, s: &Diplomacy, creating: bool) -> Result<()> {
        let Some(mut picker) = self.subwindow(b"vassal_select_window", Some(creating))? else { return Ok(()) };
        let Some(vassals) = s.vassals.as_ref() else { return Ok(()) };
        picker.local(c"back_button", Local::Vassals(false), TipSpec::Empty)?;
        picker.list(b"vassal_select_list", b"vassal_selection_entry", vassals.entries.iter().map(|v| v.tag.0 as usize), |row, i| {
            let v = &vassals.entries[i];
            row.label_tip(c"name", &v.name, &v.tooltip)?;
            row.label(c"provinces", &v.provinces)?;
            for (key, visible) in [(c"icon_protectorate", false), (c"icon_vassal", true), (c"entry_banner", true)] {
                row.image(IconNode::new(key, visible.then_some(&v.tooltip)).show(RowScripted(visible)))?;
            }
            let click = available(v.confirm.as_ref().map(|text| Binding::Colony { tag: v.tag, colony: false, can_play: true, text: text.clone() }));
            row.button(shield(c"vassal_selection_button", v.tag, click, &v.tooltip)).map(drop)
        })
    }
}

use super::*;

fn write_shield_color(m: &Memory, node: usize, base_offset: usize, color: &ShieldFlagColor) -> Result<()> {
    m.write(node + base_offset, &color.kind.to_le_bytes())?;
    let mut rgba_bytes = [0u8; 16];
    for (i, word) in color.rgba.iter().enumerate() {
        rgba_bytes[i * 4..(i + 1) * 4].copy_from_slice(&word.to_le_bytes());
    }
    m.write(node + base_offset + SHIELD_COLOR_RGBA_OFFSET, &rgba_bytes)?;
    m.write(node + base_offset + SHIELD_COLOR_WHITE_OFFSET, &[color.white])?;
    Ok(())
}

fn is_masked_shield_node(m: &Memory, node: usize) -> Result<bool> {
    if node == 0 || m.vslot(node, SHIELD_NODE_TYPE_SLOT)? == 0 {
        return Ok(false);
    }
    let ty = unsafe { call_vslot_0(m, node, SHIELD_NODE_TYPE_SLOT)? };
    Ok(ty != 0 && m.u32(ty + SHIELD_TYPE_KIND_OFFSET)? == MASKED_SHIELD_KIND)
}

pub(super) fn standard_atlas_block() -> [u8; 32] {
    let mut block = [0u8; 32];
    block[16..24].fill(0xff);
    block
}

pub(super) fn pattern_block(m: &Memory, texture_id: ShieldPatternTextureId) -> Result<[u8; 32]> {
    let mut block = standard_atlas_block();
    if m.base == 0 && m.u8(m.at(RESOLVE_FLAG_PATTERN_TEXTURE)).unwrap_or(0) == 0 {
        // Only a synthetic image without a resolver uses the ID as a marker.
        block[..4].copy_from_slice(&texture_id.0.to_le_bytes());
        return Ok(block);
    }
    let catalog = m.ptr(m.at(FLAG_PATTERN_CATALOG))?;
    if catalog != 0 && RESOLVE_FLAG_PATTERN_TEXTURE.call(m, [catalog, texture_id.0 as usize, block.as_mut_ptr() as usize])? as u8 == 0 {
        // Only AL is defined. Discard even partial writes on failure.
        return Ok(standard_atlas_block());
    }
    Ok(block)
}

fn project_shield_nodes(m: &Memory, button: usize, visual: &ShieldVisual) -> Result<()> {
    // The native +0x130 dereferences the main node unconditionally and asks
    // the country manager to translate negative indices in 0x13a9440.
    let index = i32::from(visual.displayed_tag_index).to_le_bytes();
    m.write(button + BUTTON_SAVED_SHIELD_TAG, &visual.original_tag.0.to_le_bytes())?;
    m.write(button + SHIELD_BUTTON_DISPLAY_TAG_INDEX, &index)?;
    let main = m.ptr(button + SHIELD_BUTTON_MAIN_NODE)?;
    if is_masked_shield_node(m, main)? {
        let slot = i32::try_from(visual.displayed_atlas_slot.0).map_err(|_| "shield atlas slot exceeds signed range")?;
        m.write(main + SHIELD_NODE_TAG_INDEX, &index)?;
        m.write(main + SHIELD_NODE_CLEAR_QWORD, &0u64.to_le_bytes())?;
        m.write(main + SHIELD_NODE_ATLAS_SLOT, &slot.to_le_bytes())?;
    }

    let node = if m.vslot(button, BUTTON_SHIELD_NODE_SLOT)? == 0 { 0 } else { unsafe { call_vslot_0(m, button, BUTTON_SHIELD_NODE_SLOT)? } };
    // 0x10b5291 warms the texture cache even when the button has no node.
    let (colors, emblem, block) = match visual.mode {
        ShieldVisualMode::StandardAtlas => ([ShieldFlagColor::DEFAULT; 3], -1, standard_atlas_block()),
        ShieldVisualMode::CustomPattern { colors, emblem, texture_id } => (colors, emblem, pattern_block(m, texture_id)?),
    };
    if is_masked_shield_node(m, node)? {
        write_shield_color(m, node, SHIELD_COLOR_3, &visual.colonial_tint.unwrap_or_default())?;
        if visual.colonial_tint.is_some() {
            m.write(node + SHIELD_COLONIAL_BLEND, &0.5_f32.to_le_bytes())?;
        }
        for (offset, color) in [SHIELD_COLOR_0, SHIELD_COLOR_1, SHIELD_COLOR_2].into_iter().zip(colors) {
            write_shield_color(m, node, offset, &color)?;
        }
        m.write(node + SHIELD_EMBLEM_INDEX, &emblem.to_le_bytes())?;
        m.write(node + SHIELD_PREPARED_TEXTURE, &block)?;
    }
    Ok(())
}

pub(super) fn apply_pure_shield_visual(m: &Memory, button: usize, visual: &ShieldVisual) -> Result<()> {
    // Only CGuiButton has storage for the saved tag at +0x298.
    if m.vslot(button, gui::GuiButton::SET_COUNTRY)? == m.at(gui::functions::SET_COUNTRY) {
        project_shield_nodes(m, button, visual)?;
    }
    let orig_idx = i32::from(visual.original_tag.index());
    unsafe { call_vslot_1(m, button, SHIELD_SET_INDEX_SLOT, orig_idx as isize as usize)? };
    Ok(())
}

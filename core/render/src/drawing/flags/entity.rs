//! Resolve a map entity's material from the GUI's colors and native atlas.
use super::{capture::Texture, font, Values};
use crate::drawing::panels::{
    self,
    scripted::{FLAG_PATTERN_CATALOG, RESOLVE_FLAG_PATTERN_TEXTURE},
};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::{
    containers, game_string, hooked_memory,
    layout::ValVec,
    memory::Memory,
    objects::GraphicsContext,
    points::{GameFunction, Point},
};
use eu4_harmony_core_world::Tag;

const GRAPHICS: usize = 0x18;
const AVAILABLE: usize = 0x32610;
const LOOKUP: GameFunction<2> = GameFunction::at(0x16c40b0);
const SET_TEXTURE: GameFunction<2> = GameFunction::at(0x14fc1a0);

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::replace_hook(0x131e750, "48 89 5c 24 20 4c 89 44 24 18 48 89 54 24 10 48 89 4c 24 08", "set a map entity's flag and colors", &APPLY),
        Point::keep(LOOKUP, "48 89 5c 24 08 48 89 6c 24 10 48 89 74 24 18 57", "look up a flag atlas texture by name"),
        Point::keep(0x14fc0b0usize, "48 89 5c 24 10 48 89 74 24 18 57 48", "upload entity material"),
        Point::keep(SET_TEXTURE, "48 89 74 24 18 57 48 83 ec 20 48 8b f9 48 8b f2", "assign an entity's flag texture"),
        Point::keep(0x131e9c4, "49 8b 83 10 26 03 00 41 80 7c 05 00 01", "atlas availability by country index").uses(&[AVAILABLE]),
        Point::keep(0x10b284f, "48 89 83 10 26 03 00 48 89 83 18 26 03 00", "atlas availability vector bounds").uses(&[AVAILABLE, AVAILABLE + 8]),
        Point::keep(0x131ea6d, "49 8b 44 24 18 48 8b 98 80 04 00 00", "map graphics and atlas texture manager")
            .uses(&[GRAPHICS, GraphicsContext::TEXTURE_MANAGER]),
        Point::keep(0x1d56b38, "66 6c 61 67 6d 61 70 00", "flag atlas page name stem"),
        Point::keep(0x131ea2a, "66 41 0f 6e 42 20 0f 5b c0 66 41 0f 6e 5a 24 0f 5b db", "entity atlas dimensions").uses(&[0x20, 0x24]),
        Point::keep(0x131eb28, "48 8b 0d d9 ed 01 01", "custom entity flag catalog").uses(&[FLAG_PATTERN_CATALOG]),
        Point::keep(0x4534be, "49 89 40 18 48 8b 44 df 1c 49 89 40 10", "custom texture coordinates and dimensions")
            .uses(&[std::mem::offset_of!(Custom, uv), std::mem::offset_of!(Custom, dimensions)]),
        Point::keep(0x131e8c9, "0f 11 47 10", "entity second color").uses(&[0x10]),
        Point::keep(0x131ebcd, "0f 11 47 20", "entity third color").uses(&[0x20]),
        Point::keep(0x131ea69, "0f 11 5f 30", "entity atlas coordinates").uses(&[std::mem::offset_of!(Material, grid)]),
        Point::keep(0x131e935, "0f 11 67 40", "entity colonial tint").uses(&[std::mem::offset_of!(Material, tint)]),
        Point::keep(0x131eaf0, "0f 11 47 50", "entity flag mode").uses(&[std::mem::offset_of!(Material, mode)]),
        Point::keep(0x1dc1b50, "00 00 00 40 00 00 00 00 00 00 00 00 00 00 00 00", "ordinary entity flag mode"),
        Point::keep(0x1dc1b60, "00 00 80 bf 00 00 00 00 00 00 00 00 00 00 00 00", "custom entity flag mode"),
    ]
}

#[repr(C)]
#[derive(Default)]
struct Custom {
    texture: usize,
    size: u64,
    dimensions: [i32; 2],
    uv: [u32; 2],
}

#[repr(C)]
struct Material {
    colors: [[u32; 4]; 3],
    grid: [u32; 4],
    tint: [u32; 4],
    mode: [u32; 4],
}

const _: () = {
    assert!(size_of::<Custom>() == 0x20);
    assert!(size_of::<Material>() == 0x60);
};

impl Default for Material {
    fn default() -> Self {
        // All three callers initialize the last two vectors before
        // 0x131e750 supplies the white colors for an invalid country.
        Self { colors: [[1f32.to_bits(); 4]; 3], grid: [0; 4], tint: [0; 4], mode: [2f32.to_bits(), 0, 0, 0] }
    }
}

impl Material {
    fn atlas(&mut self, m: &Memory, map: usize, index: usize) -> Result<Option<usize>> {
        let graphics = m.ptr(map + GRAPHICS)?;
        if graphics == 0 || ValVec::<u8>::from_addr(graphics + AVAILABLE).unwrap().get(m, index, containers::MOST)? != Some(1) {
            return Ok(None);
        }
        let Some(cell) = font::atlas_cell(m, graphics, index)? else { return Ok(None) };
        let manager = m.ptr(graphics + GraphicsContext::TEXTURE_MANAGER)?;
        if manager == 0 {
            return Ok(None);
        }
        // The ordinary shader receives height before width.
        self.grid = [(cell.height as f32).to_bits(), (cell.width as f32).to_bits(), cell.uv as u32, (cell.uv >> 32) as u32];
        game_string::with_string(m, format!("flagmap{}", cell.number).as_bytes(), |name| LOOKUP.call(m, [manager, name])).map(Some)
    }

    fn custom(&mut self, m: &Memory, texture: u32) -> Result<Option<usize>> {
        self.mode[0] = (-1f32).to_bits();
        let catalog = m.ptr(m.at(FLAG_PATTERN_CATALOG))?;
        let mut block = Custom::default();
        if catalog == 0 || RESOLVE_FLAG_PATTERN_TEXTURE.call(m, [catalog, texture as usize, std::ptr::from_mut(&mut block) as usize])? as u8 == 0 {
            return Ok(None);
        }
        let [x, y] = block.dimensions;
        self.grid = [(x as f32).to_bits(), (y as f32).to_bits(), block.uv[0], block.uv[1]];
        Ok(Some(block.texture))
    }
}

fn apply(m: &Memory, values: &Values, map: usize, tag: Tag, entity: usize, out: usize) -> Result<()> {
    let mut material = Material::default();
    let texture = if let Some(design) = values.entity(tag) {
        material.colors = design.colors;
        material.tint = design.tint;
        match design.texture {
            Texture::Atlas(index) => material.atlas(m, map, index),
            Texture::Custom(texture) => material.custom(m, texture),
        }
    } else {
        Ok(None)
    };
    // Six fully initialized vectors, including when the texture is absent.
    let bytes = unsafe { std::slice::from_raw_parts(std::ptr::from_ref(&material).cast(), size_of::<Material>()) };
    m.write(out, bytes)?;
    if let Some(texture) = texture? {
        SET_TEXTURE.call(m, [entity, texture])?;
    }
    Ok(())
}

pub(in crate::drawing) fn apply_entity_material(m: &Memory, values: &Values, map: usize, tag: Tag, entity: usize) -> Result<()> {
    let mut material = Material::default();
    let ptr = std::ptr::from_mut(&mut material) as usize;
    apply(m, values, map, tag, entity, ptr)?;
    GameFunction::at(0x14fc0b0).call(m, [entity, ptr, size_of::<Material>()])?;
    Ok(())
}
replace_hook! {
    APPLY(ctx) => {
        if !panels::on_gui_thread() {
            return Replace::Original;
        }
        let Some(values) = super::draw_values().or_else(super::latest) else {
            return Replace::Original;
        };
        if let Err(e) = apply(&hooked_memory(), &values, ctx.rcx, Tag(ctx.rdx as u64), ctx.r8, ctx.r9) {
            log_once!("drawing: could not apply the entity flag: {e}");
        }
        Replace::Return
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drawing::flags::capture::tests::colony;
    use eu4_harmony_core_native::test_image::{Image, Object};

    extern "C" fn set(entity: *mut usize, texture: usize) -> usize {
        unsafe { entity.write(texture) };
        0
    }

    #[test]
    fn the_entity_uses_the_parent_pattern_and_the_colonial_tint_without_a_country_table() {
        extern "C" fn resolve(catalog: usize, texture: usize, block: *mut Custom) -> usize {
            unsafe {
                block.write(Custom { texture: catalog + texture, dimensions: [3, 5], uv: [11, 12], ..Default::default() });
            }
            1
        }
        let image = Image::new();
        image.u64(FLAG_PATTERN_CATALOG, 200).function(RESOLVE_FLAG_PATTERN_TEXTURE.rva(), resolve as *const ()).function(SET_TEXTURE.rva(), set as *const ());
        let values = colony(19);
        let mut out = Material::default();
        let mut texture = 0usize;
        let apply_to = |tag, texture: &mut usize, out: &mut Material| {
            apply(image.memory(), &values, 0, tag, std::ptr::from_mut(texture) as usize, std::ptr::from_mut(out) as usize).unwrap();
        };
        apply_to(values.lookup(*b"C00"), &mut texture, &mut out);
        assert_eq!(texture, 219);
        assert_eq!(out.grid, [3f32.to_bits(), 5f32.to_bits(), 11, 12]);
        assert_eq!(out.tint, [1, 2, 3, 4]);
        assert_eq!(out.mode, [(-1f32).to_bits(), 0, 0, 0]);
        apply_to(Tag(0), &mut texture, &mut out);
        assert_eq!(out.colors, [[1f32.to_bits(); 4]; 3]);
        assert_eq!(out.grid, [0; 4]);
        assert_eq!(out.tint, [0; 4]);
        assert_eq!(out.mode, [2f32.to_bits(), 0, 0, 0]);
    }

    #[test]
    fn the_ordinary_entity_uses_the_named_page_and_its_grid_without_a_world() {
        extern "C" fn lookup(manager: usize, name: usize) -> usize {
            if unsafe { game_string::raw_bytes(name) } == Some(b"flagmap1".as_slice()) {
                manager
            } else {
                0
            }
        }
        let image = Image::new();
        image.function(LOOKUP.rva(), lookup as *const ()).function(SET_TEXTURE.rva(), set as *const ());
        let rows = Object::new(0x18).vector(0, &[0, (12 << 32) | 11]);
        let page = Object::new(0x28).u64(8, rows.at() as u64).u64(16, (rows.at() + 0x18) as u64).i32(0x20, 5).i32(0x24, 3);
        let graphics = Object::new(0x32670)
            .vector(AVAILABLE, &[1 << 24])
            .vector(0x32628, &[0, page.at() as u64])
            .vector(0x32640, &[0, 257 << 32])
            .i32(0x32668, 256)
            .u64(GraphicsContext::TEXTURE_MANAGER, 1234);
        let map = Object::new(0x20).points_to(GRAPHICS, graphics);
        let mut texture = 0usize;
        let mut out = Material::default();
        let values = colony(0);
        apply(image.memory(), &values, map.at(), values.lookup(*b"k_s"), std::ptr::from_mut(&mut texture) as usize, std::ptr::from_mut(&mut out) as usize)
            .unwrap();
        assert_eq!(texture, 1234);
        assert_eq!(out.grid, [3f32.to_bits(), 5f32.to_bits(), 11, 12]);
        assert_eq!(out.mode[0], 2f32.to_bits());
    }
}

#!/usr/bin/env python3
"""Build Steam Workshop cover and showcase images from clean raw assets.

Outputs generated artifacts into `target/workshop-media/` so only clean source
assets and this script are tracked in Git.
"""

from __future__ import annotations

from pathlib import Path
import tomllib
from PIL import Image, ImageDraw, ImageFilter, ImageFont

ROOT = Path(__file__).resolve().parents[2]
RAW = ROOT / "workshop" / "media" / "raw"
FONTS = ROOT / "fonts"
OUT = ROOT / "target" / "workshop-media"


def load_workspace_release() -> tuple[str, str | None]:
    data = tomllib.loads((ROOT / "Cargo.toml").read_text(encoding="utf-8"))
    version = str(data["workspace"]["package"]["version"])
    codename = data.get("workspace", {}).get("metadata", {}).get("harmony", {}).get("codename")
    if isinstance(codename, str) and codename.strip():
        return version, codename.strip()
    return version, None


def load_workshop_ids() -> tuple[str, str, str]:
    data = tomllib.loads((ROOT / "workshop" / "item.toml").read_text(encoding="utf-8"))
    public_id = int(data.get("published_file_id", 0))
    beta_id = int(data.get("beta_published_file_id", 0))
    active = public_id if public_id != 0 else beta_id
    if active == 0:
        raise ValueError("workshop/item.toml has neither published_file_id nor beta_published_file_id set")
    featured = data.get("featured_mods", {})
    ct_id = int(featured.get("convenience_tools_id", 3838535796))
    rc_id = int(featured.get("regional_combat_id", 3837793510))
    return str(active), str(ct_id), str(rc_id)


VERSION, CODENAME = load_workspace_release()
ACTIVE_WORKSHOP_ID, CONVENIENCE_TOOLS_ID, REGIONAL_COMBAT_ID = load_workshop_ids()

# Palette aligned with the teal-gold parchment cover and Harmony's dark UI.
BG_TOP = (13, 21, 32)
BG_BOT = (21, 33, 48)
CARD_BG = (25, 38, 54)
CARD_BG_ALT = (20, 31, 45)
CARD_BORDER = (52, 74, 98)
TEAL = (68, 190, 174)
TEAL_DARK = (24, 72, 68)
GOLD = (218, 179, 102)
GOLD_SOFT = (182, 149, 86)
TEXT_PRIMARY = (244, 238, 227)
TEXT_MUTED = (158, 177, 196)
MUTED_BAR = (86, 102, 120)
BEFORE_TAG = (178, 86, 78)


def load_font(candidates: list[Path | str], size: int) -> ImageFont.FreeTypeFont:
    win_fonts = Path("C:/Windows/Fonts")
    for item in candidates:
        p = Path(item)
        if not p.is_absolute():
            p = win_fonts / p
        if p.is_file():
            return ImageFont.truetype(str(p), size)
    raise FileNotFoundError(f"None of these fonts exist: {candidates}")


def font_serif(size: int, bold: bool = False, italic: bool = False) -> ImageFont.FreeTypeFont:
    if bold and italic:
        names = ["georgiaz.ttf", "georgiab.ttf", "timesbi.ttf"]
    elif bold:
        names = ["georgiab.ttf", "timesbd.ttf", "segoeuib.ttf"]
    elif italic:
        names = ["georgiai.ttf", "timesi.ttf", "segoeuii.ttf"]
    else:
        names = ["georgia.ttf", "times.ttf", "segoeui.ttf"]
    return load_font(names, size)


def font_sans(size: int, weight: str = "regular") -> ImageFont.FreeTypeFont:
    if weight == "bold":
        names = ["segoeuib.ttf", "arialbd.ttf"]
    elif weight == "semibold":
        names = ["seguisb.ttf", "segoeuib.ttf", "arialbd.ttf"]
    else:
        names = ["segoeui.ttf", "arial.ttf"]
    return load_font(names, size)


def font_mono(size: int, bold: bool = False) -> ImageFont.FreeTypeFont:
    names = ["consolab.ttf", "consola.ttf"] if bold else ["consola.ttf", "lucon.ttf"]
    return load_font(names, size)


def font_zh_serif(size: int, bold: bool = True) -> ImageFont.FreeTypeFont:
    names = (
        [FONTS / "simp_chinese_default_heading.ttf", "msyhbd.ttc", "simhei.ttf"]
        if bold
        else [FONTS / "simp_chinese_default_body.ttf", "msyh.ttc", "simsun.ttc"]
    )
    return load_font(names, size)


def font_zh_sans(size: int, bold: bool = False) -> ImageFont.FreeTypeFont:
    names = ["msyhbd.ttc", FONTS / "simp_chinese_default_heading.ttf"] if bold else ["msyh.ttc", FONTS / "simp_chinese_default_body.ttf"]
    return load_font(names, size)


def make_gradient_canvas(w: int, h: int) -> Image.Image:
    """Smooth vertical dark-slate gradient with subtle teal/gold corner glow."""
    img = Image.new("RGB", (w, h), BG_TOP)
    px = img.load()
    for y in range(h):
        t = y / max(1, h - 1)
        r = int(BG_TOP[0] * (1 - t) + BG_BOT[0] * t)
        g = int(BG_TOP[1] * (1 - t) + BG_BOT[1] * t)
        b = int(BG_TOP[2] * (1 - t) + BG_BOT[2] * t)
        for x in range(w):
            px[x, y] = (r, g, b)

    overlay = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    od = ImageDraw.Draw(overlay)
    # Soft ambient top-right teal halo and bottom-left gold halo
    od.ellipse((w - 700, -320, w + 260, 560), fill=(68, 190, 174, 24))
    od.ellipse((-300, h - 520, 620, h + 300), fill=(218, 179, 102, 18))
    overlay = overlay.filter(ImageFilter.GaussianBlur(radius=140))
    return Image.alpha_composite(img.convert("RGBA"), overlay).convert("RGB")


def draw_bilingual_header(
    draw: ImageDraw.ImageDraw,
    en_title: str,
    zh_title: str,
    en_sub: str,
    zh_sub: str,
    badge: str = "HARMONY  ·  EU4 1.37.5",
) -> None:
    # Subtle top accent bar
    draw.rectangle((0, 0, 1920, 6), fill=TEAL)
    draw.rectangle((0, 0, 620, 6), fill=GOLD)

    # Small uppercase kicker badge on the right
    bf = font_sans(18, "semibold")
    bw = draw.textlength(badge, font=bf)
    bx = 1920 - 80 - int(bw) - 34
    draw.rounded_rectangle((bx, 42, 1920 - 80, 82), radius=20, fill=(24, 42, 58), outline=CARD_BORDER, width=2)
    draw.text((bx + 17, 50), badge, font=bf, fill=GOLD)

    # Main bilingual title: English serif bold + gold separator + Chinese serif bold
    ef = font_serif(42, bold=True)
    zf = font_zh_serif(38, bold=True)
    draw.text((80, 38), en_title, font=ef, fill=TEXT_PRIMARY)
    ew = int(draw.textlength(en_title, font=ef))
    sep = "  ·  "
    draw.text((80 + ew, 38), sep, font=ef, fill=GOLD)
    sw = int(draw.textlength(sep, font=ef))
    draw.text((80 + ew + sw, 40), zh_title, font=zf, fill=GOLD)

    # Bilingual subtitle: concise Chinese + subtle divider + English
    zsf = font_zh_sans(21)
    esf = font_sans(20)
    draw.text((80, 99), zh_sub, font=zsf, fill=(214, 224, 236))
    zw = int(draw.textlength(zh_sub, font=zsf))
    draw.text((80 + zw + 16, 100), "|", font=esf, fill=(84, 106, 130))
    draw.text((80 + zw + 36, 101), en_sub, font=esf, fill=TEXT_MUTED)
    draw.line((80, 144, 1840, 144), fill=(44, 62, 84), width=2)


def draw_pill(
    draw: ImageDraw.ImageDraw,
    x: int,
    y: int,
    text: str,
    bg: tuple[int, int, int],
    fg: tuple[int, int, int] = TEXT_PRIMARY,
    outline: tuple[int, int, int] | None = None,
    size: int = 20,
    pad_x: int = 18,
    pad_y: int = 8,
    cjk: bool = False,
) -> tuple[int, int]:
    f = font_zh_sans(size, bold=True) if cjk else font_sans(size, "semibold")
    bbox = draw.textbbox((0, 0), text, font=f)
    tw, th = bbox[2] - bbox[0], bbox[3] - bbox[1]
    w, h = tw + pad_x * 2, th + pad_y * 2 + 2
    draw.rounded_rectangle((x, y, x + w, y + h), radius=h // 2, fill=bg, outline=outline, width=2 if outline else 0)
    draw.text((x + pad_x, y + pad_y - bbox[1]), text, font=f, fill=fg)
    return w, h


def wrap_text(draw: ImageDraw.ImageDraw, text: str, f: ImageFont.FreeTypeFont, max_w: int) -> list[str]:
    words = text.split()
    lines: list[str] = []
    cur = ""
    for word in words:
        trial = f"{cur} {word}".strip()
        if draw.textlength(trial, font=f) <= max_w:
            cur = trial
        else:
            if cur:
                lines.append(cur)
            cur = word
    if cur:
        lines.append(cur)
    return lines


def paste_rounded(base: Image.Image, patch: Image.Image, box: tuple[int, int], radius: int = 14) -> None:
    mask = Image.new("L", patch.size, 0)
    ImageDraw.Draw(mask).rounded_rectangle((0, 0, patch.width, patch.height), radius=radius, fill=255)
    base.paste(patch, box, mask)


def draw_check(d: ImageDraw.ImageDraw, x: int, y: int, size: int, color: tuple[int, int, int], width: int = 3) -> None:
    """Draw a crisp vector checkmark (avoids missing-glyph boxes in fonts lacking U+2713)."""
    p1 = (x, y + int(size * 0.55))
    p2 = (x + int(size * 0.38), y + int(size * 0.90))
    p3 = (x + size, y + int(size * 0.15))
    d.line([p1, p2, p3], fill=color, width=width, joint="curve")


def build_thumbnail() -> Path:
    """Compose the public bilingual Workshop cover from the clean text-free watercolor base."""
    return _compose_bilingual_thumbnail(OUT / "thumbnail.png", beta=False)


def build_thumbnail_beta() -> Path:
    """Compose the beta bilingual Workshop cover with a clear BETA badge from the text-free base."""
    return _compose_bilingual_thumbnail(OUT / "thumbnail-beta.png", beta=True)


def _draw_dot_separated_row(
    d: ImageDraw.ImageDraw,
    cx: float,
    y: float,
    parts: list[str],
    font: ImageFont.FreeTypeFont,
    fill: tuple[int, int, int, int],
    dot_fill: tuple[int, int, int, int],
    gap: float,
    dot_radius: float,
) -> None:
    """Draw a horizontally centered row of text segments separated by crisp vector dots."""
    boxes = [d.textbbox((0, 0), part, font=font) for part in parts]
    widths = [b[2] - b[0] for b in boxes]
    heights = [b[3] - b[1] for b in boxes]
    row_h = max(heights)
    total_w = sum(widths) + gap * max(0, len(parts) - 1)
    x = cx - total_w / 2
    for idx, (part, b, pw, ph) in enumerate(zip(parts, boxes, widths, heights)):
        ty = y + (row_h - ph) / 2 - b[1]
        d.text((x - b[0], ty), part, font=font, fill=fill)
        if idx < len(parts) - 1:
            dot_x = x + pw + gap / 2
            dot_y = y + row_h / 2
            d.ellipse((dot_x - dot_radius, dot_y - dot_radius, dot_x + dot_radius, dot_y + dot_radius), fill=dot_fill)
        x += pw + gap


def _compose_bilingual_thumbnail(out: Path, *, beta: bool) -> Path:
    base = Image.open(RAW / "thumbnail-base.png").convert("RGBA")
    w, h = base.size  # 1254x1254 native artwork; compose at native resolution then downsample to 1024x1024
    s = w / 1254.0

    zh_title_font = load_font(["STFANGSO.TTF", "simfang.ttf", FONTS / "simp_chinese_default_body.ttf"], int(188 * s))
    en_title_font = load_font(["GARA.TTF", "pala.ttf", "georgia.ttf"], int(124 * s))
    sub_zh_font = load_font(["STFANGSO.TTF", "simfang.ttf", FONTS / "simp_chinese_default_body.ttf"], int(40 * s))
    sub_en_font = load_font(["GARAIT.TTF", "palai.ttf", "georgiai.ttf"], int(42 * s))

    def draw_centered(d: ImageDraw.ImageDraw, y: float, text: str, font: ImageFont.FreeTypeFont, fill: tuple[int, int, int, int]) -> None:
        b = d.textbbox((0, 0), text, font=font)
        d.text((w / 2 - (b[2] - b[0]) / 2 - b[0], y - b[1]), text, font=font, fill=fill)

    def draw_wordmark(
        d: ImageDraw.ImageDraw,
        zh_fill: tuple[int, int, int, int],
        en_fill: tuple[int, int, int, int],
        sub_fill: tuple[int, int, int, int],
    ) -> None:
        draw_centered(d, 132 * s, "和  鸣", zh_title_font, zh_fill)
        draw_centered(d, 336 * s, "Harmony", en_title_font, en_fill)

        # Centered bilingual game line: "欧陆风云 IV · EU4 1.37.5"
        p1, p3 = "欧陆风云 IV", "EU4 1.37.5"
        b1 = d.textbbox((0, 0), p1, font=sub_zh_font)
        b3 = d.textbbox((0, 0), p3, font=sub_en_font)
        w1, h1 = b1[2] - b1[0], b1[3] - b1[1]
        w3, h3 = b3[2] - b3[0], b3[3] - b3[1]
        gap = int(42 * s)
        x = w / 2 - (w1 + gap + w3) / 2
        sy = 478 * s
        d.text((x - b1[0], sy - b1[1]), p1, font=sub_zh_font, fill=sub_fill)
        dot_x, dot_y = x + w1 + gap / 2, sy + h1 / 2
        dr = max(2.5, 3.5 * s)
        d.ellipse((dot_x - dr, dot_y - dr, dot_x + dr, dot_y + dr), fill=sub_fill)
        d.text((x + w1 + gap - b3[0], sy + (h1 - h3) / 2 - b3[1] + int(2 * s)), p3, font=sub_en_font, fill=sub_fill)

    halo = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    draw_wordmark(ImageDraw.Draw(halo), (255, 250, 235, 225), (255, 250, 235, 215), (255, 250, 235, 205))
    halo = halo.filter(ImageFilter.GaussianBlur(radius=10))
    composed = Image.alpha_composite(base, halo)

    layer = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    d = ImageDraw.Draw(layer)
    draw_wordmark(d, (24, 84, 80, 255), (28, 92, 86, 255), (48, 98, 92, 248))

    # Flanking gold rules & diamonds beside "Harmony"
    eb = d.textbbox((0, 0), "Harmony", font=en_title_font)
    ew = eb[2] - eb[0]
    cx, ly = w // 2, int(394 * s)
    gap_in, gap_out = int(ew / 2 + 28 * s), int(ew / 2 + 166 * s)
    d.line((cx - gap_out, ly, cx - gap_in, ly), fill=(198, 162, 92, 220), width=max(2, int(2.5 * s)))
    d.line((cx + gap_in, ly, cx + gap_out, ly), fill=(198, 162, 92, 220), width=max(2, int(2.5 * s)))
    r = int(6.5 * s)
    for dx in (-gap_in, gap_in):
        d.polygon([(cx + dx, ly - r), (cx + dx + r, ly), (cx + dx, ly + r), (cx + dx - r, ly)], fill=(198, 162, 92, 240))

    if beta:
        bf = font_zh_sans(int(30 * s), bold=True)
        btxt = "BETA · 测试版"
        bb = d.textbbox((0, 0), btxt, font=bf)
        bw, bh = bb[2] - bb[0], bb[3] - bb[1]
        bpw, bph = bw + int(52 * s), int(52 * s)
        bx0, by0 = (w - bpw) // 2, int(48 * s)
        d.rounded_rectangle(
            (bx0, by0, bx0 + bpw, by0 + bph),
            radius=bph // 2,
            fill=(168, 92, 24, 238),
            outline=(238, 198, 122, 244),
            width=max(3, int(3 * s)),
        )
        d.text((bx0 + (bpw - bw) // 2 - bb[0], by0 + (bph - bh) // 2 - bb[1] - 1), btxt, font=bf, fill=(255, 248, 236, 255))

    # High-contrast dark-teal dual-row pill with tightened symmetric dot spacing
    pill_w, pill_h = int(980 * s), int(146 * s)
    px0 = (w - pill_w) // 2
    py0 = int(560 * s)
    d.rounded_rectangle(
        (px0, py0, px0 + pill_w, py0 + pill_h),
        radius=int(38 * s),
        fill=(21, 66, 63, 236),
        outline=(206, 171, 102, 238),
        width=max(3, int(3.5 * s)),
    )
    zf = load_font([FONTS / "simp_chinese_default_heading.ttf", "msyhbd.ttc"], int(42 * s))
    ef = font_sans(int(27 * s), "semibold")
    _draw_dot_separated_row(
        d,
        w / 2,
        py0 + int(24 * s),
        ["高清字体", "免重启回主菜单", "性能优化"],
        zf,
        fill=(250, 245, 234, 255),
        dot_fill=(214, 182, 114, 240),
        gap=54 * s,
        dot_radius=max(3.0, 3.8 * s),
    )
    _draw_dot_separated_row(
        d,
        w / 2,
        py0 + int(90 * s),
        ["Native UTF-8", "No-Restart", "Faster & Smoother"],
        ef,
        fill=(232, 204, 146, 252),
        dot_fill=(206, 174, 112, 220),
        gap=42 * s,
        dot_radius=max(2.2, 2.7 * s),
    )

    composed = Image.alpha_composite(composed, layer).convert("RGB").resize((1024, 1024), Image.Resampling.LANCZOS)
    # Indexed-PNG compression keeps the 1024x1024 cover well under Steam's 1 MiB cap.
    quantized = composed.quantize(colors=256, method=Image.Quantize.MEDIANCUT, dither=Image.Dither.FLOYDSTEINBERG)
    quantized.save(out, optimize=True)
    assert out.stat().st_size < 1024 * 1024, f"{out.name} exceeds 1 MiB: {out.stat().st_size}"
    return out


def build_thumbnail_zh() -> Path:
    """Compose the Simplified Chinese promotional cover ("和鸣") from the text-free base."""
    base = Image.open(RAW / "thumbnail-base.png").convert("RGBA")
    w, h = base.size
    s = w / 1254.0

    zh_title_font = load_font(["STFANGSO.TTF", "simfang.ttf", "SourceHanSerifCN-Light.otf", FONTS / "simp_chinese_default_body.ttf"], int(224 * s))
    en_sub_font = load_font(["GARA.TTF", "pala.ttf", "georgia.ttf"], int(58 * s))
    zh_sub_font = load_font(["STFANGSO.TTF", "simfang.ttf", FONTS / "simp_chinese_default_body.ttf"], int(42 * s))

    def draw_wordmark(d: ImageDraw.ImageDraw, title_fill: tuple[int, int, int, int], sub_fill: tuple[int, int, int, int]) -> None:
        title = "和 鸣"
        tb = d.textbbox((0, 0), title, font=zh_title_font)
        tx = w / 2 - (tb[2] - tb[0]) / 2 - tb[0]
        ty = 178 * s - tb[1]
        d.text((tx, ty), title, font=zh_title_font, fill=title_fill)

        en = "Harmony"
        eb = d.textbbox((0, 0), en, font=en_sub_font)
        ex = w / 2 - (eb[2] - eb[0]) / 2 - eb[0]
        ey = 406 * s - eb[1]
        d.text((ex, ey), en, font=en_sub_font, fill=sub_fill)

        sub = "欧陆风云 IV 1.37.5 底层增强与扩展框架"
        sb = d.textbbox((0, 0), sub, font=zh_sub_font)
        sx = w / 2 - (sb[2] - sb[0]) / 2 - sb[0]
        sy = 476 * s - sb[1]
        d.text((sx, sy), sub, font=zh_sub_font, fill=sub_fill)

    halo = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    draw_wordmark(ImageDraw.Draw(halo), (255, 250, 235, 215), (255, 250, 235, 200))
    halo = halo.filter(ImageFilter.GaussianBlur(radius=10))
    composed = Image.alpha_composite(base, halo)

    layer = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    d = ImageDraw.Draw(layer)
    draw_wordmark(d, (24, 84, 80, 255), (42, 96, 90, 245))

    cx, dy = int(w / 2), int(544 * s)
    d.line((cx - int(290 * s), dy, cx - int(22 * s), dy), fill=(198, 162, 92, 210), width=max(2, int(2.5 * s)))
    d.line((cx + int(22 * s), dy, cx + int(290 * s), dy), fill=(198, 162, 92, 210), width=max(2, int(2.5 * s)))
    r = int(9 * s)
    d.polygon([(cx, dy - r), (cx + r, dy), (cx, dy + r), (cx - r, dy)], fill=(198, 162, 92, 235))

    hook = "高清字体   ·   免重启回主菜单   ·   性能优化"
    hf = load_font([FONTS / "simp_chinese_default_heading.ttf", "msyhbd.ttc"], int(34 * s))
    hb = d.textbbox((0, 0), hook, font=hf)
    hw, hh = hb[2] - hb[0], hb[3] - hb[1]
    pill_w = hw + int(80 * s)
    pill_h = int(84 * s)
    px0 = (w - pill_w) // 2
    py0 = int(576 * s)
    d.rounded_rectangle(
        (px0, py0, px0 + pill_w, py0 + pill_h),
        radius=pill_h // 2,
        fill=(21, 66, 63, 234),
        outline=(206, 171, 102, 232),
        width=max(3, int(3.5 * s)),
    )
    d.text((px0 + (pill_w - hw) // 2, py0 + (pill_h - hh) // 2 - hb[1] - 1), hook, font=hf, fill=(249, 244, 233, 255))

    composed = Image.alpha_composite(composed, layer).convert("RGB").resize((1024, 1024), Image.Resampling.LANCZOS)
    out = OUT / "thumbnail-zh.png"
    quantized = composed.quantize(colors=256, method=Image.Quantize.MEDIANCUT, dither=Image.Dither.FLOYDSTEINBERG)
    quantized.save(out, optimize=True)
    assert out.stat().st_size < 1024 * 1024, f"thumbnail-zh.png exceeds 1 MiB: {out.stat().st_size}"
    return out


def build_banner_zh() -> Path:
    """Compose the Simplified Chinese 1600px README banner ("和鸣 · Harmony") from banner-base.png."""
    im = Image.open(RAW / "banner-base.png").convert("RGBA")
    target_w = 1600
    im = im.resize((target_w, round(im.height * target_w / im.width)), Image.Resampling.LANCZOS)
    w, h = im.size

    zh_font = load_font(["STFANGSO.TTF", "simfang.ttf", "SourceHanSerifCN-Light.otf", FONTS / "simp_chinese_default_body.ttf"], 172)
    en_font = load_font(["GARA.TTF", "pala.ttf", "georgia.ttf"], 62)
    sub_font = load_font(["STFANGSO.TTF", "simfang.ttf", FONTS / "simp_chinese_default_body.ttf"], 36)
    cx = int(w * 0.382)

    def draw_text(d: ImageDraw.ImageDraw, main_fill: tuple[int, int, int, int], sub_fill: tuple[int, int, int, int]) -> None:
        zh = "和 鸣"
        zb = d.textbbox((0, 0), zh, font=zh_font)
        zw = zb[2] - zb[0]
        zx = cx - zw / 2 - zb[0]
        zy = int(h * 0.08) - zb[1]
        d.text((zx, zy), zh, font=zh_font, fill=main_fill)

        en = "Harmony"
        eb = d.textbbox((0, 0), en, font=en_font)
        ex = cx - (eb[2] - eb[0]) / 2 - eb[0]
        ey = int(h * 0.40) - eb[1]
        d.text((ex, ey), en, font=en_font, fill=sub_fill)

        sub = "欧陆风云 IV 1.37.5"
        sb = d.textbbox((0, 0), sub, font=sub_font)
        sx = cx - (sb[2] - sb[0]) / 2 - sb[0]
        sy = int(h * 0.56) - sb[1]
        d.text((sx, sy), sub, font=sub_font, fill=sub_fill)

    halo = Image.new("RGBA", im.size, (0, 0, 0, 0))
    draw_text(ImageDraw.Draw(halo), (255, 250, 235, 210), (255, 250, 235, 200))
    im.alpha_composite(halo.filter(ImageFilter.GaussianBlur(radius=9)))
    draw_text(ImageDraw.Draw(im), (24, 84, 80, 255), (56, 102, 96, 255))

    out = OUT / "banner.zh-CN.jpg"
    q = 90
    while True:
        im.convert("RGB").save(out, quality=q, optimize=True, progressive=True)
        if out.stat().st_size < 500_000 or q <= 65:
            break
        q -= 5
    return out


STEAM_PREVIEW_MAX_BYTES = 1024 * 1024


def save_slide(img: Image.Image, out: Path) -> Path:
    """Save a showcase slide under Steam ISteamUGC's 1 MiB preview limit."""
    img.save(out, optimize=True)
    if out.stat().st_size >= STEAM_PREVIEW_MAX_BYTES:
        quantized = img.quantize(colors=256, method=Image.Quantize.MEDIANCUT, dither=Image.Dither.NONE)
        quantized.save(out, optimize=True)
    assert out.stat().st_size < STEAM_PREVIEW_MAX_BYTES, f"{out.name} exceeds 1 MiB: {out.stat().st_size}"
    return out


def fit_cover(im: Image.Image, target_w: int, target_h: int) -> Image.Image:
    src_ratio = im.width / im.height
    dst_ratio = target_w / target_h
    if src_ratio > dst_ratio:
        new_w = int(im.height * dst_ratio)
        x0 = (im.width - new_w) // 2
        im = im.crop((x0, 0, x0 + new_w, im.height))
    else:
        new_h = int(im.width / dst_ratio)
        y0 = (im.height - new_h) // 2
        im = im.crop((0, y0, im.width, y0 + new_h))
    return im.resize((target_w, target_h), Image.Resampling.LANCZOS)


def build_01_cjk_fonts() -> Path:
    """1920x1080 bilingual Native UTF-8 showcase: 4K 2x UI scale + SDF map zoom clarity & IME input."""
    img = make_gradient_canvas(1920, 1080)
    d = ImageDraw.Draw(img)
    draw_bilingual_header(
        d,
        "NATIVE UTF-8 & CRISP FONTS",
        "原生 UTF-8 与高清字体",
        "Pixel-sharp at 2x UI scale & close map zoom — plus native CJK IME typing",
        "4K 缩放与近景地图依然锐利 · 全场景原生中文输入",
    )

    before = Image.open(RAW / "capture-map-before-zh.png").convert("RGB")
    after = Image.open(RAW / "capture-map-harmony-zh.png").convert("RGB")

    frame_w, frame_h = 860, 560
    top_y = 172
    lx, rx = 80, 980

    for x0, shot, label, tag_bg, border in [
        (lx, before, "BEFORE · 旧版位图（2x 缩放发糊）", BEFORE_TAG, (118, 70, 68)),
        (rx, after, "AFTER · Harmony 高清矢量 + SDF 地图字", TEAL_DARK, TEAL),
    ]:
        d.rounded_rectangle((x0 - 4, top_y - 4, x0 + frame_w + 4, top_y + frame_h + 4), radius=18, fill=CARD_BG, outline=border, width=3)
        paste_rounded(img, fit_cover(shot, frame_w, frame_h), (x0, top_y), radius=14)
        draw_pill(d, x0 + 18, top_y + 18, label, bg=tag_bg, fg=TEXT_PRIMARY, outline=border, size=18, pad_x=15, pad_y=6, cjk=True)

    # Highlight arrow badge centered between left & right frames
    mid_x, mid_y = 960, top_y + frame_h // 2
    d.ellipse((mid_x - 32, mid_y - 32, mid_x + 32, mid_y + 32), fill=GOLD, outline=BG_TOP, width=4)
    af = font_sans(32, "bold")
    ab = d.textbbox((0, 0), "→", font=af)
    d.text((mid_x - (ab[2] - ab[0]) // 2, mid_y - (ab[3] - ab[1]) // 2 - ab[1] - 2), "→", font=af, fill=BG_TOP)

    # Bottom 2-panel strip: Left = Native UTF-8 in-game input superpowers, Right = Built-in free CJK fonts
    strip_y = 764
    strip_h = 264

    # Left card: Native UTF-8 & IME input highlights (bilingual)
    lw = 860
    d.rounded_rectangle((lx, strip_y, lx + lw, strip_y + strip_h), radius=16, fill=CARD_BG, outline=GOLD_SOFT, width=2)
    pw, _ = draw_pill(d, lx + 24, strip_y + 20, "NATIVE UTF-8 · 原生全场景中文输入", bg=TEAL_DARK, fg=GOLD, outline=GOLD_SOFT, size=16, pad_x=14, pad_y=5, cjk=True)
    d.text((lx + 24 + pw + 16, strip_y + 25), "直连现有汉化与旧档 · Works with existing mods", font=font_zh_sans(16), fill=TEXT_MUTED)
    utf8_points = [
        ("Rename in CJK", "省份 / 部队 / 舰队 / 存档直接中文改名", "Type Chinese, Japanese or Korean directly with your Windows OS IME.", GOLD),
        ("Search & Console", "F 键中文搜省与控制台流畅编辑", "Proper cursor, backspace, copy & paste with zero garbled text or crashes.", TEAL),
        ("East Asian Format", "本地日期与自然战报格式", "Shows 1444年11月11日 dates, family-first names & natural battle titles.", GOLD),
    ]
    py = strip_y + 74
    for en_t, zh_t, desc, accent in utf8_points:
        draw_check(d, lx + 28, py + 5, 16, accent, width=3)
        ef_t = font_sans(20, "bold")
        zf_t = font_zh_sans(19, bold=True)
        d.text((lx + 56, py), en_t, font=ef_t, fill=TEXT_PRIMARY)
        tw = int(d.textlength(en_t, font=ef_t))
        d.text((lx + 56 + tw + 10, py), "·", font=ef_t, fill=accent)
        d.text((lx + 56 + tw + 26, py - 1), zh_t, font=zf_t, fill=accent)
        d.text((lx + 56, py + 28), desc, font=font_zh_sans(16), fill=TEXT_MUTED)
        py += 60

    # Right card: Built-in free CJK default fonts rendered live from fonts/
    rw = 860
    d.rounded_rectangle((rx, strip_y, rx + rw, strip_y + strip_h), radius=16, fill=CARD_BG, outline=CARD_BORDER, width=2)
    pw2, _ = draw_pill(d, rx + 24, strip_y + 20, "BUILT-IN FONTS · 免费内置三语字体", bg=CARD_BG_ALT, fg=TEAL, outline=TEAL, size=16, pad_x=14, pad_y=5, cjk=True)
    d.text((rx + 24 + pw2 + 16, strip_y + 25), "或任选 Windows 字体实时预览 · Live preview", font=font_zh_sans(16), fill=TEXT_MUTED)
    samples = [
        ("简体中文", FONTS / "simp_chinese_default_map.ttf", FONTS / "simp_chinese_default_body.ttf", "大明 · 奥斯曼 · 法兰西", "天命所归 · 1444年11月11日", GOLD),
        ("日本語", FONTS / "japanese_default_heading.otf", FONTS / "japanese_default_body.otf", "日本 · オスマン · フランス", "帝国の繁栄 · 1444年11月11日", TEAL),
        ("한국어", FONTS / "korean_default_heading.ttf", FONTS / "korean_default_body.ttf", "조선 · 오스만 · 프랑스", "제국의 번영 · 1444년 11월 11일", GOLD),
    ]
    sy = strip_y + 76
    for idx, (tag, head_fp, body_fp, map_line, body_line, accent) in enumerate(samples):
        if idx > 0:
            d.line((rx + 24, sy - 8, rx + rw - 24, sy - 8), fill=(42, 60, 80), width=1)
        d.rounded_rectangle((rx + 24, sy + 4, rx + 28, sy + 44), radius=2, fill=accent)
        d.text((rx + 40, sy + 12), tag, font=load_font([body_fp], 20), fill=accent)
        d.text((rx + 148, sy + 7), map_line, font=load_font([head_fp], 22), fill=TEXT_PRIMARY)
        bf_cjk = load_font([body_fp], 18)
        bw = int(d.textlength(body_line, font=bf_cjk))
        d.text((rx + rw - 28 - bw, sy + 12), body_line, font=bf_cjk, fill=(205, 218, 232))
        sy += 60

    return save_slide(img, OUT / "01-cjk-fonts.png")


def build_02_settings_ui() -> Path:
    """1920x1080 bilingual Harmony Settings capture + 4 clear gameplay QoL highlights."""
    img = make_gradient_canvas(1920, 1080)
    d = ImageDraw.Draw(img)
    draw_bilingual_header(
        d,
        "IN-GAME SETTINGS & QOL",
        "游戏内设置与实用优化",
        "Customize fonts, game speeds, achievements & camera anytime in game",
        "主菜单与局内随时调节，所见即所得 · 无需重启修改",
    )

    shot = Image.open(RAW / "capture-settings-en.png").convert("RGB")
    sw, sh = 1054, 820
    sx, sy = 80, 184
    d.rounded_rectangle((sx - 4, sy - 4, sx + sw + 4, sy + sh + 4), radius=20, fill=CARD_BG, outline=GOLD_SOFT, width=3)
    paste_rounded(img, shot.resize((sw, sh), Image.Resampling.LANCZOS), (sx, sy), radius=16)
    draw_pill(d, sx + 22, sy + 20, "LIVE CAPTURE · 游戏内实时设置界面", bg=(20, 34, 48), fg=GOLD, outline=GOLD_SOFT, size=17, pad_x=14, pad_y=6, cjk=True)

    # Right column: 4 clean bilingual player-value cards
    rx = 1176
    rw = 664
    card_h = 186
    gap = 25
    cards = [
        (
            "Any Font, Live Preview",
            "任意系统字体 · 实时效果预览",
            "Pick any Windows font or built-in CJK default for body, headings & map — preview live before saving.",
            TEAL,
        ),
        (
            "Achievements & Ironman Freedom",
            "放宽成就条件 · 铁人局内直接读档",
            "Optionally unlock achievements outside Ironman or with mods, and load saves directly inside Ironman.",
            GOLD,
        ),
        (
            "Custom Speeds, Zoom & Audio",
            "自定义 1–5 档速度 · 镜头缩放 · 音乐音量均衡",
            "Tune speeds 1–5, cap FPS to your display, smooth cursor zoom, and balance music track loudness.",
            TEAL,
        ),
        (
            "Classic EU4 Bugs Fixed",
            "修复经典原版缺陷（含结档时间线）",
            "Fixes Timeline borders & colors, duplicate heir names, reload memory leaks & crashes — rules unchanged.",
            GOLD,
        ),
    ]
    for i, (en_h, zh_h, body, accent) in enumerate(cards):
        cy = sy + i * (card_h + gap)
        d.rounded_rectangle((rx, cy, rx + rw, cy + card_h), radius=16, fill=CARD_BG, outline=CARD_BORDER, width=2)
        d.rounded_rectangle((rx, cy + 20, rx + 7, cy + card_h - 20), radius=3, fill=accent)
        d.text((rx + 30, cy + 18), en_h, font=font_sans(24, "bold"), fill=TEXT_PRIMARY)
        d.text((rx + 30, cy + 52), zh_h, font=font_zh_sans(20, bold=True), fill=accent)
        bf = font_sans(19)
        lines = wrap_text(d, body, bf, rw - 56)
        ly = cy + 92
        for line in lines[:3]:
            d.text((rx + 30, ly), line, font=bf, fill=TEXT_MUTED)
            ly += 28

    return save_slide(img, OUT / "02-settings-ui.png")


def build_03_performance() -> Path:
    """1920x1080 bilingual performance comparison chart (big numbers, zero engine jargon)."""
    img = make_gradient_canvas(1920, 1080)
    d = ImageDraw.Draw(img)
    draw_bilingual_header(
        d,
        "FASTER SAVES, SMOOTHER SPEED 5",
        "性能加速与免重启",
        "Less waiting, smoother late game & instant main menu — vanilla rules untouched",
        "铁人存档不卡屏 · 后期五速更丝滑 · 2 秒直返主菜单",
    )

    lx, lw = 80, 1180
    top_y = 186
    card_h = 228
    gap = 28

    metrics = [
        (
            "Ironman Save Freeze (55 MB)",
            "铁人存档画面停顿",
            "告别每几个月自动存档卡屏  ·  Saves in a blink instead of locking the screen",
            "Vanilla 原版",
            "~1.20 s",
            1.0,
            "Harmony",
            "~0.35 s",
            0.29,
            "-70%",
            "shorter / 更短",
            GOLD,
        ),
        (
            "Late-Game Speed-5 Stutter",
            "后期五速拖动卡顿",
            "五速跑图也能丝滑拖动缩放  ·  Pan & zoom smoothly even at max speed",
            "Vanilla 原版",
            "44.1 ms",
            1.0,
            "Harmony",
            "13.2 ms",
            0.30,
            "-70%",
            "smoother / 更顺",
            TEAL,
        ),
        (
            "Big-Mod Startup Time",
            "大型 Mod 启动耗时",
            "挂大型整合包快三分之一进游戏  ·  Reach the main menu a third faster",
            "Vanilla 原版",
            "31.1 s",
            1.0,
            "Harmony",
            "20.2 s",
            0.65,
            "-35%",
            "faster / 更快",
            TEAL,
        ),
    ]

    for i, (en_t, zh_t, desc, b_lbl, b_val, b_ratio, a_lbl, a_val, a_ratio, stat, stat_sub, accent) in enumerate(metrics):
        cy = top_y + i * (card_h + gap)
        d.rounded_rectangle((lx, cy, lx + lw, cy + card_h), radius=18, fill=CARD_BG, outline=CARD_BORDER, width=2)
        ef_t = font_sans(25, "bold")
        d.text((lx + 32, cy + 20), en_t, font=ef_t, fill=TEXT_PRIMARY)
        tw = int(d.textlength(en_t, font=ef_t))
        d.text((lx + 32 + tw + 12, cy + 20), "·", font=ef_t, fill=accent)
        d.text((lx + 32 + tw + 30, cy + 20), zh_t, font=font_zh_sans(23, bold=True), fill=accent)
        d.text((lx + 32, cy + 58), desc, font=font_zh_sans(18), fill=TEXT_MUTED)

        bar_x = lx + 186
        bar_max_w = 640
        bar_h = 30

        y1 = cy + 110
        d.text((lx + 32, y1 + 3), b_lbl, font=font_zh_sans(18, bold=True), fill=TEXT_MUTED)
        d.rounded_rectangle((bar_x, y1, bar_x + int(bar_max_w * b_ratio), y1 + bar_h), radius=8, fill=MUTED_BAR)
        d.text((bar_x + int(bar_max_w * b_ratio) + 16, y1 + 2), b_val, font=font_sans(21, "semibold"), fill=TEXT_MUTED)

        y2 = cy + 160
        d.text((lx + 32, y2 + 3), a_lbl, font=font_sans(20, "bold"), fill=accent)
        d.rounded_rectangle((bar_x, y2, bar_x + int(bar_max_w * a_ratio), y2 + bar_h), radius=8, fill=accent)
        d.text((bar_x + int(bar_max_w * a_ratio) + 16, y2 + 2), a_val, font=font_sans(22, "bold"), fill=TEXT_PRIMARY)

        sx0 = lx + lw - 216
        d.rounded_rectangle((sx0, cy + 36, lx + lw - 28, cy + card_h - 36), radius=14, fill=CARD_BG_ALT, outline=accent, width=2)
        sf = font_serif(52, bold=True)
        sb = d.textbbox((0, 0), stat, font=sf)
        d.text((sx0 + (188 - (sb[2] - sb[0])) // 2, cy + 60), stat, font=sf, fill=accent)
        ssf = font_zh_sans(17, bold=True)
        ssb = d.textbbox((0, 0), stat_sub, font=ssf)
        d.text((sx0 + (188 - (ssb[2] - ssb[0])) // 2, cy + 138), stat_sub, font=ssf, fill=TEXT_MUTED)

    rx, rw = 1300, 540
    # Card 1: No-Restart Return
    d.rounded_rectangle((rx, top_y, rx + rw, top_y + 420), radius=18, fill=(22, 46, 56), outline=GOLD_SOFT, width=3)
    draw_pill(d, rx + 32, top_y + 28, "INSTANT MAIN MENU · 免重启回主菜单", bg=TEAL_DARK, fg=GOLD, outline=GOLD_SOFT, size=16, pad_x=14, pad_y=6, cjk=True)
    d.text((rx + 32, top_y + 84), "Back to Menu in 2s", font=font_serif(42, bold=True), fill=TEXT_PRIMARY)
    d.text((rx + 32, top_y + 144), "2 秒无重启直返主菜单", font=font_zh_serif(34, bold=True), fill=GOLD)
    d.line((rx + 32, top_y + 206, rx + rw - 32, top_y + 206), fill=(62, 92, 108), width=2)
    d.text((rx + 32, top_y + 220), "Vanilla EU4 · 原版游戏", font=font_zh_sans(17, bold=True), fill=TEXT_MUTED)
    d.text((rx + 32, top_y + 247), "关闭并重开整个游戏 (~20–30 s)", font=font_zh_sans(20), fill=(205, 145, 138))
    d.text((rx + 32, top_y + 276), "Closes & relaunches EU4 (~20–30 s)", font=font_sans(17), fill=(182, 132, 128))
    d.text((rx + 32, top_y + 314), "With Harmony · 开启和鸣", font=font_zh_sans(17, bold=True), fill=TEAL)
    d.text((rx + 32, top_y + 341), "2 秒瞬间返回 · 保留当前地图模式", font=font_zh_sans(21, bold=True), fill=TEXT_PRIMARY)
    d.text((rx + 32, top_y + 372), "Instant return — keeps your map mode", font=font_sans(17), fill=TEXT_MUTED)

    # Card 2: Memory & Rule integrity
    m_y = top_y + 448
    m_h = 292
    d.rounded_rectangle((rx, m_y, rx + rw, m_y + m_h), radius=18, fill=CARD_BG, outline=CARD_BORDER, width=2)
    d.text((rx + 32, m_y + 22), "LIGHTER & 100% FAIR · 更省内存 · 规则零改动", font=font_zh_sans(17, bold=True), fill=TEAL)
    d.text((rx + 32, m_y + 56), "~410 MB", font=font_serif(48, bold=True), fill=TEXT_PRIMARY)
    d.text((rx + 32, m_y + 116), "较传统位图字库 Mod 节省约 410 MB 内存", font=font_zh_sans(19), fill=(210, 222, 234))
    d.text((rx + 32, m_y + 146), "less RAM vs old CJK bitmap font mods", font=font_sans(18), fill=TEXT_MUTED)
    d.line((rx + 32, m_y + 186, rx + rw - 32, m_y + 186), fill=(48, 66, 86), width=1)
    draw_check(d, rx + 34, m_y + 208, 17, GOLD, width=3)
    d.text((rx + 62, m_y + 203), "原版规则数值零改动 · Vanilla rules untouched", font=font_zh_sans(18, bold=True), fill=GOLD)
    draw_check(d, rx + 34, m_y + 246, 17, TEAL, width=3)
    d.text((rx + 62, m_y + 241), "读档与后期整体提速 · Faster loads & late game", font=font_zh_sans(18, bold=True), fill=TEXT_PRIMARY)

    foot = "实测于 Steam Windows EU4 1.37.5（55 MB 铁人档与大型 Mod 基准） · Measured on Steam Windows EU4 1.37.5; gains vary by PC & mod list."
    d.text((80, 996), foot, font=font_zh_sans(16), fill=(128, 146, 166))

    return save_slide(img, OUT / "03-performance.png")


def build_04_qol_features() -> Path:
    """1920x1080 bilingual real in-game screenshot showcase of Harmony's flagship companion mods."""
    img = make_gradient_canvas(1920, 1080)
    d = ImageDraw.Draw(img)
    draw_bilingual_header(
        d,
        "NEW MODS BEYOND VANILLA",
        "突破原版限制的新生态",
        "Native-style panels & smart helpers that regular EU4 scripts can't build",
        "原生风格窗口与智能辅助模组 · 普通脚本无法实现的新玩法",
    )

    ct_shot = Image.open(RAW / "capture-convenience-tools-en.png").convert("RGB")
    rc_raw = Image.open(RAW / "capture-regional-combat-en.png").convert("RGB")
    # Crop Regional Combat cleanly to show single_unitpanel, glowing Zone button, Radius 5 dialog & green France zone
    rc_shot = rc_raw.crop((12, 130, 1212, 955)) if rc_raw.size == (1920, 1080) else rc_raw

    cards = [
        (
            80,
            "Convenience Tools",
            "便捷工具",
            f"ID {CONVENIENCE_TOOLS_ID}",
            "IN-GAME PANEL",
            ct_shot,
            "一键全国批量建州、弃州与烧地，严格遵守原版行政容量与贸易公司规则。",
            "One-click country-wide Make States, Abandon States & Raze — strictly following vanilla rules.",
            TEAL,
        ),
        (
            980,
            "Regional Combat",
            "区域战斗",
            f"ID {REGIONAL_COMBAT_ID}",
            "DEFENSE ZONE",
            rc_shot,
            "为部队划定作战半径，自动追击防区内可见敌军、收复失地并在空闲时回防。",
            "Assign a defense radius — automatically hunts enemies in zone, retakes provinces & returns to base.",
            GOLD,
        ),
    ]

    card_y = 178
    card_w = 860
    card_h = 746
    shot_w = 804
    shot_h = 524

    for x0, en_title, zh_title, wid, pill_txt, shot, zh_desc, en_desc, accent in cards:
        d.rounded_rectangle((x0, card_y, x0 + card_w, card_y + card_h), radius=20, fill=CARD_BG, outline=accent, width=2)
        # Card top bar: bilingual title + compact Workshop ID + right-aligned badge
        ef_c = font_serif(31, bold=True)
        zf_c = font_zh_serif(27, bold=True)
        d.text((x0 + 28, card_y + 22), en_title, font=ef_c, fill=TEXT_PRIMARY)
        tw = int(d.textlength(en_title, font=ef_c))
        d.text((x0 + 28 + tw + 10, card_y + 22), "·", font=ef_c, fill=accent)
        d.text((x0 + 28 + tw + 28, card_y + 24), zh_title, font=zf_c, fill=accent)
        zw = int(d.textlength(zh_title, font=zf_c))
        d.text((x0 + 28 + tw + 28 + zw + 16, card_y + 32), wid, font=font_mono(17), fill=TEXT_MUTED)

        pf = font_sans(15, "bold")
        pb = d.textbbox((0, 0), pill_txt, font=pf)
        pw = (pb[2] - pb[0]) + 24
        draw_pill(d, x0 + card_w - 28 - pw, card_y + 26, pill_txt, bg=CARD_BG_ALT, fg=accent, outline=accent, size=15, pad_x=12, pad_y=5)

        # Framed live gameplay screenshot (100% unobstructed)
        sx = x0 + (card_w - shot_w) // 2
        sy = card_y + 78
        d.rounded_rectangle((sx - 3, sy - 3, sx + shot_w + 3, sy + shot_h + 3), radius=15, fill=CARD_BG_ALT, outline=CARD_BORDER, width=2)
        paste_rounded(img, fit_cover(shot, shot_w, shot_h), (sx, sy), radius=12)

        # Bilingual description under screenshot (1 clean Chinese line + 2 concise English lines)
        ly = sy + shot_h + 20
        d.text((x0 + 28, ly), zh_desc, font=font_zh_sans(19, bold=True), fill=(224, 232, 240))
        bf = font_sans(19)
        ly += 34
        for line in wrap_text(d, en_desc, bf, card_w - 56)[:2]:
            d.text((x0 + 28, ly), line, font=bf, fill=TEXT_MUTED)
            ly += 27

    # Bottom slim bilingual trust strip
    ty = 950
    d.rounded_rectangle((80, ty, 1840, 1026), radius=14, fill=(20, 34, 48), outline=CARD_BORDER, width=2)
    trust = "透明展示权限 Transparent Permissions   ·   播放集照常启用 Normal Playset   ·   原版规则不变 Zero Rule Changes"
    tf = font_zh_sans(19, bold=True)
    tb = d.textbbox((0, 0), trust, font=tf)
    d.text(((1920 - (tb[2] - tb[0])) // 2, ty + 25), trust, font=tf, fill=TEXT_PRIMARY)

    return save_slide(img, OUT / "04-qol-features.png")


def build_05_install_guide() -> Path:
    """1920x1080 bilingual 3-step visual install diagram (no personal filesystem paths)."""
    img = make_gradient_canvas(1920, 1080)
    d = ImageDraw.Draw(img)
    draw_bilingual_header(
        d,
        "INSTALL ONCE IN 30 SECONDS",
        "30 秒一次性安装",
        "Subscribing alone does not activate Harmony — copy version.dll once; Steam handles updates",
        "光点订阅不生效 · 仅需复制 1 个文件一次，后续 Steam 自动更新",
    )

    top_y = 190
    col_h = 684

    # Step 1 (left, narrow)
    s1x, s1w = 80, 420
    d.rounded_rectangle((s1x, top_y, s1x + s1w, top_y + col_h), radius=20, fill=CARD_BG, outline=CARD_BORDER, width=2)
    draw_pill(d, s1x + 28, top_y + 28, "STEP 1 · 订阅", bg=GOLD, fg=BG_TOP, size=18, pad_x=16, pad_y=6, cjk=True)
    d.text((s1x + 28, top_y + 84), "Subscribe on Steam", font=font_serif(32, bold=True), fill=TEXT_PRIMARY)
    d.text((s1x + 28, top_y + 130), "在创意工坊点击订阅", font=font_zh_serif(28, bold=True), fill=GOLD)
    d.text((s1x + 28, top_y + 190), "点击本页「订阅」并等待 Steam 下载完成。", font=font_zh_sans(19), fill=(214, 224, 236))
    for i, line in enumerate(wrap_text(d, "Click Subscribe on this page and let Steam finish downloading Harmony.", font_sans(19), s1w - 56)):
        d.text((s1x + 28, top_y + 230 + i * 28), line, font=font_sans(19), fill=TEXT_MUTED)
    # Visual mock Subscribe button
    bx0, by0 = s1x + 48, top_y + 390
    d.rounded_rectangle((bx0, by0, bx0 + 324, by0 + 78), radius=12, fill=(92, 138, 26), outline=(146, 206, 62), width=3)
    bf = font_zh_sans(24, bold=True)
    btn_txt = "Subscribed · 已订阅"
    bb = d.textbbox((0, 0), btn_txt, font=bf)
    tw = bb[2] - bb[0]
    total_w = 22 + 12 + tw
    sx_btn = bx0 + (324 - total_w) // 2
    draw_check(d, sx_btn, by0 + 27, 22, (255, 255, 255), width=4)
    d.text((sx_btn + 34, by0 + 23), btn_txt, font=bf, fill=(255, 255, 255))
    d.text((s1x + 28, top_y + 526), "Workshop ID · 工坊编号:", font=font_zh_sans(18, bold=True), fill=TEXT_MUTED)
    d.text((s1x + 28, top_y + 558), ACTIVE_WORKSHOP_ID, font=font_mono(26, bold=True), fill=TEAL)

    # Step 2 (center, wide — hero visual)
    s2x, s2w = 536, 868
    d.rounded_rectangle((s2x, top_y, s2x + s2w, top_y + col_h), radius=20, fill=CARD_BG, outline=TEAL, width=3)
    draw_pill(d, s2x + 28, top_y + 28, "STEP 2 · ONLY ONCE · 仅需复制一次", bg=TEAL, fg=BG_TOP, size=18, pad_x=16, pad_y=6, cjk=True)
    ef_s2 = font_serif(30, bold=True)
    t_s2 = "Copy version.dll next to eu4.exe"
    d.text((s2x + 28, top_y + 84), t_s2, font=ef_s2, fill=TEXT_PRIMARY)
    d.text((s2x + 28, top_y + 124), "将 version.dll 复制到 eu4.exe 同级目录", font=font_zh_sans(21, bold=True), fill=TEAL)

    # Two mock Explorer windows side-by-side with clear copy arrow
    win_y = top_y + 168
    win_h = 300
    win_w = 356
    w1x = s2x + 32
    w2x = s2x + s2w - 32 - win_w

    # Left Explorer: Workshop folder
    d.rounded_rectangle((w1x, win_y, w1x + win_w, win_y + win_h), radius=12, fill=CARD_BG_ALT, outline=CARD_BORDER, width=2)
    d.rounded_rectangle((w1x, win_y, w1x + win_w, win_y + 44), radius=12, fill=(32, 48, 68))
    d.rectangle((w1x, win_y + 32, w1x + win_w, win_y + 44), fill=(32, 48, 68))
    d.text((w1x + 16, win_y + 11), "Workshop Folder · 工坊文件夹", font=font_zh_sans(16, bold=True), fill=GOLD)
    d.text((w1x + 16, win_y + 54), f"...\\workshop\\content\\236850\\{ACTIVE_WORKSHOP_ID}", font=font_mono(14), fill=TEXT_MUTED)
    for j, (fname, hl) in enumerate([("eu4-harmony\\", False), ("descriptor.mod", False), ("version.dll", True), ("thumbnail.png", False)]):
        fy = win_y + 92 + j * 47
        if hl:
            d.rounded_rectangle((w1x + 14, fy - 6, w1x + win_w - 14, fy + 33), radius=8, fill=TEAL_DARK, outline=TEAL, width=2)
        d.text((w1x + 26, fy + 2), fname, font=font_mono(20, bold=hl), fill=TEXT_PRIMARY if hl else TEXT_MUTED)

    # Arrow between folders
    ax0, ax1, ay = w1x + win_w + 14, w2x - 14, win_y + 198
    d.line((ax0, ay, ax1 - 14, ay), fill=TEAL, width=6)
    d.polygon([(ax1, ay), (ax1 - 22, ay - 14), (ax1 - 22, ay + 14)], fill=TEAL)
    d.text((ax0 + 6, ay - 36), "COPY", font=font_sans(18, "bold"), fill=TEAL)

    # Right Explorer: EU4 Game folder
    d.rounded_rectangle((w2x, win_y, w2x + win_w, win_y + win_h), radius=12, fill=CARD_BG_ALT, outline=CARD_BORDER, width=2)
    d.rounded_rectangle((w2x, win_y, w2x + win_w, win_y + 44), radius=12, fill=(32, 48, 68))
    d.rectangle((w2x, win_y + 32, w2x + win_w, win_y + 44), fill=(32, 48, 68))
    d.text((w2x + 16, win_y + 11), "EU4 Game Folder · 游戏目录", font=font_zh_sans(16, bold=True), fill=GOLD)
    d.text((w2x + 16, win_y + 54), "...\\common\\Europa Universalis IV\\", font=font_mono(14), fill=TEXT_MUTED)
    for j, (fname, hl) in enumerate([("dlc\\", False), ("eu4.exe", False), ("version.dll   ← 粘贴至此", True), ("steam_api64.dll", False)]):
        fy = win_y + 92 + j * 47
        if hl:
            d.rounded_rectangle((w2x + 14, fy - 6, w2x + win_w - 14, fy + 33), radius=8, fill=TEAL_DARK, outline=TEAL, width=2)
            d.text((w2x + 26, fy + 2), "version.dll", font=font_mono(19, bold=True), fill=TEXT_PRIMARY)
            d.text((w2x + 162, fy + 2), "← 粘贴至此", font=font_zh_sans(17, bold=True), fill=GOLD)
        else:
            d.text((w2x + 26, fy + 2), fname, font=font_mono(19, bold=False), fill=TEXT_MUTED)

    # Option A PowerShell hint bar below the mock folders
    ps_y = win_y + win_h + 24
    d.rounded_rectangle((s2x + 32, ps_y, s2x + s2w - 32, top_y + col_h - 28), radius=12, fill=(18, 29, 42), outline=GOLD_SOFT, width=2)
    d.text((s2x + 52, ps_y + 16), "FASTEST OPTION · 最快方式（一行本地 PowerShell 命令）", font=font_zh_sans(17, bold=True), fill=GOLD)
    d.text((s2x + 52, ps_y + 48), "复制简介中的一行命令自动完成：定位 Steam 库、备份旧文件为 .bak、绝不联网下载。", font=font_zh_sans(18), fill=TEXT_PRIMARY)
    d.text((s2x + 52, ps_y + 82), "Paste the 1-line command from description — auto-finds Steam, backs up .bak, downloads nothing.", font=font_sans(17), fill=TEXT_MUTED)

    # Step 3 (right, narrow)
    s3x, s3w = 1440, 400
    d.rounded_rectangle((s3x, top_y, s3x + s3w, top_y + col_h), radius=20, fill=CARD_BG, outline=CARD_BORDER, width=2)
    draw_pill(d, s3x + 28, top_y + 28, "STEP 3 · 启动", bg=GOLD, fg=BG_TOP, size=18, pad_x=16, pad_y=6, cjk=True)
    d.text((s3x + 28, top_y + 84), "Launch EU4", font=font_serif(32, bold=True), fill=TEXT_PRIMARY)
    d.text((s3x + 28, top_y + 130), "照常启动游戏", font=font_zh_serif(28, bold=True), fill=TEAL)
    step3_notes = [
        ("• 无需将和鸣加入播放集", "No need to add Harmony to playset"),
        ("• 伴生 Mod 照常在合集启用", "Enable Harmony mods normally"),
        ("• 右下角出现角标即已生效：", "Look for bottom-right corner bar:"),
    ]
    ly = top_y + 188
    for zh_n, en_n in step3_notes:
        d.text((s3x + 28, ly), zh_n, font=font_zh_sans(19, bold=True), fill=(220, 230, 240))
        d.text((s3x + 42, ly + 28), en_n, font=font_sans(17), fill=TEXT_MUTED)
        ly += 68

    # Mock bottom-right Harmony corner bar
    cb_y = top_y + 412
    d.rounded_rectangle((s3x + 24, cb_y, s3x + s3w - 24, cb_y + 56), radius=10, fill=(17, 25, 36), outline=GOLD_SOFT, width=2)
    ver_label = f'Harmony v{VERSION} "{CODENAME}"' if CODENAME else f"Harmony v{VERSION}"
    cb_txt = f"{ver_label}  |  Mods  |  Settings"
    cb_size = 18
    cbf = font_sans(cb_size, "semibold")
    cbb = d.textbbox((0, 0), cb_txt, font=cbf)
    while (cbb[2] - cbb[0]) > (s3w - 68) and cb_size > 13:
        cb_size -= 1
        cbf = font_sans(cb_size, "semibold")
        cbb = d.textbbox((0, 0), cb_txt, font=cbf)
    d.text((s3x + (s3w - (cbb[2] - cbb[0])) // 2, cb_y + (56 - (cbb[3] - cbb[1])) // 2 - cbb[1] - 1), cb_txt, font=cbf, fill=TEXT_PRIMARY)

    d.text((s3x + 28, top_y + 506), "Future Updates · 后续自动更新:", font=font_zh_sans(17, bold=True), fill=GOLD)
    d.text((s3x + 28, top_y + 536), "Steam 自动更新和鸣；启动时自动同步", font=font_zh_sans(17), fill=(210, 222, 234))
    d.text((s3x + 28, top_y + 564), "新版 version.dll，无需再次手动复制。", font=font_zh_sans(17), fill=(210, 222, 234))
    for i, line in enumerate(wrap_text(d, "Steam updates Harmony automatically; newer version.dll syncs itself on launch.", font_sans(16), s3w - 56)):
        d.text((s3x + 28, top_y + 598 + i * 22), line, font=font_sans(16), fill=TEXT_MUTED)

    # Bottom bilingual trust banner
    trust_y = 918
    d.rounded_rectangle((80, trust_y, 1840, 1004), radius=16, fill=(20, 34, 48), outline=CARD_BORDER, width=2)
    trust = "MIT 完全开源 Open Source   ·   Steam Windows EU4 1.37.5   ·   单人模式 Single Player   ·   随时卸载 Unsubscribe Anytime"
    tf = font_zh_sans(20, bold=True)
    tb = d.textbbox((0, 0), trust, font=tf)
    d.text(((1920 - (tb[2] - tb[0])) // 2, trust_y + 28), trust, font=tf, fill=TEXT_PRIMARY)

    return save_slide(img, OUT / "05-install-guide.png")


def main() -> None:
    OUT.mkdir(parents=True, exist_ok=True)
    builders = [
        build_thumbnail,
        build_thumbnail_beta,
        build_thumbnail_zh,
        build_banner_zh,
        build_01_cjk_fonts,
        build_02_settings_ui,
        build_03_performance,
        build_04_qol_features,
        build_05_install_guide,
    ]
    for fn in builders:
        path = fn()
        size_kb = path.stat().st_size / 1024.0
        print(f"Built {path.relative_to(ROOT)} ({size_kb:.1f} KB)")


if __name__ == "__main__":
    main()

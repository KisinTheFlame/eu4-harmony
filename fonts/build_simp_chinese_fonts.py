#!/usr/bin/env python3
"""Build the bundled Simplified Chinese body and heading fonts from Noto Serif SC VF.

Takes the SIL OFL 1.1 variable font ``NotoSerifSC-VF.ttf`` and produces two
static TrueType fonts tuned for EU4's DirectWrite grayscale rendering:

- ``simp_chinese_default_body.ttf`` (``HarmonySerifSC-Body``):
  interpolated at ``wght=435`` with anisotropic vertical stroke expansion
  (strengthening thin horizontal stems for 14-16 px screen legibility), strict
  ``1.000 em`` full-height Hanzi boxes, synced left sidebearings, calibrated
  vertical metrics, and clean-room pure Cubic Bezier tabular digits (0-9),
  percent sign (%), and hyphen-minus (-).
- ``simp_chinese_default_heading.ttf`` (``HarmonySerifSC-Heading``):
  interpolated at ``wght=750`` with reinforced horizontal stems, balanced
  ``1.000 em`` full-height Hanzi boxes with clean inter-character breathing
  room, and high-contrast pure Cubic Bezier display digits (0-9), percent
  sign (%), and hyphen-minus (-).

Both output fonts keep the full CJK Unified Ideographs block (U+4E00..U+9FFF)
plus Latin/Greek/Cyrillic, punctuation, and symbols used by EU4 and mods.

Requirements (Python 3.10+):
    pip install fonttools skia-pathops

Usage:
    python fonts/build_simp_chinese_fonts.py
    python fonts/build_simp_chinese_fonts.py --source C:/Windows/Fonts/NotoSerifSC-VF.ttf
"""

from __future__ import annotations

import argparse
from concurrent.futures import ProcessPoolExecutor
from dataclasses import dataclass
import math
import os
from pathlib import Path
import time

from fontTools.pens.cu2quPen import Cu2QuPen
from fontTools.pens.recordingPen import DecomposingRecordingPen, RecordingPen
from fontTools.pens.transformPen import TransformPen
from fontTools.pens.ttGlyphPen import TTGlyphPen
from fontTools.subset import Options, Subsetter
from fontTools.ttLib import TTFont
from fontTools.varLib import instancer
import pathops

SCRIPT_DIR = Path(__file__).resolve().parent
DEFAULT_SOURCES = [
    Path(r"C:\Windows\Fonts\NotoSerifSC-VF.ttf"),
    SCRIPT_DIR / "NotoSerifSC-VF.ttf",
]

COPYRIGHT_TEXT = (
    "Copyright 2017-2023 Adobe (http://www.adobe.com/). "
    "Modified for EU4 Harmony (Harmony Serif SC) under the SIL Open Font License, Version 1.1."
)
LICENSE_TEXT = (
    "This Font Software is licensed under the SIL Open Font License, Version 1.1. "
    "This license is copied in LICENSE-HarmonySerifSC.txt and is also available "
    "with a FAQ at: http://scripts.sil.org/OFL"
)
LICENSE_URL = "http://scripts.sil.org/OFL"
FONT_VERSION = "Version 1.000;eu4-harmony"

# Unicode ranges retained in the bundled fonts: full CJK Unified Ideographs
# basic block plus European scripts, punctuation, and common UI symbols.
KEEP_RANGES: tuple[tuple[int, int], ...] = (
    (0x0020, 0x007E),  # Basic Latin
    (0x00A0, 0x00FF),  # Latin-1 Supplement
    (0x0100, 0x024F),  # Latin Extended-A & B
    (0x0370, 0x03FF),  # Greek and Coptic
    (0x0400, 0x04FF),  # Cyrillic
    (0x2000, 0x206F),  # General Punctuation
    (0x20A0, 0x20CF),  # Currency Symbols
    (0x2100, 0x218F),  # Letterlike Symbols & Number Forms
    (0x2190, 0x21FF),  # Arrows
    (0x2200, 0x22FF),  # Mathematical Operators
    (0x2460, 0x24FF),  # Enclosed Alphanumerics
    (0x2500, 0x25FF),  # Box Drawing & Geometric Shapes
    (0x2600, 0x26FF),  # Miscellaneous Symbols
    (0x3000, 0x30FF),  # CJK Symbols, Punctuation, Hiragana, Katakana
    (0x4E00, 0x9FFF),  # CJK Unified Ideographs (full basic block)
    (0xFE10, 0xFE1F),  # Vertical Forms
    (0xFE30, 0xFE4F),  # CJK Compatibility Forms
    (0xFF00, 0xFFEF),  # Halfwidth and Fullwidth Forms
)

CUSTOM_BEZIER_CPS: frozenset[int] = frozenset(range(0x30, 0x3A)) | {0x25, 0x2D}


@dataclass(frozen=True)
class DigitStyle:
    """Parameters for the clean-room pure Cubic Bezier serif digits (0-9) and numeric signs."""

    stem: float       # Main vertical stroke thickness
    thin: float       # Horizontal hairline thickness
    cap_h: float      # Flat cap height (1, 4, 5, 7)
    overshoot: float  # Optical overshoot for round tops and bottoms
    adv: int          # Tabular advance width (0, 2-9)
    one_adv: int      # Advance width for '1'
    serif_w: float    # Half-width of flat base serif on '1'
    serif_h: float    # Thickness of flat base serif
    bracket: float    # Curved bracket height on serif
    drop_r: float     # Teardrop bulb radius
    minus_adv: int    # Advance width for ASCII '-' (U+002D)
    minus_w: float    # Bar width for ASCII '-' (centered inside minus_adv)
    minus_h: float    # Bar thickness for ASCII '-'
    minus_y: float    # Vertical center for ASCII '-'


@dataclass(frozen=True)
class FontSpec:
    filename: str
    family: str
    wght: float
    dx_cjk: float
    dy_cjk: float
    dx_latin: float
    dy_latin: float
    sx_hanzi: float
    sy_hanzi: float
    digits: DigitStyle
    space_adv: int
    ascent: int = 890
    descent: int = -270


BODY_DIGITS = DigitStyle(
    stem=94.0,
    thin=41.0,
    cap_h=744.0,
    overshoot=11.0,
    adv=606,
    one_adv=538,
    serif_w=174.0,
    serif_h=30.0,
    bracket=34.0,
    drop_r=47.0,
    minus_adv=500,
    minus_w=420.0,
    minus_h=74.0,
    minus_y=372.0,
)

HEADING_DIGITS = DigitStyle(
    stem=146.0,
    thin=46.0,
    cap_h=794.0,
    overshoot=12.0,
    adv=636,
    one_adv=636,
    serif_w=183.2,
    serif_h=36.0,
    bracket=38.0,
    drop_r=65.0,
    minus_adv=510,
    minus_w=430.0,
    minus_h=92.0,
    minus_y=386.0,
)

SPECS: tuple[FontSpec, ...] = (
    FontSpec(
        filename="simp_chinese_default_body.ttf",
        family="HarmonySerifSC-Body",
        wght=435.0,
        dx_cjk=1.5,
        dy_cjk=7.5,
        dx_latin=1.0,
        dy_latin=3.0,
        sx_hanzi=1.03,
        sy_hanzi=1.04,
        digits=BODY_DIGITS,
        space_adv=333,
    ),
    FontSpec(
        filename="simp_chinese_default_heading.ttf",
        family="HarmonySerifSC-Heading",
        wght=750.0,
        dx_cjk=2.5,
        dy_cjk=8.0,
        dx_latin=2.0,
        dy_latin=4.0,
        sx_hanzi=0.99,
        sy_hanzi=1.00,
        digits=HEADING_DIGITS,
        space_adv=500,
        ascent=905,
        descent=-295,
    ),
)


# ── Pure Cubic Bezier serif digit generator (0-9) ────────────────────────────


class Contour:
    """Declarative G1-smooth Cubic Bezier contour builder.

    Each node specifies a position ``(x, y)`` plus optional incoming/outgoing
    control-handle offsets. ``smooth(...)`` enforces strictly collinear handles
    so curves cannot develop kinks or polygon facets.
    """

    def __init__(self) -> None:
        self.nodes: list[
            tuple[
                tuple[float, float],
                tuple[float, float] | None,
                tuple[float, float] | None,
            ]
        ] = []

    def smooth(self, x: float, y: float, angle_deg: float, h_in: float, h_out: float) -> Contour:
        a = math.radians(angle_deg)
        ca, sa = math.cos(a), math.sin(a)
        in_v = (-ca * h_in, -sa * h_in) if h_in > 0 else None
        out_v = (ca * h_out, sa * h_out) if h_out > 0 else None
        self.nodes.append(((x, y), in_v, out_v))
        return self

    def corner(
        self,
        x: float,
        y: float,
        in_deg: float | None = None,
        h_in: float = 0.0,
        out_deg: float | None = None,
        h_out: float = 0.0,
    ) -> Contour:
        in_v = None
        if in_deg is not None and h_in > 0:
            a = math.radians(in_deg)
            in_v = (-math.cos(a) * h_in, -math.sin(a) * h_in)
        out_v = None
        if out_deg is not None and h_out > 0:
            a = math.radians(out_deg)
            out_v = (math.cos(a) * h_out, math.sin(a) * h_out)
        self.nodes.append(((x, y), in_v, out_v))
        return self

    def line(self, x: float, y: float) -> Contour:
        self.nodes.append(((x, y), None, None))
        return self

    def draw(self, pen) -> None:
        n = len(self.nodes)
        if n < 2:
            return
        pen.moveTo(self.nodes[0][0])
        for i in range(n):
            p0, _, out0 = self.nodes[i]
            p1, in1, _ = self.nodes[(i + 1) % n]
            if out0 is None and in1 is None:
                pen.lineTo(p1)
            else:
                c1 = (
                    (p0[0] + out0[0], p0[1] + out0[1])
                    if out0 is not None
                    else (
                        p0[0] + (p1[0] - p0[0]) / 3.0,
                        p0[1] + (p1[1] - p0[1]) / 3.0,
                    )
                )
                c2 = (
                    (p1[0] + in1[0], p1[1] + in1[1])
                    if in1 is not None
                    else (
                        p1[0] + (p0[0] - p1[0]) / 3.0,
                        p1[1] + (p0[1] - p1[1]) / 3.0,
                    )
                )
                pen.curveTo(c1, c2, p1)
        pen.closePath()


def _oval_contour(cx: float, cy: float, rx: float, ry: float, k: float = 0.585, cw: bool = True) -> Contour:
    c = Contour()
    hx, hy = rx * k, ry * k
    if cw:
        c.smooth(cx, cy + ry, 0.0, hx, hx)
        c.smooth(cx + rx, cy, -90.0, hy, hy)
        c.smooth(cx, cy - ry, 180.0, hx, hx)
        c.smooth(cx - rx, cy, 90.0, hy, hy)
    else:
        c.smooth(cx, cy + ry, 180.0, hx, hx)
        c.smooth(cx - rx, cy, -90.0, hy, hy)
        c.smooth(cx, cy - ry, 0.0, hx, hx)
        c.smooth(cx + rx, cy, 90.0, hy, hy)
    return c


def _asym_oval_contour(
    x_l: float,
    x_r: float,
    y_b: float,
    y_t: float,
    x_top: float | None = None,
    x_bot: float | None = None,
    y_left: float | None = None,
    y_right: float | None = None,
    k: float = 0.575,
    cw: bool = False,
) -> Contour:
    xm = (x_l + x_r) * 0.5
    ym = (y_b + y_t) * 0.5
    xt = xm if x_top is None else x_top
    xb = xm if x_bot is None else x_bot
    yl = ym if y_left is None else y_left
    yr = ym if y_right is None else y_right
    c = Contour()
    if cw:
        c.smooth(xt, y_t, 0.0, (xt - x_l) * k, (x_r - xt) * k)
        c.smooth(x_r, yr, -90.0, (y_t - yr) * k, (yr - y_b) * k)
        c.smooth(xb, y_b, 180.0, (x_r - xb) * k, (xb - x_l) * k)
        c.smooth(x_l, yl, 90.0, (yl - y_b) * k, (y_t - yl) * k)
    else:
        c.smooth(xt, y_t, 180.0, (x_r - xt) * k, (xt - x_l) * k)
        c.smooth(x_l, yl, -90.0, (y_t - yl) * k, (yl - y_b) * k)
        c.smooth(xb, y_b, 0.0, (xb - x_l) * k, (x_r - xb) * k)
        c.smooth(x_r, yr, 90.0, (yr - y_b) * k, (y_t - yr) * k)
    return c


def _sample_recorded_area(rec: RecordingPen) -> float:
    pts: list[tuple[float, float]] = []
    cur = (0.0, 0.0)
    for op, args in rec.value:
        if op in ("moveTo", "lineTo"):
            cur = args[0]
            pts.append(cur)
        elif op == "curveTo":
            p0 = cur
            p1, p2, p3 = args
            for i in range(1, 9):
                t = i / 8.0
                mt = 1.0 - t
                x = mt**3 * p0[0] + 3 * mt**2 * t * p1[0] + 3 * mt * t**2 * p2[0] + t**3 * p3[0]
                y = mt**3 * p0[1] + 3 * mt**2 * t * p1[1] + 3 * mt * t**2 * p2[1] + t**3 * p3[1]
                pts.append((x, y))
            cur = p3
    if len(pts) < 3:
        return 0.0
    area = 0.0
    n = len(pts)
    for i in range(n):
        x1, y1 = pts[i]
        x2, y2 = pts[(i + 1) % n]
        area += x1 * y2 - x2 * y1
    return area * 0.5


def _contours_to_tt_glyph(contours: list[tuple[Contour, bool]]):
    tt_pen = TTGlyphPen(None)
    for contour, is_outer in contours:
        rec = RecordingPen()
        contour.draw(rec)
        area = _sample_recorded_area(rec)
        is_cw = area < 0.0
        rec.replay(Cu2QuPen(tt_pen, max_err=0.5, reverse_direction=(is_cw != is_outer)))
    g = tt_pen.glyph()
    g.recalcBounds(None)
    return g


def _flip_180_contours(
    contours: list[tuple[Contour, bool]], cx: float, cy: float
) -> list[tuple[Contour, bool]]:
    out: list[tuple[Contour, bool]] = []
    for c, is_outer in contours:
        nc = Contour()
        for (x, y), iv, ov in c.nodes:
            nx, ny = 2 * cx - x, 2 * cy - y
            niv = (-iv[0], -iv[1]) if iv is not None else None
            nov = (-ov[0], -ov[1]) if ov is not None else None
            nc.nodes.append(((nx, ny), niv, nov))
        out.append((nc, is_outer))
    return out


def _make_serif_digits(s: DigitStyle) -> dict[str, tuple[list[tuple[Contour, bool]], int]]:
    """Build native Cubic Bezier serif digits (0-9) matching our target contrast and proportions."""
    H = s.cap_h
    os_ = s.overshoot
    st = s.stem
    th = s.thin
    hw = st * 0.5
    cx = s.adv * 0.5
    y_top = H + os_
    y_bot = -os_
    is_head = st >= 115.0
    digits: dict[str, tuple[list[tuple[Contour, bool]], int]] = {}

    # 0: Pure 4-segment transitional superellipse (outer CW + inner CCW).
    rx0 = (H + 2 * os_) * (0.340 if is_head else 0.348)
    ry0 = (H + 2 * os_) * 0.498
    digits["0"] = (
        [
            (_oval_contour(cx, H * 0.5, rx0, ry0, k=0.590, cw=True), True),
            (_oval_contour(cx, H * 0.5, rx0 - st * 1.02, ry0 - th * 1.04, k=0.565, cw=False), False),
        ],
        s.adv,
    )

    # 1: Upright stem, compact slanted top-left ear, and bracketed flat base serif.
    cx1 = s.one_adv * 0.5 + st * (0.17 if is_head else 0.14)
    sw_l = s.serif_w * 1.02
    sw_r = s.serif_w * 0.94
    sh = s.serif_h
    br = s.bracket
    ear_len = s.serif_w * 0.56
    y_ear = H - (42.0 if is_head else 38.0)
    c1 = Contour()
    c1.line(cx1 + hw, H)
    c1.corner(cx1 + hw, sh + br, out_deg=-90.0, h_out=br * 0.72)
    c1.corner(cx1 + sw_r, sh, in_deg=0.0, h_in=(sw_r - hw) * 0.68)
    c1.line(cx1 + sw_r, 0)
    c1.line(cx1 - sw_l, 0)
    c1.corner(cx1 - sw_l, sh, out_deg=0.0, h_out=(sw_l - hw) * 0.68)
    c1.corner(cx1 - hw, sh + br, in_deg=90.0, h_in=br * 0.72)
    c1.corner(cx1 - hw, y_ear - th * 0.88, out_deg=176.0, h_out=ear_len * 0.42)
    c1.corner(cx1 - hw - ear_len, y_ear - th * 0.82, in_deg=182.0, h_in=ear_len * 0.35)
    c1.corner(cx1 - hw - ear_len, y_ear, out_deg=20.0, h_out=ear_len * 0.48)
    c1.corner(cx1 - hw * 0.15, H, in_deg=14.0, h_in=ear_len * 0.40)
    digits["1"] = ([(c1, True)], s.one_adv)

    # 2: Smooth crown, single-cubic C-infinity S-sweep, monotone flared right beak, weight-authentic teardrop.
    w2 = H * (0.648 if is_head else 0.652)
    l2, r2 = cx - w2 * 0.5, cx + w2 * 0.5
    base_h = st * (0.94 if is_head else 0.90)
    r_d2 = s.drop_r * (1.02 if is_head else 0.96)
    c2 = Contour()
    x_top2 = cx - w2 * 0.005
    x_cr = r2 - w2 * 0.025
    y_cr = H * 0.735
    c2.smooth(x_top2, y_top, 0.0, (x_top2 - (l2 + w2 * 0.025)) * 0.62, (x_cr - x_top2) * 0.62)
    c2.smooth(x_cr, y_cr, -90.0, (y_top - y_cr) * 0.58, H * (0.28 if is_head else 0.26))
    c2.corner(l2 + st * 0.98, base_h, in_deg=(-102.0 if is_head else -96.0), h_in=H * (0.26 if is_head else 0.30))
    beak_y = H * 0.255
    beak_dy = max(20.0, beak_y - base_h)
    c2.corner(r2 - w2 * 0.26, base_h, out_deg=0.0, h_out=w2 * 0.14)
    c2.corner(r2 - w2 * (0.055 if is_head else 0.032), beak_y, in_deg=74.0, h_in=beak_dy * 0.72)
    c2.line(r2 + w2 * 0.025, beak_y - H * 0.012)
    c2.line(r2 - w2 * 0.012, 0)
    c2.corner(l2, 0, out_deg=(81.0 if is_head else 84.0), h_out=H * (0.34 if is_head else 0.40))
    x_cr_in = x_cr - st * 1.04
    c2.smooth(x_cr_in, y_cr + H * 0.005, 90.0, H * (0.25 if is_head else 0.22), (y_top - th - y_cr) * 0.58)
    xl2 = l2 + w2 * (0.032 if is_head else 0.025)
    yd2 = H * (0.712 if is_head else 0.720)
    if is_head:
        c2.smooth(x_top2 - w2 * 0.015, y_top - th, 180.0, (x_cr_in - x_top2) * 0.56, (x_top2 - (xl2 + r_d2 * 1.96)) * 0.62)
        c2.smooth(xl2 + r_d2 * 1.98, yd2 + r_d2 * 0.04, -90.0, (y_top - th - yd2) * 0.54, r_d2 * 0.58)
        c2.smooth(xl2 + r_d2 * 0.98, yd2 - r_d2 * 1.02, 180.0, r_d2 * 0.56, r_d2 * 0.56)
        c2.smooth(xl2, yd2, 90.0, r_d2 * 0.58, (y_top - yd2) * 0.62)
    else:
        neck_x = xl2 + r_d2 * 1.32
        neck_y = yd2 + r_d2 * 0.86
        c2.smooth(x_top2 - w2 * 0.015, y_top - th, 180.0, (x_cr_in - x_top2) * 0.56, (x_top2 - neck_x) * 0.56)
        c2.corner(neck_x, neck_y, in_deg=-112.0, h_in=r_d2 * 0.56, out_deg=-34.0, h_out=r_d2 * 0.44)
        c2.smooth(xl2 + r_d2 * 2.04, yd2 - r_d2 * 0.06, -90.0, r_d2 * 0.52, r_d2 * 0.56)
        c2.smooth(xl2 + r_d2 * 1.00, yd2 - r_d2 * 1.04, 180.0, r_d2 * 0.56, r_d2 * 0.56)
        c2.smooth(xl2, yd2, 90.0, r_d2 * 0.58, (y_top - yd2) * 0.62)
    digits["2"] = ([(c2, True)], s.adv)

    # 3: Broad smooth upper and lower bowls, crisp waist, and weight-authentic teardrops.
    w3 = H * (0.652 if is_head else 0.658)
    l3, r3 = cx - w3 * 0.5, cx + w3 * 0.5
    r3_t = r3 - w3 * 0.042
    r3_b = r3
    y_w = H * 0.538
    x_w_in = cx - w3 * 0.160
    x_w_out = cx + w3 * 0.145
    r_dt = s.drop_r * (0.94 if is_head else 0.90)
    r_db = s.drop_r * (1.02 if is_head else 1.00)
    c3 = Contour()
    xt3 = cx - w3 * 0.012
    y_ur = H * 0.778
    y_lr = H * 0.272
    c3.smooth(xt3, y_top, 0.0, (xt3 - (l3 + w3 * 0.045)) * 0.64, (r3_t - xt3) * 0.64)
    c3.smooth(r3_t, y_ur, -90.0, (y_top - y_ur) * 0.56, (y_ur - y_w) * 0.58)
    c3.corner(x_w_out, y_w + H * 0.015, in_deg=-156.0, h_in=(r3_t - x_w_out) * 0.60, out_deg=-15.0, h_out=(r3_b - x_w_out) * 0.66)
    c3.smooth(r3_b, y_lr, -90.0, (y_w - y_lr) * 0.56, (y_lr - y_bot) * 0.56)
    xb3 = cx - w3 * 0.008
    c3.smooth(xb3, y_bot, 180.0, (r3_b - xb3) * 0.64, (xb3 - (l3 + w3 * 0.015)) * 0.64)
    xl3_b = l3 + w3 * 0.012
    yd3_b = H * (0.244 if is_head else 0.238)
    x_lr_in = r3_b - st * 1.08
    if is_head:
        c3.smooth(xl3_b, yd3_b, 90.0, (yd3_b - y_bot) * 0.60, r_db * 0.56)
        c3.smooth(xl3_b + r_db * 0.98, yd3_b + r_db * 1.00, 0.0, r_db * 0.56, r_db * 0.56)
        c3.smooth(xl3_b + r_db * 1.98, yd3_b - r_db * 0.04, -90.0, r_db * 0.56, (yd3_b - (y_bot + th)) * 0.54)
        c3.smooth(xb3 + w3 * 0.01, y_bot + th * 1.04, 0.0, (xb3 - (xl3_b + r_db * 1.94)) * 0.62, (x_lr_in - xb3) * 0.62)
    else:
        neck3b_x = xl3_b + r_db * 1.32
        neck3b_y = yd3_b - r_db * 0.84
        c3.smooth(xl3_b, yd3_b, 90.0, (yd3_b - y_bot) * 0.60, r_db * 0.56)
        c3.smooth(xl3_b + r_db * 1.00, yd3_b + r_db * 1.04, 0.0, r_db * 0.56, r_db * 0.56)
        c3.smooth(xl3_b + r_db * 2.04, yd3_b + r_db * 0.06, -90.0, r_db * 0.56, r_db * 0.50)
        c3.corner(neck3b_x, neck3b_y, in_deg=-146.0, h_in=r_db * 0.42, out_deg=-66.0, h_out=r_db * 0.54)
        c3.smooth(xb3 + w3 * 0.01, y_bot + th * 1.04, 0.0, (xb3 - neck3b_x) * 0.56, (x_lr_in - xb3) * 0.62)
    c3.smooth(x_lr_in, y_lr + H * 0.006, 90.0, (y_lr - y_bot - th) * 0.54, (y_w - th * 0.48 - y_lr) * 0.56)
    c3.corner(x_w_in, y_w - th * 0.50, in_deg=180.0, h_in=(x_lr_in - x_w_in) * 0.64)
    c3.corner(x_w_in, y_w + th * 0.50, out_deg=0.0, h_out=(r3_t - st * 0.98 - x_w_in) * 0.64)
    x_ur_in = r3_t - st * 0.98
    c3.smooth(x_ur_in, y_ur - H * 0.005, 90.0, (y_ur - y_w - th * 0.50) * 0.56, (y_top - th - y_ur) * 0.54)
    xl3_t = l3 + w3 * 0.050
    yd3_t = H * (0.768 if is_head else 0.780)
    if is_head:
        c3.smooth(xt3 - w3 * 0.01, y_top - th * 1.02, 180.0, (x_ur_in - xt3) * 0.58, (xt3 - (xl3_t + r_dt * 1.94)) * 0.62)
        c3.smooth(xl3_t + r_dt * 1.96, yd3_t + r_dt * 0.04, -90.0, (y_top - th - yd3_t) * 0.54, r_dt * 0.56)
        c3.smooth(xl3_t + r_dt * 0.96, yd3_t - r_dt * 1.00, 180.0, r_dt * 0.56, r_dt * 0.56)
        c3.smooth(xl3_t, yd3_t, 90.0, r_dt * 0.56, (y_top - yd3_t) * 0.60)
    else:
        neck3t_x = xl3_t + r_dt * 1.32
        neck3t_y = yd3_t + r_dt * 0.84
        c3.smooth(xt3 - w3 * 0.01, y_top - th * 1.02, 180.0, (x_ur_in - xt3) * 0.58, (xt3 - neck3t_x) * 0.56)
        c3.corner(neck3t_x, neck3t_y, in_deg=-112.0, h_in=r_dt * 0.54, out_deg=-34.0, h_out=r_dt * 0.42)
        c3.smooth(xl3_t + r_dt * 2.02, yd3_t - r_dt * 0.06, -90.0, r_dt * 0.50, r_dt * 0.56)
        c3.smooth(xl3_t + r_dt * 0.98, yd3_t - r_dt * 1.02, 180.0, r_dt * 0.56, r_dt * 0.56)
        c3.smooth(xl3_t, yd3_t, 90.0, r_dt * 0.56, (y_top - yd3_t) * 0.60)
    digits["3"] = ([(c3, True)], s.adv)

    # 4: Thin diagonal, sturdy upright stem, clean triangular counter, and bracketed base serif.
    w4 = H * (0.708 if is_head else 0.718)
    l4, r4 = cx - w4 * 0.5, cx + w4 * 0.5
    x4 = cx + w4 * (0.206 if is_head else 0.232)
    y4 = H * 0.266
    h4_top = H * 0.992
    bar_h = th * 1.05
    sw4 = s.serif_w * 0.76
    br4 = s.bracket * 0.86
    c4_out = Contour()
    c4_out.line(x4 + hw, h4_top)
    c4_out.line(x4 + hw, y4 + bar_h)
    c4_out.line(r4, y4 + bar_h)
    c4_out.line(r4, y4)
    c4_out.line(x4 + hw, y4)
    c4_out.corner(x4 + hw, sh + br4, out_deg=-90.0, h_out=br4 * 0.72)
    c4_out.corner(x4 + sw4, sh, in_deg=0.0, h_in=(sw4 - hw) * 0.68)
    c4_out.line(x4 + sw4, 0)
    c4_out.line(x4 - sw4, 0)
    c4_out.corner(x4 - sw4, sh, out_deg=0.0, h_out=(sw4 - hw) * 0.68)
    c4_out.corner(x4 - hw, sh + br4, in_deg=90.0, h_in=br4 * 0.72)
    c4_out.line(x4 - hw, y4)
    c4_out.line(l4, y4)
    c4_out.line(l4, y4 + bar_h * 0.90)
    c4_out.line(x4 - hw + 14, h4_top)
    dx_d = (x4 - hw + 14) - l4
    dy_d = h4_top - (y4 + bar_h * 0.90)
    L_d = math.hypot(dx_d, dy_d)
    diag_w = th * 1.15
    nx_in, ny_in = dy_d / L_d, -dx_d / L_d
    px0, py0 = l4 + nx_in * diag_w, y4 + bar_h * 0.90 + ny_in * diag_w
    slope = dy_d / dx_d
    y_bot_in = y4 + bar_h
    x_left_in = px0 + (y_bot_in - py0) / slope
    x_right_in = x4 - hw
    y_top_in = py0 + slope * (x_right_in - px0)
    c4_in = Contour()
    c4_in.line(x_left_in, y_bot_in)
    c4_in.line(x_right_in, y_bot_in)
    c4_in.line(x_right_in, y_top_in)
    digits["4"] = ([(c4_out, True), (c4_in, False)], s.adv)

    # 5: Bold top bar, slender left neck, proud lower bowl, and weight-authentic lower-left teardrop.
    w5 = H * 0.650
    l5, r5 = cx - w5 * 0.5, cx + w5 * 0.5
    top5_h = st * (0.98 if is_head else 0.96)
    neck5_w = th * 1.16
    x5_tl = l5 + w5 * 0.135
    x5_tr = r5 - w5 * 0.055
    x5_ml = l5 + w5 * 0.058
    y5_m = H * (0.440 if is_head else 0.456)
    y5_btop = H * (0.612 if is_head else 0.634)
    y5_br = H * (0.296 if is_head else 0.305)
    c5 = Contour()
    c5.line(x5_tl, H)
    c5.line(x5_tr, H)
    c5.line(x5_tr - w5 * 0.032, H - top5_h)
    c5.line(x5_tl + neck5_w * 0.90, H - top5_h)
    c5.corner(x5_ml + neck5_w, y5_m + H * 0.068, out_deg=44.0, h_out=w5 * 0.15)
    xb5 = cx + w5 * 0.015
    c5.smooth(xb5, y5_btop, 0.0, (xb5 - (x5_ml + neck5_w)) * 0.58, (r5 - xb5) * 0.62)
    c5.smooth(r5, y5_br, -90.0, (y5_btop - y5_br) * 0.60, (y5_br - y_bot) * 0.60)
    c5.smooth(cx - w5 * 0.012, y_bot, 180.0, (r5 - cx) * 0.62, (cx - (l5 + w5 * 0.015)) * 0.62)
    r_d5 = s.drop_r * (1.02 if is_head else 1.00)
    xl5_b = l5 + w5 * 0.012
    yd5_b = H * (0.244 if is_head else 0.238)
    x5_in_r = r5 - st * 1.08
    if is_head:
        c5.smooth(xl5_b, yd5_b, 90.0, (yd5_b - y_bot) * 0.62, r_d5 * 0.56)
        c5.smooth(xl5_b + r_d5 * 0.98, yd5_b + r_d5 * 1.00, 0.0, r_d5 * 0.56, r_d5 * 0.56)
        c5.smooth(xl5_b + r_d5 * 1.98, yd5_b - r_d5 * 0.04, -90.0, r_d5 * 0.56, (yd5_b - (y_bot + th)) * 0.54)
        c5.smooth(cx, y_bot + th * 1.06, 0.0, (cx - (xl5_b + r_d5 * 1.94)) * 0.62, (x5_in_r - cx) * 0.58)
    else:
        neck5_x = xl5_b + r_d5 * 1.32
        neck5_y = yd5_b - r_d5 * 0.84
        c5.smooth(xl5_b, yd5_b, 90.0, (yd5_b - y_bot) * 0.62, r_d5 * 0.56)
        c5.smooth(xl5_b + r_d5 * 1.00, yd5_b + r_d5 * 1.04, 0.0, r_d5 * 0.56, r_d5 * 0.56)
        c5.smooth(xl5_b + r_d5 * 2.04, yd5_b + r_d5 * 0.06, -90.0, r_d5 * 0.56, r_d5 * 0.50)
        c5.corner(neck5_x, neck5_y, in_deg=-146.0, h_in=r_d5 * 0.42, out_deg=-66.0, h_out=r_d5 * 0.54)
        c5.smooth(cx, y_bot + th * 1.06, 0.0, (cx - neck5_x) * 0.56, (x5_in_r - cx) * 0.58)
    c5.smooth(x5_in_r, y5_br + H * 0.005, 90.0, (y5_br - y_bot - th) * 0.56, (y5_btop - th - y5_br) * 0.56)
    c5.smooth(xb5 - w5 * 0.015, y5_btop - th * 1.12, 180.0, (x5_in_r - xb5) * 0.56, (xb5 - x5_ml) * 0.58)
    c5.corner(x5_ml, y5_m, in_deg=-148.0, h_in=w5 * 0.14)
    digits["5"] = ([(c5, True)], s.adv)

    # 6: Continuous sweeping left spine, open upper-right teardrop, and full round oval counter.
    w6 = H * 0.662
    l6, r6 = cx - w6 * 0.5, cx + w6 * 0.5
    r_d6 = s.drop_r * (0.98 if is_head else 0.96)
    y6_btop = H * 0.636
    y6_br = H * 0.308
    y6_left = H * 0.448
    xt6 = cx + w6 * 0.085
    xb6 = cx + w6 * 0.015
    xr6_d = r6 - w6 * 0.042
    yd6 = H * (0.794 if is_head else 0.806)
    c6_out = Contour()
    c6_out.smooth(xt6, y_top, 0.0, (xt6 - l6) * 0.63, (xr6_d - xt6) * 0.63)
    if is_head:
        c6_out.smooth(xr6_d, yd6, -90.0, (y_top - yd6) * 0.60, r_d6 * 0.56)
        c6_out.smooth(xr6_d - r_d6 * 0.98, yd6 - r_d6 * 1.00, 180.0, r_d6 * 0.56, r_d6 * 0.56)
        c6_out.smooth(xr6_d - r_d6 * 1.98, yd6 + r_d6 * 0.04, 90.0, r_d6 * 0.56, (y_top - th - yd6) * 0.54)
        c6_out.smooth(xt6 - w6 * 0.02, y_top - th * 1.02, 180.0, (xr6_d - r_d6 * 1.94 - (xt6 - w6 * 0.02)) * 0.62, (xt6 - (l6 + st * 1.04)) * 0.60)
    else:
        neck6_x = xr6_d - r_d6 * 1.32
        neck6_y = yd6 + r_d6 * 0.84
        c6_out.smooth(xr6_d, yd6, -90.0, (y_top - yd6) * 0.60, r_d6 * 0.56)
        c6_out.smooth(xr6_d - r_d6 * 1.00, yd6 - r_d6 * 1.02, 180.0, r_d6 * 0.56, r_d6 * 0.56)
        c6_out.smooth(xr6_d - r_d6 * 2.02, yd6 - r_d6 * 0.04, 90.0, r_d6 * 0.56, r_d6 * 0.50)
        c6_out.corner(neck6_x, neck6_y, in_deg=34.0, h_in=r_d6 * 0.42, out_deg=112.0, h_out=r_d6 * 0.54)
        c6_out.smooth(xt6 - w6 * 0.02, y_top - th * 1.02, 180.0, (neck6_x - (xt6 - w6 * 0.02)) * 0.56, (xt6 - (l6 + st * 1.04)) * 0.60)
    x6_junc = l6 + st * 1.04
    y6_junc = H * 0.518
    c6_out.corner(x6_junc, y6_junc, in_deg=-94.0, h_in=(y_top - th - y6_junc) * 0.56, out_deg=46.0, h_out=w6 * 0.14)
    c6_out.smooth(xb6 + w6 * 0.03, y6_btop, 0.0, (xb6 + w6 * 0.03 - x6_junc) * 0.56, (r6 - (xb6 + w6 * 0.03)) * 0.62)
    c6_out.smooth(r6, y6_br, -90.0, (y6_btop - y6_br) * 0.60, (y6_br - y_bot) * 0.60)
    c6_out.smooth(xb6, y_bot, 180.0, (r6 - xb6) * 0.62, (xb6 - l6) * 0.62)
    c6_out.smooth(l6, y6_left, 90.0, (y6_left - y_bot) * 0.62, (y_top - y6_left) * 0.63)

    c6_in = _asym_oval_contour(
        x_l=l6 + st * 1.06,
        x_r=r6 - st * 1.06,
        y_b=y_bot + th * 1.08,
        y_t=y6_btop - th * 1.08,
        x_top=xb6 + w6 * 0.015,
        x_bot=xb6 + w6 * 0.005,
        y_left=y6_br + H * 0.015,
        y_right=y6_br,
        k=0.575,
        cw=False,
    )
    digits["6"] = ([(c6_out, True), (c6_in, False)], s.adv)

    # 7: Bold flat top bar, concave hanging left beak, gentle S-leg, and rounded teardrop foot.
    w7 = H * 0.654
    l7, r7 = cx - w7 * 0.5, cx + w7 * 0.5
    top7_h = st * (0.94 if is_head else 0.92)
    r_f7 = st * 0.50
    fx7 = cx - w7 * (0.070 if is_head else 0.088)
    c7 = Contour()
    c7.line(l7 + w7 * 0.068, H)
    c7.line(r7, H)
    c7.corner(r7, H - top7_h * 0.85, out_deg=-112.0, h_out=H * 0.25)
    c7.smooth(fx7 + r_f7, r_f7, -90.0, H * 0.26, r_f7 * 0.56)
    c7.smooth(fx7, 0.0, 180.0, r_f7 * 0.56, r_f7 * 0.56)
    c7.smooth(fx7 - r_f7, r_f7, 90.0, r_f7 * 0.56, H * 0.24)
    c7.corner(r7 - st * 0.78, H - top7_h, in_deg=58.0, h_in=H * 0.24)
    c7.corner(l7 + w7 * 0.20, H - top7_h, out_deg=180.0, h_out=w7 * 0.11)
    c7.corner(l7 + w7 * 0.068, H * 0.680, in_deg=-102.0, h_in=H * 0.13)
    c7.line(l7, H * 0.686)
    digits["7"] = ([(c7, True)], s.adv)

    # 8: Continuous outer figure-8 with opposing waterdrop counters that create a crisp
    # diagonal waist crossing while keeping both counters centered on the vertical axis.
    w8 = H * 0.672
    rx8_t = w8 * 0.452
    rx8_b = w8 * 0.500
    y_w8 = H * 0.518
    y8_t = H * 0.772
    y8_b = H * 0.254
    x_w8_r = cx + w8 * (0.215 if is_head else 0.195)
    x_w8_l = cx - w8 * (0.222 if is_head else 0.202)
    c8_out = Contour()
    c8_out.smooth(cx, y_top, 0.0, rx8_t * 0.60, rx8_t * 0.60)
    c8_out.smooth(cx + rx8_t, y8_t, -90.0, (y_top - y8_t) * 0.58, (y8_t - y_w8) * 0.62)
    c8_out.corner(x_w8_r, y_w8 + H * 0.010, in_deg=-148.0, h_in=(cx + rx8_t - x_w8_r) * 0.56, out_deg=-26.0, h_out=(cx + rx8_b - x_w8_r) * 0.62)
    c8_out.smooth(cx + rx8_b, y8_b, -90.0, (y_w8 - y8_b) * 0.58, (y8_b - y_bot) * 0.58)
    c8_out.smooth(cx, y_bot, 180.0, rx8_b * 0.60, rx8_b * 0.60)
    c8_out.smooth(cx - rx8_b, y8_b, 90.0, (y8_b - y_bot) * 0.58, (y_w8 - y8_b) * 0.60)
    c8_out.corner(x_w8_l, y_w8 - H * 0.010, in_deg=32.0, h_in=(x_w8_l - (cx - rx8_b)) * 0.58, out_deg=152.0, h_out=(x_w8_l - (cx - rx8_t)) * 0.58)
    c8_out.smooth(cx - rx8_t, y8_t, 90.0, (y8_t - y_w8) * 0.58, (y_top - y8_t) * 0.58)

    xl_t = cx - rx8_t + st * (0.84 if is_head else 0.88)
    xr_t = cx + rx8_t - st * (0.76 if is_head else 0.74)
    cx_t_dom = (xl_t + xr_t) * 0.5
    rx_t_in = (xr_t - xl_t) * 0.5
    yt_t = y_top - th * 1.02
    yt_b = y_w8 + H * (0.068 if is_head else 0.056)
    y_t_side = yt_b + (yt_t - yt_b) * 0.58
    xb_t = cx + w8 * (0.068 if is_head else 0.038)
    c8_in_top = Contour()
    c8_in_top.smooth(cx_t_dom, yt_t, 180.0, rx_t_in * 0.58, rx_t_in * 0.58)
    c8_in_top.smooth(xl_t, y_t_side, -90.0, (yt_t - y_t_side) * 0.56, (y_t_side - yt_b) * 0.44)
    c8_in_top.corner(
        xb_t,
        yt_b,
        in_deg=-26.0,
        h_in=(xb_t - xl_t) * 0.50,
        out_deg=34.0,
        h_out=(xr_t - xb_t) * 0.46,
    )
    c8_in_top.smooth(xr_t, y_t_side - H * 0.010, 90.0, (y_t_side - yt_b) * 0.44, (yt_t - y_t_side) * 0.56)

    xl_b = cx - rx8_b + st * (0.74 if is_head else 0.72)
    xr_b = cx + rx8_b - st * (0.90 if is_head else 0.88)
    cx_b_dom = (xl_b + xr_b) * 0.5
    rx_b_in = (xr_b - xl_b) * 0.5
    yb_b = y_bot + th * 1.04
    yb_t = y_w8 - H * (0.072 if is_head else 0.054)
    y_b_side = yb_b + (yb_t - yb_b) * 0.44
    xt_b = cx - w8 * (0.088 if is_head else 0.060)
    c8_in_bot = Contour()
    c8_in_bot.corner(
        xt_b,
        yb_t,
        in_deg=154.0,
        h_in=(xr_b - xt_b) * 0.50,
        out_deg=-146.0,
        h_out=(xt_b - xl_b) * 0.46,
    )
    c8_in_bot.smooth(xl_b, y_b_side + H * 0.010, -90.0, (yb_t - y_b_side) * 0.44, (y_b_side - yb_b) * 0.56)
    c8_in_bot.smooth(cx_b_dom, yb_b, 0.0, rx_b_in * 0.58, rx_b_in * 0.58)
    c8_in_bot.smooth(xr_b, y_b_side, 90.0, (y_b_side - yb_b) * 0.56, (yb_t - y_b_side) * 0.44)

    digits["8"] = ([(c8_out, True), (c8_in_top, False), (c8_in_bot, False)], s.adv)

    # 9: Exact 180-degree optical twin of '6'.
    digits["9"] = (_flip_180_contours(digits["6"][0], cx, H * 0.5), s.adv)

    # %: Compact high-contrast transitional percent sign matching 0-9.
    pct_adv = 859 if is_head else 817
    pct_cx = pct_adv * 0.5
    pct_w = H * (1.000 if is_head else 1.016)
    pl, pr = pct_cx - pct_w * 0.5, pct_cx + pct_w * 0.5
    pct_top = y_top - (6.0 if is_head else 4.0)
    pct_bot = y_bot + (6.0 if is_head else 4.0)
    pct_h = pct_top - pct_bot
    p_rx = pct_w * (0.242 if is_head else 0.238)
    p_ry = pct_h * 0.268
    p_st = st * (0.84 if is_head else 0.80)
    p_th = th * (0.76 if is_head else 0.72)
    tl_cx, tl_cy = pl + p_rx, pct_top - p_ry
    br_cx, br_cy = pr - p_rx, pct_bot + p_ry
    tl_out = _oval_contour(tl_cx, tl_cy, p_rx, p_ry, k=0.585, cw=True)
    tl_in = _oval_contour(tl_cx, tl_cy, max(24.0, p_rx - p_st), max(36.0, p_ry - p_th), k=0.560, cw=False)
    br_out = _oval_contour(br_cx, br_cy, p_rx, p_ry, k=0.585, cw=True)
    br_in = _oval_contour(br_cx, br_cy, max(24.0, p_rx - p_st), max(36.0, p_ry - p_th), k=0.560, cw=False)
    sx_off = 10.0 if is_head else 2.0
    sx0, sy0 = pct_cx - pct_w * 0.358 + sx_off, pct_bot + pct_h * 0.012
    sx1, sy1 = pct_cx + pct_w * 0.356 + sx_off, pct_top - pct_h * 0.012
    sdx, sdy = sx1 - sx0, sy1 - sy0
    sL = math.hypot(sdx, sdy)
    slash_w = th * (1.06 if is_head else 1.04)
    snx, sny = (-sdy / sL) * (slash_w * 0.5), (sdx / sL) * (slash_w * 0.5)
    slash = Contour()
    slash.line(sx0 - snx, sy0 - sny)
    slash.line(sx0 + snx, sy0 + sny)
    slash.line(sx1 + snx, sy1 + sny)
    slash.line(sx1 - snx, sy1 - sny)
    digits["%"] = (
        [(tl_out, True), (tl_in, False), (br_out, True), (br_in, False), (slash, True)],
        pct_adv,
    )

    # -: Wide, vertically centered hyphen-minus aligned with tabular digits and '+'
    # so negative UI values match the Chinese language mod's advance and visual weight.
    mx0 = round((s.minus_adv - s.minus_w) * 0.5)
    mx1 = mx0 + round(s.minus_w)
    my0 = round(s.minus_y - s.minus_h * 0.5)
    my1 = my0 + round(s.minus_h)
    c_minus = Contour()
    c_minus.line(mx0, my0)
    c_minus.line(mx0, my1)
    c_minus.line(mx1, my1)
    c_minus.line(mx1, my0)
    digits["-"] = ([(c_minus, True)], s.minus_adv)

    return digits


# ── CJK & general glyph transformation pipeline ──────────────────────────────


def is_hanzi(cp: int) -> bool:
    return 0x4E00 <= cp <= 0x9FFF or 0x3400 <= cp <= 0x4DBF


def is_cjk_stroke_group(cp: int) -> bool:
    return (
        is_hanzi(cp)
        or 0x3000 <= cp <= 0x30FF
        or 0xFE10 <= cp <= 0xFE4F
        or 0xFF00 <= cp <= 0xFFEF
    )


def keep_unicodes() -> list[int]:
    unicodes: list[int] = []
    for start, end in KEEP_RANGES:
        unicodes.extend(range(start, end + 1))
    return unicodes


def _transform_path(path: pathops.Path, matrix: tuple[float, float, float, float, float, float]) -> pathops.Path:
    out = pathops.Path()
    tpen = TransformPen(out.getPen(), matrix)
    path.draw(tpen)
    return out


def _embolden_anisotropic(path: pathops.Path, dx: float, dy: float) -> pathops.Path:
    if dx <= 0.1 and dy <= 0.1:
        return path
    dx = max(dx, 0.5)
    dy = max(dy, 0.5)
    inv = (1.0 / dx, 0.0, 0.0, 1.0 / dy, 0.0, 0.0)
    fwd = (dx, 0.0, 0.0, dy, 0.0, 0.0)
    norm = _transform_path(path, inv)
    # Normalize to Skia's CCW-outer convention so union with stroke() preserves counters.
    norm.simplify(fix_winding=True, clockwise=False)
    stroked = pathops.Path(norm)
    stroked.stroke(2.0, pathops.LineCap.ROUND_CAP, pathops.LineJoin.MITER_JOIN, 2.0)
    stroked.convertConicsToQuads()
    stroked.simplify(fix_winding=True, clockwise=False)
    merged = pathops.op(norm, stroked, pathops.PathOp.UNION, fix_winding=False)
    merged.convertConicsToQuads()
    # Convert back to TrueType CW-outer winding.
    merged.simplify(fix_winding=True, clockwise=True)
    return _transform_path(merged, fwd)


def _process_chunk(
    tasks: list[tuple[str, list, float, float, float, float]],
) -> list[tuple[str, list]]:
    """Worker entrypoint: transform recorded glyph outlines into quadratic paths."""
    results: list[tuple[str, list]] = []
    for gname, recorded, dx, dy, sx, sy in tasks:
        p = pathops.Path()
        pen = p.getPen()
        for op, pts in recorded:
            getattr(pen, op)(*pts)

        if dx > 0.0 or dy > 0.0:
            p = _embolden_anisotropic(p, dx=dx, dy=dy)

        if sx != 1.0 or sy != 1.0:
            cx, cy = 500.0, 360.0
            p = _transform_path(p, (sx, 0.0, 0.0, sy, cx * (1.0 - sx), cy * (1.0 - sy)))

        rec = RecordingPen()
        cu2qu = Cu2QuPen(rec, max_err=0.8, reverse_direction=False)
        p.draw(cu2qu)
        results.append((gname, rec.value))
    return results


def _set_metadata(font: TTFont, spec: FontSpec) -> None:
    font["hhea"].ascent = spec.ascent
    font["hhea"].descent = spec.descent
    font["hhea"].lineGap = 0

    os2 = font["OS/2"]
    os2.usWeightClass = 400
    # Clear italic (bit 0) and bold (bit 5); set regular (bit 6).
    os2.fsSelection = (os2.fsSelection & ~0x0021) | 0x0040
    os2.sTypoAscender = spec.ascent
    os2.sTypoDescender = spec.descent
    os2.sTypoLineGap = 0
    os2.usWinAscent = spec.ascent
    os2.usWinDescent = abs(spec.descent)

    font["head"].macStyle = 0
    # Bit 1: left sidebearing point at x=0 (hmtx.lsb == glyf.xMin).
    font["head"].flags |= 0x0002

    name_table = font["name"]
    # Replace existing name records cleanly so no original family/reserved names remain.
    name_table.names.clear()
    ps_name = spec.family.replace(" ", "")
    records = {
        0: COPYRIGHT_TEXT,
        1: spec.family,
        2: "Regular",
        3: f"{FONT_VERSION};{ps_name}",
        4: spec.family,
        5: FONT_VERSION,
        6: ps_name,
        8: "EU4 Harmony",
        13: LICENSE_TEXT,
        14: LICENSE_URL,
    }
    for nid, val in records.items():
        name_table.setName(val, nid, 3, 1, 0x0409)


def build_font(source: Path, out_dir: Path, spec: FontSpec, workers: int) -> Path:
    t0 = time.perf_counter()
    print(f"[{spec.filename}] Loading {source} ...")
    font = TTFont(source)

    opts = Options()
    opts.layout_features = ["kern", "locl", "ccmp"]
    opts.name_IDs = ["*"]
    opts.notdef_outline = True
    opts.hinting = False
    subsetter = Subsetter(options=opts)
    subsetter.populate(unicodes=keep_unicodes())
    subsetter.subset(font)

    instancer.instantiateVariableFont(font, {"wght": spec.wght}, inplace=True)
    for var_tag in ("fvar", "gvar", "avar", "HVAR", "MVAR", "STAT"):
        if var_tag in font:
            del font[var_tag]

    cmap = font.getBestCmap() or {}
    hanzi_glyphs = {gname for cp, gname in cmap.items() if is_hanzi(cp)}
    cjk_stroke_glyphs = {gname for cp, gname in cmap.items() if is_cjk_stroke_group(cp)}
    custom_bezier_glyphs = {cmap[cp]: chr(cp) for cp in CUSTOM_BEZIER_CPS if cp in cmap}

    glyph_set = font.getGlyphSet()
    glyf = font["glyf"]
    hmtx = font["hmtx"]

    tasks: list[tuple[str, list, float, float, float, float]] = []
    for gname in font.getGlyphOrder():
        if gname in custom_bezier_glyphs:
            # ASCII 0-9, '%', and '-' are replaced with clean-room custom glyphs below.
            continue
        g = glyf[gname]
        if g.numberOfContours == 0:
            continue
        if gname in cjk_stroke_glyphs:
            dx, dy = spec.dx_cjk, spec.dy_cjk
        else:
            dx, dy = spec.dx_latin, spec.dy_latin
        if gname in hanzi_glyphs:
            sx, sy = spec.sx_hanzi, spec.sy_hanzi
        else:
            sx, sy = 1.0, 1.0

        rec = DecomposingRecordingPen(glyph_set)
        # Decompose any composite glyphs into flat contours for pathops.
        glyph_set[gname].draw(rec)
        if not rec.value:
            continue
        tasks.append((gname, rec.value, dx, dy, sx, sy))

    print(
        f"[{spec.filename}] Transforming {len(tasks)} glyphs "
        f"(wght={spec.wght}, workers={workers}) ..."
    )
    chunk_size = max(1, (len(tasks) + workers * 4 - 1) // (workers * 4))
    chunks = [tasks[i : i + chunk_size] for i in range(0, len(tasks), chunk_size)]

    if workers > 1 and len(chunks) > 1:
        with ProcessPoolExecutor(max_workers=workers) as pool:
            completed = list(pool.map(_process_chunk, chunks))
    else:
        completed = [_process_chunk(c) for c in chunks]

    for chunk_out in completed:
        for gname, recorded_q in chunk_out:
            tt_pen = TTGlyphPen(glyph_set)
            for op, pts in recorded_q:
                getattr(tt_pen, op)(*pts)
            g = tt_pen.glyph()
            g.recalcBounds(glyf)
            if g.numberOfContours > 0:
                if gname in hanzi_glyphs:
                    # Center every Hanzi strictly inside a 1.000 em (1000-unit) box
                    # and sync hmtx.lsb == xMin so glyphs never drift or crowd.
                    shift_x = round(500.0 - (g.xMin + g.xMax) * 0.5)
                    if shift_x != 0:
                        g.coordinates.translate((shift_x, 0))
                        g.recalcBounds(glyf)
                    hmtx[gname] = (1000, g.xMin)
                else:
                    orig_adv = hmtx[gname][0]
                    hmtx[gname] = (orig_adv, g.xMin)
            glyf[gname] = g

    # Replace ASCII 0-9, '%', and '-' with clean-room custom glyphs.
    bezier_glyphs = _make_serif_digits(spec.digits)
    for gname, ch in custom_bezier_glyphs.items():
        contours, adv = bezier_glyphs[ch]
        g = _contours_to_tt_glyph(contours)
        glyf[gname] = g
        hmtx[gname] = (adv, g.xMin if g.numberOfContours > 0 else 0)

    # Match word-space advance width to the Chinese language mod's bitmap fonts.
    for space_cp in (0x0020, 0x00A0):
        if space_cp in cmap:
            hmtx[cmap[space_cp]] = (spec.space_adv, 0)

    _set_metadata(font, spec)

    out_path = out_dir / spec.filename
    font.save(out_path)
    elapsed = time.perf_counter() - t0
    size_mb = out_path.stat().st_size / (1024 * 1024)
    print(
        f"[{spec.filename}] Wrote {out_path} "
        f"({size_mb:.2f} MiB, {len(font.getGlyphOrder())} glyphs) in {elapsed:.1f}s"
    )
    return out_path


def find_default_source() -> Path:
    for candidate in DEFAULT_SOURCES:
        if candidate.is_file():
            return candidate
    raise FileNotFoundError(
        "Could not find NotoSerifSC-VF.ttf; pass --source <path-to-NotoSerifSC-VF.ttf>"
    )


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--source",
        type=Path,
        default=None,
        help="Path to NotoSerifSC-VF.ttf (SIL OFL 1.1)",
    )
    parser.add_argument(
        "--out-dir",
        type=Path,
        default=SCRIPT_DIR,
        help="Output directory for generated .ttf files (default: fonts/)",
    )
    parser.add_argument(
        "--workers",
        type=int,
        default=max(1, min(16, os.cpu_count() or 4)),
        help="Number of worker processes for outline transformation",
    )
    args = parser.parse_args()

    source = args.source if args.source is not None else find_default_source()
    args.out_dir.mkdir(parents=True, exist_ok=True)

    for spec in SPECS:
        build_font(source, args.out_dir, spec, workers=args.workers)


if __name__ == "__main__":
    main()

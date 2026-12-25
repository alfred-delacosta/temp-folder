"""Generate the Temp Folder icon pack from the approved cutter logo."""

from __future__ import annotations

from pathlib import Path

from PIL import Image, ImageDraw

ROOT = Path(__file__).resolve().parents[2]
LOGO_DIR = Path(__file__).resolve().parent
WEB = ROOT / "web"
ICONS = WEB / "icons"

LIGHT_GRAY = (228, 228, 228, 255)
BLACK = (18, 18, 18, 255)
NEAR_BLACK = (8, 8, 8, 255)
TOOTH = (42, 42, 42, 255)
PAPER = (255, 255, 255, 255)
PAPER_EDGE = (210, 226, 224, 255)
FOLD = (230, 243, 242, 255)
LINE = (220, 232, 230, 255)
STRIP_PALE = (230, 243, 242, 255)
STRIP_MINT = (214, 255, 251, 255)

ANY_SIZES = (16, 32, 48, 72, 96, 128, 144, 152, 167, 180, 192, 256, 384, 512, 1024)
APPLE_SIZES = (120, 152, 167, 180)
MASKABLE_SIZES = (192, 512)
TILE_SIZES = (70, 150, 310)
ICO_SIZES = (16, 24, 32, 48, 64)


def _scale(value: float, size: int) -> int:
    return int(round(value * size / 1024))


def draw_logo(size: int, *, rounded: bool, inset: float) -> Image.Image:
    """Draw the cutter close-up. `inset` is the fraction of empty margin."""
    canvas = Image.new("RGBA", (size, size), (0, 0, 0, 0) if rounded else LIGHT_GRAY)
    draw = ImageDraw.Draw(canvas)

    if rounded:
        radius = max(2, int(size * 0.18))
        draw.rounded_rectangle([0, 0, size - 1, size - 1], radius=radius, fill=LIGHT_GRAY)
    else:
        draw.rectangle([0, 0, size - 1, size - 1], fill=LIGHT_GRAY)

    # Artwork is authored on a 1024 grid, then inset for maskable / Apple icons.
    margin = inset * 1024
    inner = 1024 - (margin * 2)

    def x(value: float) -> int:
        return _scale(margin + (value / 1024) * inner, size)

    def y(value: float) -> int:
        return _scale(margin + (value / 1024) * inner, size)

    def w(value: float) -> int:
        return max(1, _scale((value / 1024) * inner, size))

    paper = [x(318), y(78), x(706), y(448)]
    draw.rounded_rectangle(paper, radius=w(14), fill=PAPER, outline=PAPER_EDGE, width=max(1, w(6)))
    fold = w(46)
    px1, py0 = paper[2], paper[1]
    draw.polygon([(px1 - fold, py0), (px1, py0 + fold), (px1 - fold, py0 + fold)], fill=FOLD)
    draw.line([(px1 - fold, py0), (px1 - fold, py0 + fold), (px1, py0 + fold)], fill=PAPER_EDGE, width=max(1, w(4)))
    line_top = paper[1] + w(78)
    line_bottom = paper[3] - w(28)
    step = max(6, w(26))
    yy = line_top
    while yy < line_bottom:
        draw.line([(paper[0] + w(28), yy), (paper[2] - w(36), yy)], fill=LINE, width=max(1, w(4)))
        yy += step

    cutter = [x(142), y(400), x(882), y(578)]
    draw.rounded_rectangle(cutter, radius=w(38), fill=BLACK)
    draw.rounded_rectangle([x(196), y(428), x(828), y(468)], radius=w(12), fill=NEAR_BLACK)
    draw.rectangle([x(352), y(352), x(672), y(448)], fill=PAPER)

    tooth_w = w(36)
    tooth_h = w(58)
    start = x(188)
    end = x(848)
    top = y(478)
    cursor = start
    while cursor + tooth_w < end:
        mid = cursor + tooth_w // 2
        draw.polygon([(cursor, top), (mid, top + tooth_h), (cursor + tooth_w, top)], fill=TOOTH)
        cursor += tooth_w + w(8)

    colors = [PAPER, STRIP_PALE, STRIP_MINT]
    strip_w = w(34)
    gap = w(18)
    strip_x = x(268)
    for i in range(9):
        height = w(230 + ((i * 37) % 110))
        left = strip_x + i * (strip_w + gap)
        top_s = y(568)
        draw.rounded_rectangle(
            [left, top_s, left + strip_w, top_s + height],
            radius=max(2, strip_w // 2),
            fill=colors[i % 3],
            outline=PAPER_EDGE,
            width=max(1, w(3)),
        )

    return canvas


def save_png(image: Image.Image, path: Path) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    image.save(path, "PNG", optimize=True)


def write_svg() -> None:
    svg = """<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1024 1024" role="img" aria-label="Temp Folder">
  <rect width="1024" height="1024" rx="184" fill="#e4e4e4"/>
  <rect x="318" y="78" width="388" height="370" rx="14" fill="#ffffff" stroke="#d2e2e0" stroke-width="6"/>
  <path d="M660 78 L706 124 L660 124 Z" fill="#e6f3f2" stroke="#d2e2e0" stroke-width="4"/>
  <g stroke="#dce8e6" stroke-width="4">
    <line x1="346" y1="156" x2="670" y2="156"/>
    <line x1="346" y1="182" x2="670" y2="182"/>
    <line x1="346" y1="208" x2="670" y2="208"/>
    <line x1="346" y1="234" x2="670" y2="234"/>
    <line x1="346" y1="260" x2="670" y2="260"/>
    <line x1="346" y1="286" x2="670" y2="286"/>
    <line x1="346" y1="312" x2="670" y2="312"/>
    <line x1="346" y1="338" x2="670" y2="338"/>
    <line x1="346" y1="364" x2="670" y2="364"/>
    <line x1="346" y1="390" x2="670" y2="390"/>
  </g>
  <rect x="352" y="352" width="320" height="96" fill="#ffffff"/>
  <rect x="142" y="400" width="740" height="178" rx="38" fill="#121212"/>
  <rect x="196" y="428" width="632" height="40" rx="12" fill="#080808"/>
  <g fill="#2a2a2a">
    <polygon points="188,478 206,536 224,478"/>
    <polygon points="232,478 250,536 268,478"/>
    <polygon points="276,478 294,536 312,478"/>
    <polygon points="320,478 338,536 356,478"/>
    <polygon points="364,478 382,536 400,478"/>
    <polygon points="408,478 426,536 444,478"/>
    <polygon points="452,478 470,536 488,478"/>
    <polygon points="496,478 514,536 532,478"/>
    <polygon points="540,478 558,536 576,478"/>
    <polygon points="584,478 602,536 620,478"/>
    <polygon points="628,478 646,536 664,478"/>
    <polygon points="672,478 690,536 708,478"/>
    <polygon points="716,478 734,536 752,478"/>
    <polygon points="760,478 778,536 796,478"/>
    <polygon points="804,478 822,536 840,478"/>
  </g>
  <g stroke="#d2e2e0" stroke-width="3">
    <rect x="268" y="568" width="34" height="248" rx="17" fill="#ffffff"/>
    <rect x="320" y="568" width="34" height="285" rx="17" fill="#e6f3f2"/>
    <rect x="372" y="568" width="34" height="322" rx="17" fill="#d6fffb"/>
    <rect x="424" y="568" width="34" height="249" rx="17" fill="#ffffff"/>
    <rect x="476" y="568" width="34" height="286" rx="17" fill="#e6f3f2"/>
    <rect x="528" y="568" width="34" height="323" rx="17" fill="#d6fffb"/>
    <rect x="580" y="568" width="34" height="250" rx="17" fill="#ffffff"/>
    <rect x="632" y="568" width="34" height="287" rx="17" fill="#e6f3f2"/>
    <rect x="684" y="568" width="34" height="324" rx="17" fill="#d6fffb"/>
  </g>
</svg>
"""
    (LOGO_DIR / "logo.svg").write_text(svg, encoding="utf-8")
    (WEB / "favicon.svg").write_text(svg, encoding="utf-8")


def main() -> None:
    ICONS.mkdir(parents=True, exist_ok=True)

    # 4x supersample, then downscale for clean edges.
    master_hi = draw_logo(4096, rounded=True, inset=0.06)
    master = master_hi.resize((1024, 1024), Image.Resampling.LANCZOS)
    save_png(master, LOGO_DIR / "logo-1024.png")

    opaque_hi = draw_logo(4096, rounded=False, inset=0.10)
    opaque = opaque_hi.resize((1024, 1024), Image.Resampling.LANCZOS)
    save_png(opaque, LOGO_DIR / "logo-opaque-1024.png")

    maskable_hi = draw_logo(4096, rounded=False, inset=0.18)
    maskable = maskable_hi.resize((1024, 1024), Image.Resampling.LANCZOS)
    save_png(maskable, LOGO_DIR / "logo-maskable-1024.png")

    for size in ANY_SIZES:
        icon = master_hi.resize((size, size), Image.Resampling.LANCZOS)
        save_png(icon, ICONS / f"icon-{size}.png")

    save_png(master_hi.resize((16, 16), Image.Resampling.LANCZOS), WEB / "favicon-16x16.png")
    save_png(master_hi.resize((32, 32), Image.Resampling.LANCZOS), WEB / "favicon-32x32.png")

    for size in APPLE_SIZES:
        icon = opaque_hi.resize((size, size), Image.Resampling.LANCZOS).convert("RGB")
        save_png(icon, ICONS / f"apple-touch-icon-{size}x{size}.png")
    apple = opaque_hi.resize((180, 180), Image.Resampling.LANCZOS).convert("RGB")
    save_png(apple, WEB / "apple-touch-icon.png")
    save_png(apple, ICONS / "apple-touch-icon.png")

    for size in MASKABLE_SIZES:
        icon = maskable_hi.resize((size, size), Image.Resampling.LANCZOS).convert("RGB")
        save_png(icon, ICONS / f"icon-maskable-{size}.png")

    for size in TILE_SIZES:
        icon = opaque_hi.resize((size, size), Image.Resampling.LANCZOS).convert("RGB")
        save_png(icon, ICONS / f"mstile-{size}x{size}.png")

    ico_images = [master_hi.resize((size, size), Image.Resampling.LANCZOS) for size in ICO_SIZES]
    ico_images[0].save(
        WEB / "favicon.ico",
        format="ICO",
        sizes=[(size, size) for size in ICO_SIZES],
        append_images=ico_images[1:],
    )

    write_svg()
    print("icon pack written")


if __name__ == "__main__":
    main()

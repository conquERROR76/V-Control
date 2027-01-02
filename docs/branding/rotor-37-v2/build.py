from pathlib import Path
import io
import math
import zipfile
import pymupdf as pdf
from PIL import Image, ImageDraw, ImageFont

root = Path(__file__).parent

# Core bykyo & hardware palette
Y = '#FFDD00'       # bykyo accent yellow
W = '#F5F6FA'       # bykyo off-white
B = '#0D0D0F'       # bykyo dark base
G_DARK = '#6A7185'  # graphite metallic (readable at 16px)
G_MID = '#8C93A6'   # brushed steel / titanium
G_HUB = '#16171E'   # dark hub fill
V_BLUE = '#26C0FF'  # Victus ice blue
AMBER = '#FFB000'   # forged amber gold
FLAME = '#FF6B1A'   # thermal orange
TURBO = '#FF4F2B'   # performance crimson-orange
CARBON = '#5D6375'  # carbon blade contrast

def path(d, c=Y):
    return f'<path fill="{c}" d="{d}"/>'

def line(d, w, c=W, cap='round', join='round'):
    return f'<path fill="none" stroke="{c}" stroke-width="{w}" stroke-linecap="{cap}" stroke-linejoin="{join}" d="{d}"/>'

def ring(x, y, r, w, c):
    return f'<circle cx="{x}" cy="{y}" r="{r}" fill="none" stroke="{c}" stroke-width="{w}"/>'

def rot(s, a):
    return f'<g transform="rotate({a} 50 50)">{s}</g>'

def scale(s, r, x=50, y=50):
    return f'<g transform="translate({x - 50 * r:.3f} {y - 50 * r:.3f}) scale({r:.4f})">{s}</g>'

def blades(d, n, colors, a=0):
    return ''.join(rot(path(d, colors[i % len(colors)]), a + i * 360 / n) for i in range(n))

def victus(w, c, y=52):
    return scale(path('M0 25H33L50 42L67 25H100L50 75Z', c), w / 100, 50, y)

def arc_path(r, a1_deg, a2_deg):
    a1, a2 = math.radians(a1_deg), math.radians(a2_deg)
    x1, y1 = 50 + r * math.cos(a1), 50 + r * math.sin(a1)
    x2, y2 = 50 + r * math.cos(a2), 50 + r * math.sin(a2)
    large = 1 if (a2_deg - a1_deg) % 360 > 180 else 0
    return f'M{x1:.2f} {y1:.2f}A{r} {r} 0 {large} 1 {x2:.2f} {y2:.2f}'

def segmented_ring(r, w, c, count=3, span=90, offset=-90):
    step = 360 / count
    out = ''
    for i in range(count):
        s_deg = offset + i * step - span / 2
        e_deg = s_deg + span
        out += line(arc_path(r, s_deg, e_deg), w, c, cap='round')
    return out

def hex_ring(r, w, c, offset_deg=0):
    pts = []
    for i in range(6):
        a = math.radians(offset_deg + i * 60)
        pts.append((50 + r * math.cos(a), 50 + r * math.sin(a)))
    d = f'M{pts[0][0]:.2f} {pts[0][1]:.2f}' + ''.join(f'L{x:.2f} {y:.2f}' for x, y in pts[1:]) + 'Z'
    return line(d, w, c, cap='round', join='round')

def grad_def(gid, c1, c2, x1='0%', y1='0%', x2='100%', y2='100%'):
    return (
        f'<defs><linearGradient id="{gid}" x1="{x1}" y1="{y1}" x2="{x2}" y2="{y2}">'
        f'<stop offset="0%" stop-color="{c1}"/>'
        f'<stop offset="100%" stop-color="{c2}"/>'
        f'</linearGradient></defs>'
    )

# Base blade geometries from 37B, 37E, 37G
wide = 'M40 25Q37 9 51 4Q68 4 81 17Q59 13 56 25Z'
swept = 'M40 25C38 8 50 3 62 6Q75 9 84 21Q67 12 55 25Z'
thin = 'M45 23Q46 7 60 5Q74 8 83 19Q65 11 54 24Z'

# New shape geometries (refined spacing for 16px–1024px clarity)
blade5 = 'M38 26Q35 9 53 4Q70 5 82 19Q61 14 56 26Z'
facet = 'M39 26L41 11L53 4L71 7L81 17L61 15L55 26Z'
blade8 = 'M44 25Q43 10 54 4Q65 5 74 14Q59 13 54 25Z'
vortex = 'M42 25C38 8 51 3 64 6Q77 10 85 23Q69 13 55 25Z'
swept7 = 'M43 25C41 10 52 5 62 6Q73 9 79 18Q64 12 54 25Z'
scythe = 'M41 25Q42 9 56 4L82 17Q65 13 55 25Z'
thin_out = 'M45 21Q46 6 60 4Q74 7 84 18Q65 10 54 22Z'

# 3 groups x 8 variants (4 Shape + 4 Color) = 24 variants
groups = [
    (
        '37B',
        '37B · Geniş',
        [
            # 4 Şekil alternatifleri (bykyo palette)
            ('37B-1', 'Beşli', 'Şekil',
             blades(blade5, 5, [W], -12) + victus(44, Y)),
            ('37B-2', 'Faset', 'Şekil',
             blades(facet, 6, [W], -9) + victus(43, Y)),
            ('37B-3', 'Kalkan', 'Şekil',
             segmented_ring(46.6, 3.6, W, 3, 92, -30) + scale(blades(wide, 6, [W], -9), 0.82) + victus(36, Y)),
            ('37B-4', 'Türbin 8', 'Şekil',
             blades(blade8, 8, [W], -6) + victus(42, Y)),
            # 4 Renk alternatifleri (37B form)
            ('37B-5', 'Grafit Sarı', 'Renk',
             blades(wide, 6, [G_DARK], -9) + victus(43, Y)),
            ('37B-6', 'Çift Metal', 'Renk',
             blades(wide, 6, [W, G_MID], -9) + victus(43, Y)),
            ('37B-7', 'Victus Mavi', 'Renk',
             blades(wide, 6, [W], -9) + victus(43, V_BLUE)),
            ('37B-8', 'Termal Alev', 'Renk',
             blades(wide, 6, ['#E4E7F0'], -9) + victus(43, FLAME)),
        ],
    ),
    (
        '37E',
        '37E · Akış',
        [
            # 4 Şekil alternatifleri (bykyo palette)
            ('37E-1', 'Girdap', 'Şekil',
             blades(vortex, 6, [Y], -8) + victus(43, W)),
            ('37E-2', 'Yedili', 'Şekil',
             blades(swept7, 7, [Y], -8) + victus(42, W)),
            ('37E-3', 'Göbek', 'Şekil',
             blades(swept, 6, [Y], -10) +
             f'<circle cx="50" cy="50" r="23.5" fill="{G_HUB}" stroke="{Y}" stroke-width="2.2"/>' +
             victus(34, W)),
            ('37E-4', 'Keskin Akış', 'Şekil',
             blades(scythe, 6, [Y], -10) + victus(44, W)),
            # 4 Renk alternatifleri (37E form)
            ('37E-5', 'Kehribar', 'Renk',
             blades(swept, 6, [AMBER], -10) + victus(43, W)),
            ('37E-6', 'Karbon Sarı', 'Renk',
             blades(swept, 6, [Y, CARBON], -10) + victus(43, W)),
            ('37E-7', 'Buz Türbin', 'Renk',
             blades(swept, 6, [V_BLUE], -10) + victus(43, W)),
            ('37E-8', 'Turbo Kızıl', 'Renk',
             blades(swept, 6, [TURBO], -10) + victus(43, W)),
        ],
    ),
    (
        '37G',
        '37G · Halka',
        [
            # 4 Şekil alternatifleri (bykyo palette)
            ('37G-1', 'Kadran', 'Şekil',
             blades(thin, 6, [W], -10) + segmented_ring(22.2, 3.8, Y, 3, 88, -90) + victus(33, W)),
            ('37G-2', 'Kalın Halka', 'Şekil',
             blades(thin_out, 6, [W], -10) + ring(50, 50, 23.2, 4.8, Y) + victus(33, W)),
            ('37G-3', 'Çift Kasa', 'Şekil',
             ring(50, 50, 46.8, 3.2, W) + scale(blades(thin, 6, [W], -10), 0.86) +
             ring(50, 50, 19.6, 3.2, Y) + victus(29, W)),
            ('37G-4', 'Altıgen', 'Şekil',
             blades(thin_out, 6, [W], -10) + hex_ring(24.8, 3.8, Y, 30) + victus(32, W)),
            # 4 Renk alternatifleri (37G form)
            ('37G-5', 'Sarı Odak', 'Renk',
             blades(thin, 6, [W], -10) + ring(50, 50, 22, 3.4, Y) + victus(33, Y)),
            ('37G-6', 'Ters Akış', 'Renk',
             blades(thin, 6, [Y], -10) + ring(50, 50, 22, 3.4, W) + victus(33, Y)),
            ('37G-7', 'Titanyum', 'Renk',
             blades(thin, 6, [G_DARK], -10) + ring(50, 50, 22, 3.6, Y) + victus(33, W)),
            ('37G-8', 'Victus Buz', 'Renk',
             blades(thin, 6, [W], -10) + ring(50, 50, 22, 3.6, V_BLUE) + victus(33, W)),
        ],
    ),
]

def svg(s):
    return f'<svg xmlns="http://www.w3.org/2000/svg" width="1024" height="1024" viewBox="0 0 100 100">{s}</svg>'

def render(s):
    with pdf.open(stream=svg(s).encode('utf-8'), filetype='svg') as doc:
        pix = doc[0].get_pixmap(alpha=True)
        return Image.open(io.BytesIO(pix.tobytes('png'))).convert('RGBA').resize((1024, 1024), Image.LANCZOS)

def font(n, bold=False):
    return ImageFont.truetype('C:/Windows/Fonts/' + ('segoeuib' if bold else 'segoeui') + '.ttf', n)

def paste(im, p, a, b, n):
    t = p.resize((n, n), Image.LANCZOS)
    im.paste(t, (a, b), t)

# Layout: 4 columns x 6 rows (3 groups, each 2 rows: Row 1 = Şekil, Row 2 = Renk)
W_PAGE = 1730
HEADER_H = 175
GROUP_TITLE_H = 74
ROW_H = 515
GROUP_GAP = 44
FOOTER_H = 110
H_PAGE = HEADER_H + 3 * (GROUP_TITLE_H + 2 * ROW_H) + 2 * GROUP_GAP + FOOTER_H

page = Image.new('RGB', (W_PAGE, H_PAGE), '#0A0A0D')
d = ImageDraw.Draw(page)

def label(x, y, s, n, c=W, b=False, anchor='lt'):
    d.text((x, y), s, c, font(n, b), anchor=anchor)

label(80, 56, 'V-Control', 84, W, True)
label(1650, 88, 'bykyo.    /    37B · 37E · 37G     /     24 ALTERNATİF', 30, Y, True, 'rt')

small = Image.new('RGB', (4 * 110, 6 * 88), B)
sd = ImageDraw.Draw(small)

html_sections = []
cur_y = HEADER_H
tray_row = 0

for gi, (gcode, gtitle, items) in enumerate(groups):
    # Section header on poster
    label(80, cur_y + 12, gtitle, 40, W, True)
    label(1650, cur_y + 22, 'ÜST SATIR: ŞEKİL     ·     ALT SATIR: RENK', 22, '#9C9CA8', True, 'rt')
    cur_y += GROUP_TITLE_H

    cards_html = ''
    for idx, (code, name, kind, s) in enumerate(items):
        folder = root / 'V-Control' / code
        folder.mkdir(parents=True, exist_ok=True)

        logo = render(s)
        tile = render(f'<rect width="100" height="100" rx="22" fill="{B}"/><g transform="translate(6 6) scale(.88)">{s}</g>')

        (folder / f'{code}.svg').write_text(svg(s), 'utf-8')
        logo.save(folder / f'{code}.png')
        tile.save(folder / f'{code}.ico', sizes=[(a, a) for a in (16, 20, 24, 32, 40, 48, 64, 96, 128, 256)])

        col = idx % 4
        row = idx // 4
        x = 80 + col * 396
        y = cur_y + row * ROW_H

        d.rounded_rectangle((x, y, x + 378, y + 492), 28, '#17171D')
        label(x + 26, y + 26, code, 28, Y, True)
        tag_bg = '#24242E' if kind == 'Şekil' else '#2B2618'
        tag_fg = '#B8BAC6' if kind == 'Şekil' else Y
        d.rounded_rectangle((x + 278, y + 24, x + 354, y + 58), 12, tag_bg)
        label(x + 316, y + 41, kind.upper(), 16, tag_fg, True, 'mm')

        paste(page, logo, x + 59, y + 72, 260)
        label(x + 189, y + 362, name, 34, W, True, 'mt')

        for j, n in enumerate((16, 24, 32)):
            paste(page, tile, x + 125 + j * 52 - n // 2, y + 454 - n // 2, n)
            paste(small, tile, col * 110 + 8 + j * 30, (tray_row + row) * 88 + 34, n)
        sd.text((col * 110 + 8, (tray_row + row) * 88 + 8), code, Y, font(14, True))

        tag_cls = 'shape' if kind == 'Şekil' else 'color'
        cards_html += (
            f'<div class="card">'
            f'<div class="top"><span class="code">{code}</span><span class="tag {tag_cls}">{kind}</span></div>'
            f'{svg(s)}'
            f'<div class="name">{name}</div>'
            f'</div>'
        )

    html_sections.append(
        f'<section>'
        f'<header><h2>{gtitle}</h2><span>4 Şekil · 4 Renk</span></header>'
        f'<div class="grid">{cards_html}</div>'
        f'</section>'
    )
    cur_y += 2 * ROW_H + GROUP_GAP
    tray_row += 2

label(80, H_PAGE - 68, 'WINDOWS     /     16   ·   24   ·   32 px', 24, '#AAAAB6', True)
label(1650, H_PAGE - 68, 'V-CONTROL     /     37B · 37E · 37G', 24, '#AAAAB6', True, 'rt')

page.save(root / 'Rotor-37-Alternatifler.png')
page.resize((865, int(H_PAGE * 865 / W_PAGE)), Image.LANCZOS).save(root / 'proof.png')
small.save(root / 'tray.png')

# Clean inline-ready HTML gallery for T3 html_render (no page background, respects theme CSS vars)
gallery_html = """<!DOCTYPE html>
<html lang="tr">
<head>
<meta charset="utf-8">
<title>V-Control · 37B, 37E, 37G Alternatifleri</title>
<style>
  * { box-sizing: border-box; margin: 0; padding: 0; }
  body { font-family: var(--font-sans, "Segoe UI", system-ui, sans-serif); color: var(--foreground, #f5f6fa); }
  section { margin-bottom: 18px; }
  section:last-child { margin-bottom: 0; }
  header { display: flex; justify-content: space-between; align-items: baseline; margin-bottom: 8px; padding: 0 2px; }
  header h2 { font-size: 14px; font-weight: 700; letter-spacing: 0.02em; }
  header span { font-size: 11px; color: var(--muted-foreground, #9c9ca8); }
  .grid { display: grid; grid-template-columns: repeat(4, 1fr); gap: 8px; }
  .card {
    background: #14141a;
    border: 1px solid rgba(255,255,255,0.07);
    border-radius: var(--radius, 10px);
    padding: 10px 8px 10px;
    text-align: center;
  }
  .top { display: flex; justify-content: space-between; align-items: center; margin-bottom: 6px; padding: 0 2px; }
  .code { font-size: 11px; font-weight: 700; color: #ffdd00; }
  .tag { font-size: 9px; font-weight: 700; padding: 2px 6px; border-radius: 999px; letter-spacing: 0.03em; text-transform: uppercase; }
  .tag.shape { background: #23242e; color: #c4c6d4; }
  .tag.color { background: #2d2716; color: #ffdd00; }
  .card svg { width: 68%; height: auto; display: block; margin: 4px auto 8px; }
  .name { font-size: 12px; font-weight: 600; color: #f5f6fa; }
  @media (max-width: 520px) { .grid { grid-template-columns: repeat(2, 1fr); } }
</style>
</head>
<body>
""" + '\n'.join(html_sections) + """
</body>
</html>
"""
(root / 'gallery.html').write_text(gallery_html, 'utf-8')

with zipfile.ZipFile(root / 'Rotor-37-Alternatifler.zip', 'w', zipfile.ZIP_DEFLATED) as z:
    for f in [root / 'Rotor-37-Alternatifler.png', root / 'gallery.html', root / 'tray.png', *sorted((root / 'V-Control').glob('*/*'))]:
        z.write(f, f.relative_to(root))

print('BUILD OK:', len(list((root / 'V-Control').glob('*/*.ico'))), 'variants')

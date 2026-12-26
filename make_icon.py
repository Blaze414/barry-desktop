# Draws icon.icns: graphite tile with a BlackBerry Bold-style phone. Run: python3 make_icon.py
import os, subprocess, shutil
from PIL import Image, ImageDraw
S = 4096  # draw big, scale down for clean edges
im = Image.new("RGBA", (S, S), (0, 0, 0, 0))
d = ImageDraw.Draw(im)
u = S / 1024
def rr(box, r, **kw): d.rounded_rectangle([v * u for v in box], r * u, **kw)
# macOS tile: 824px squircle-ish inside the 1024 canvas
rr((100, 100, 924, 924), 184, fill=(0x2a, 0x2a, 0x2d, 255))
rr((100, 100, 924, 924), 184, outline=(255, 255, 255, 30), width=int(3 * u))
# phone: same geometry as draw_phone in src/ui.rs (100 x 180 box)
from PIL import ImageFont
sc = 3.6; ox = 512 - 50 * sc; oy = 512 - 90 * sc
def P(x, y): return (ox + x * sc, oy + y * sc)
def R(x0, y0, x1, y1, r, **kw): d.rounded_rectangle([v * u for v in (*P(x0, y0), *P(x1, y1))], r * sc * u, **kw)
_fonts = {}
def font(units):
    px = max(1, int(units * sc * u))
    if px not in _fonts:
        f = ImageFont.truetype("/System/Library/Fonts/SFNS.ttf", px)
        try: f.set_variation_by_name("Semibold")
        except Exception: pass
        _fonts[px] = f
    return _fonts[px]
def T(x, y, s, units, fill, anchor="mm"): d.text([v * u for v in P(x, y)], s, font=font(units), fill=fill, anchor=anchor)
def L(p0, p1, fill, w): d.line([v * u for v in (*P(*p0), *P(*p1))], fill=fill, width=max(1, int(w * sc * u)))
TRIM=(0x9a,0x9a,0xa2,255); BODY=(0x0b,0x0b,0x0c,255); PART=(0x15,0x15,0x18,255); KEY=(0x16,0x16,0x19,255); RIDGE=(0x58,0x58,0x60,255)
WHITE=(0xf0,0xf0,0xf2,255); DIM=(0xb4,0xb4,0xba,255)
R(0, 0, 100, 180, 13, fill=TRIM)
R(1.4, 1.4, 98.6, 176.4, 11.8, fill=BODY)  # heavier silver chin
R(1.4, 16, 4.6, 164, 1.5, fill=(0x12,0x12,0x15,255))   # slightly curved sides
R(95.4, 16, 98.6, 164, 1.5, fill=(0x12,0x12,0x15,255))
for y0_, y1_ in [(44, 52), (55, 63), (70, 76)]: R(98.8, y0_, 101, y1_, 0.8, fill=TRIM)  # volume and convenience keys
R(35, 7.2, 65, 12, 2.2, fill=(0x8a,0x8a,0x92,255))
R(36, 8.2, 64, 11, 1.4, fill=(0x3a,0x3a,0x40,255))
for i_ in range(15):
    for j in range(2):
        x, y = P(38 + i_ * 1.7, 9.0 + j * 1.2); r_ = 0.3 * sc
        d.ellipse([(x - r_) * u, (y - r_) * u, (x + r_) * u, (y + r_) * u], fill=(0x8a,0x8a,0x92,255))
R(76.6, 5, 78, 9.4, 0.7, fill=(0x32,0xd7,0x4b,255))   # LED, green = phone seen
L((3, 23), (97, 23), (0x22,0x22,0x26,255), 1.0)
R(5.8, 27.8, 94.2, 95.2, 3.0, fill=(4,4,5,255), outline=(0x2a,0x2a,0x2e,255), width=max(1, int(0.5 * sc * u)))
# lit home screen: dusk wallpaper in flat bands, clock, dock of six tiles
sx0, sy0, sx1, sy1 = 8, 30, 92, 93; sh = sy1 - sy0
R(sx0, sy0, sx1, sy1, 0.8, fill=(0x1e,0x2c,0x4e,255))
for a_, b_, c_ in [(.46,.56,(0x6a,0x4a,0x6e,255)),(.56,.62,(0xd0,0x6a,0x32,255)),(.62,.64,(0xee,0xae,0x52,255)),(.64,1.0,(0x1b,0x17,0x14,255))]:
    d.rectangle([v * u for v in (*P(sx0, sy0 + sh * a_), *P(sx1, sy0 + sh * b_))], fill=c_)
T(50, sy0 + sh * .22, "12:21", 8.5, (255,255,255,255))
for k_ in range(6):
    x_ = sx0 + 4 + k_ * 13.2
    R(x_, sy1 - 15, x_ + 11, sy1 - 4, 2.2, fill=(0x3d,0x7f,0xd6,255) if k_ == 0 else (0x2a,0x30,0x3c,255))
cy = 108
for x0, x1 in [(4, 22), (22, 40), (60, 78), (78, 96)]:
    R(x0 + .4, 100, x1 - .4, 116, 3, fill=(0x2a,0x14,0x16,255) if x0 == 78 else PART)
G=(0xc4,0xdd,0x2c,255)
for p0, p1 in [((8.5,cy-1),(8.5,cy+.6)),((8.5,cy+.6),(10,cy+2)),((10,cy+2),(16,cy+2)),((16,cy+2),(17.5,cy+.6)),((17.5,cy+.6),(17.5,cy-1))]: L(p0, p1, G, 1.1)
for dx, dy in [(0,0),(1.5,0),(3,.5),(0,1.5),(1.5,1.5),(3,2.2),(1.5,3)]:
    R(28.2+dx, cy-2.2+dy, 29.3+dx, cy-1.1+dy, .2, fill=WHITE)
R(43.5, cy-6.5, 56.5, cy+6.5, 3.6, fill=(8,8,9,255), outline=TRIM, width=max(1, int(1.0 * sc * u * .5)))
for p0, p1 in [((-3.5,-1),(2.5,-1)),((2.5,-1),(4,.5)),((4,.5),(2.5,2.2)),((2.5,2.2),(-1.5,2.2)),((-3.5,-1),(-1.8,-2.6)),((-3.5,-1),(-1.8,.6))]:
    L((69+p0[0], cy+p0[1]), (69+p1[0], cy+p1[1]), WHITE, .9)
RD=(0xe8,0x2c,0x2c,255)
for p0, p1 in [((-4.5,-.4),(-4.5,-2)),((-4.5,-2),(-3,-3)),((-3,-3),(3,-3)),((3,-3),(4.5,-2)),((4.5,-2),(4.5,-.4))]:
    L((87+p0[0], cy+p0[1]), (87+p1[0], cy+p1[1]), RD, 1.1)
x, y = P(87, cy + 1.8); r_ = 1.8 * sc
d.ellipse([(x - r_) * u, (y - r_) * u, (x + r_) * u, (y + r_) * u], outline=RD, width=max(1, int(.9 * sc * u)))
rows = [
 [("Q","#",1),("W","1",1),("E","2",1),("R","3",1),("T","(",1),("Y",")",1),("U","_",1),("I","-",1),("O","+",1),("P","@",1)],
 [("A","*",1),("S","4",1),("D","5",1),("F","6",1),("G","/",1),("H",":",1),("J",";",1),("K","'",1),("L",'"',1),("DEL","",1)],
 [("alt","",1),("Z","7",1),("X","8",1),("C","9",1),("V","?",1),("B","!",1),("N",",",1),("M",".",1),("$","",1),("ENTER","",1)],
 [("SHL","",1.3),("0","",1),("space","",3.2),("sym","",1.2),("SHR","",1.3)],  # bottom row: 8 columns, inset one key each side
]
col = 89.6 / 10
def curve(cx): return 1.3 * (1 - ((cx - 50) / 45) ** 2)
for ri, row in enumerate(rows):
    y0 = 121 + ri * 12.8
    pts = [P(5 + k * 7.5, y0 - .9 + curve(5 + k * 7.5)) for k in range(13)]
    d.line([(px * u, py * u) for px, py in pts], fill=RIDGE, width=max(1, int(.8 * sc * u)))
    x = 5.2 + (col if ri == 3 else 0)
    for main, sec, w in row:
        kw = col * w - .9; cx = x + kw / 2; y = y0 + curve(cx)
        R(x, y, x + kw, y + 11, 2.4, fill=KEY)
        R(x + .7, y + .5, x + kw - .7, y + 6.4, 2.0, fill=(0x2c,0x2c,0x31,255))  # domed cap
        def S(pts, ox, oy, fill, w):
            for q0, q1 in zip(pts, pts[1:]): L((ox + q0[0], oy + q0[1]), (ox + q1[0], oy + q1[1]), fill, w)
        if main == "ENTER":
            S([(2.4,-2.4),(2.4,.6),(-2.4,.6)], cx, y + 5.6, WHITE, .7); S([(-1,-.6),(-2.4,.6),(-1,1.8)], cx, y + 5.6, WHITE, .7)
        elif main in ("SHL", "SHR"):
            ax, tx = (-3.6, 1.2) if main == "SHL" else (3.6, -1.2)
            S([(0,3.6),(0,-.6)], cx + ax, y + 5.6, WHITE, .7); S([(-1.2,.6),(0,-.6),(1.2,.6)], cx + ax, y + 5.6, WHITE, .7)
            T(cx + tx, y + 6.2, "aA", 3.4, WHITE)
        elif main == "DEL":
            T(cx, y + 3.8, "del", 3.0, WHITE)
            S([(2.6,0),(-2.6,0)], cx, y + 7.8, WHITE, .6); S([(-1.4,-1.1),(-2.6,0),(-1.4,1.1)], cx, y + 7.8, WHITE, .6)
        elif len(main) > 1:
            T(cx, y + 5.6, main, 3.4, WHITE)
        else:
            T(cx + 1.3, y + 6.9, main, 4.6, WHITE)
            if sec: T(x + .9, y + .7, sec, 3.2, DIM, anchor="la")
            if main == "$":
                S([(0,-.8),(1.2,-.8),(2.6,-1.8),(2.6,1.8),(1.2,.8),(0,.8),(0,-.8)], x + kw - 5.4, y + 3.0, DIM, .5)
        x += col * w
im = im.resize((1024, 1024), Image.LANCZOS)
os.makedirs("icon.iconset", exist_ok=True)
for sz in (16, 32, 128, 256, 512):
    im.resize((sz, sz), Image.LANCZOS).save(f"icon.iconset/icon_{sz}x{sz}.png")
    im.resize((sz * 2, sz * 2), Image.LANCZOS).save(f"icon.iconset/icon_{sz}x{sz}@2x.png")
subprocess.run(["iconutil", "-c", "icns", "icon.iconset", "-o", "icon.icns"], check=True)
shutil.rmtree("icon.iconset")
im.save("docs/icon.png")

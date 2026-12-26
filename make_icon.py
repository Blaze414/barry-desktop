# Draws icon.icns: graphite tile with a BlackBerry Bold-style phone. Run: python3 make_icon.py
# Same geometry as draw_phone in src/ui.rs (a 100 x 180 box); this one carries the fine detail (gradients, glints).
import os, subprocess, shutil
from PIL import Image, ImageDraw, ImageFilter, ImageChops, ImageFont

S = 4096  # draw big, scale down for clean edges
u = S / 1024
im = Image.new("RGBA", (S, S), (0, 0, 0, 0))
d = ImageDraw.Draw(im)
sc = 3.6; ox = 512 - 50 * sc; oy = 512 - 90 * sc

def C(h, a=255):
    h = h.lstrip("#"); return (int(h[0:2], 16), int(h[2:4], 16), int(h[4:6], 16), a)
def P(x, y): return (ox + x * sc, oy + y * sc)
def px(x, y): a, b = P(x, y); return int(round(a * u)), int(round(b * u))
def box_px(x0, y0, x1, y1):
    X0, Y0 = px(x0, y0); X1, Y1 = px(x1, y1); return X0, Y0, X1, Y1
def U(v): return int(round(v * sc * u))  # a length in phone units -> canvas pixels

def color_at(stops, t):
    t = min(1, max(0, t))
    for (t0, c0), (t1, c1) in zip(stops, stops[1:]):
        if t <= t1:
            k = (t - t0) / (t1 - t0) if t1 > t0 else 0
            return tuple(int(a + (b - a) * k) for a, b in zip(c0, c1))
    return stops[-1][1]

def composite(layer, X0, Y0, mask):
    a = ImageChops.multiply(layer.getchannel("A"), mask)
    layer.putalpha(a)
    im.alpha_composite(layer, (X0, Y0))

def grad(x0, y0, x1, y1, r, stops, ring=0, horiz=False):
    """Rounded rectangle filled with a linear gradient; `ring` > 0 draws only a border of that width."""
    X0, Y0, X1, Y1 = box_px(x0, y0, x1, y1); w, h = X1 - X0, Y1 - Y0
    n = w if horiz else h
    strip = Image.new("RGBA", (n, 1) if horiz else (1, n))
    for i in range(n): strip.putpixel((i, 0) if horiz else (0, i), color_at(stops, i / max(1, n - 1)))
    g = strip.resize((w, h), Image.NEAREST)
    m = Image.new("L", (w, h), 0); md = ImageDraw.Draw(m)
    rad = U(r)
    md.rounded_rectangle([0, 0, w - 1, h - 1], rad, fill=255)
    if ring:
        ri = max(1, U(ring)); md.rounded_rectangle([ri, ri, w - 1 - ri, h - 1 - ri], max(0, rad - ri), fill=0)
    composite(g, X0, Y0, m)

def flat(x0, y0, x1, y1, r, color, ring=0): grad(x0, y0, x1, y1, r, [(0, color), (1, color)], ring)

def disc(cx, cy, r, color):
    X0, Y0, X1, Y1 = box_px(cx - r, cy - r, cx + r, cy + r); w, h = X1 - X0, Y1 - Y0
    g = Image.new("RGBA", (w, h), color); m = Image.new("L", (w, h), 0)
    ImageDraw.Draw(m).ellipse([0, 0, w - 1, h - 1], fill=255); composite(g, X0, Y0, m)

def poly(pts, color):
    q = [px(*p) for p in pts]
    X0, Y0 = min(a for a, _ in q), min(b for _, b in q); X1, Y1 = max(a for a, _ in q), max(b for _, b in q)
    g = Image.new("RGBA", (X1 - X0 + 1, Y1 - Y0 + 1), (0, 0, 0, 0))
    ImageDraw.Draw(g).polygon([(a - X0, b - Y0) for a, b in q], fill=color)
    im.alpha_composite(g, (X0, Y0))

def L(p0, p1, fill, w):
    d.line([*px(*p0), *px(*p1)], fill=fill, width=max(1, U(w)))
    r = max(1, U(w)) / 2  # round caps
    for x, y in (px(*p0), px(*p1)): d.ellipse([x - r, y - r, x + r, y + r], fill=fill)

_fonts = {}
def font(units):
    pxs = max(1, U(units))
    if pxs not in _fonts:
        f = ImageFont.truetype("/System/Library/Fonts/SFNS.ttf", pxs)
        try: f.set_variation_by_name("Semibold")
        except Exception: pass
        _fonts[pxs] = f
    return _fonts[pxs]
def T(x, y, s, units, fill, anchor="mm"): d.text(px(x, y), s, font=font(units), fill=fill, anchor=anchor)

def shadow(x0, y0, x1, y1, r, dy, blur, alpha):
    pad = U(blur * 3); X0, Y0, X1, Y1 = box_px(x0, y0, x1, y1); w, h = X1 - X0 + 2 * pad, Y1 - Y0 + 2 * pad
    m = Image.new("L", (w, h), 0)
    ImageDraw.Draw(m).rounded_rectangle([pad, pad, w - pad, h - pad], U(r), fill=alpha)
    m = m.filter(ImageFilter.GaussianBlur(U(blur)))
    g = Image.new("RGBA", (w, h), (0, 0, 0, 255)); g.putalpha(m)
    im.alpha_composite(g, (X0 - pad, Y0 - pad + U(dy)))

CHROME = [(0, C("#f6f6f9")), (.02, C("#dcdde3")), (.10, C("#b4b5bd")), (.40, C("#9a9ba3")), (.66, C("#8a8b93")),
          (.88, C("#b3b4bc")), (.955, C("#7e7f87")), (1, C("#2a2a2f"))]
WHITE = C("#f0f0f2"); DIM = C("#b4b4ba")

# ---- macOS tile -------------------------------------------------------------------------------------------------
d.rounded_rectangle([100 * u, 100 * u, 924 * u, 924 * u], 184 * u, fill=C("#2a2a2d"))
d.rounded_rectangle([100 * u, 100 * u, 924 * u, 924 * u], 184 * u, outline=(255, 255, 255, 30), width=int(3 * u))
shadow(2, 4, 98, 178, 13, 7, 5, 150)   # the phone sits on the tile

# ---- body: chrome trim, black face, curved sides, buttons -----------------------------------------------------------
for y0_, y1_ in [(44, 52), (55, 63), (70, 76)]:                      # right: volume rocker (two keys) and convenience key
    grad(98.4, y0_, 101.2, y1_, 0.9, [(0, C("#6a6b73")), (.4, C("#d4d5db")), (1, C("#7c7d85"))], horiz=True)
grad(-1.2, 52, 1.6, 60, 0.9, [(0, C("#7c7d85")), (.6, C("#d4d5db")), (1, C("#6a6b73"))], horiz=True)   # left convenience key
flat(-.5, 92, 1.8, 99, 1.0, C("#4b4c53"))                                                         # left: mini-USB port
flat(.2, 93.2, 1.8, 97.8, .6, C("#050506"))
grad(0, 0, 100, 180, 13, CHROME)                                                                  # polished chrome edge
grad(.5, .5, 99.5, 179.5, 12.5, [(0, C("#ffffff", 190)), (.12, C("#ffffff", 0)), (.9, C("#000000", 0)), (1, C("#000000", 120))], ring=.55)
grad(2.0, 1.7, 98.0, 175.6, 11.2, [(0, C("#232327")), (.03, C("#161619")), (.45, C("#0c0c0e")), (1, C("#09090a"))])  # black face
grad(14, 2.1, 86, 3.4, .65, [(0, C("#ffffff", 0)), (.5, C("#ffffff", 70)), (1, C("#ffffff", 0))], horiz=True)         # soft top-edge light
grad(1.5, 14, 5.2, 166, 1.8, [(0, C("#2e2e33")), (1, C("#0c0c0e"))], horiz=True)                  # curved sides catch light
grad(94.8, 14, 98.5, 166, 1.8, [(0, C("#0c0c0e")), (1, C("#2e2e33"))], horiz=True)

# ---- forehead: earpiece grille, sensors, LED --------------------------------------------------------------------------
grad(33, 6.2, 67, 12.8, 3.0, [(0, C("#b9bac1")), (.5, C("#7d7e86")), (1, C("#55565d"))])          # chrome rim
flat(34.1, 7.3, 65.9, 11.7, 2.2, C("#050506"))
for j in range(3):
    for i in range(18):
        disc(36.4 + i * 1.7, 8.4 + j * 1.2, .34, C("#8d8e96") if j != 1 else C("#7a7b83"))
disc(26.5, 9.4, 1.15, C("#6a6b73")); disc(26.5, 9.4, .85, C("#08080a")); disc(26.2, 9.0, .28, C("#6f86b8"))   # light/proximity sensor
disc(21.5, 9.4, .6, C("#4b4c53")); disc(21.5, 9.4, .38, C("#070708"))
flat(74.6, 7.2, 78.6, 11.6, 1.1, C("#0a0a0b"))                                                   # LED well
flat(75.4, 7.8, 77.8, 11.0, .8, C("#32d74b")); flat(75.8, 8.0, 76.6, 9.2, .4, C("#b8ffc4"))        # green = phone seen
L((3, 23), (97, 23), C("#1d1d21"), .9)

# ---- screen: glossy bezel, home-screen placeholder, reflection ---------------------------------------------------------
grad(5.4, 27.4, 94.6, 95.6, 3.4, [(0, C("#1e1e22")), (.5, C("#0a0a0c")), (1, C("#050506"))])
grad(5.4, 27.4, 94.6, 95.6, 3.4, [(0, C("#7a7a84", 150)), (.2, C("#4a4a52", 40)), (1, C("#2a2a2e", 90))], ring=.4)
sx0, sy0, sx1, sy1 = 8, 30, 92, 93; sh = sy1 - sy0
X0, Y0, X1, Y1 = box_px(sx0, sy0, sx1, sy1); w, h = X1 - X0, Y1 - Y0
scr = Image.new("RGBA", (w, h)); sd = ImageDraw.Draw(scr)
def sp(x, y): a, b = px(x, y); return a - X0, b - Y0
sky = [(0, C("#101c3a")), (.25, C("#1f2f5c")), (.45, C("#4b4474")), (.62, C("#a85a5a")), (.70, C("#e4833f")), (.75, C("#f6bb62"))]
for y in range(h):
    t = y / h
    if t < .75: sd.line([(0, y), (w, y)], fill=color_at(sky, t))
    else: sd.line([(0, y), (w, y)], fill=color_at([(.75, C("#241a17")), (1, C("#0d0b0a"))], t))
for pts, col in [([(0, .80), (.1, .70), (.18, .74), (.3, .65), (.42, .72), (.55, .68), (.7, .75), (.82, .69), (1, .76), (1, 1), (0, 1)], C("#17120f")),
                 ([(0, .86), (.15, .82), (.3, .85), (.5, .81), (.68, .86), (.85, .825), (1, .86), (1, 1), (0, 1)], C("#0f0c0b"))]:
    sd.polygon([(x * w, y * h) for x, y in pts], fill=col)
glass = Image.new("RGBA", (w, h), (0, 0, 0, 0)); gd = ImageDraw.Draw(glass)   # translucent parts must be blended, not drawn
gd.rectangle([0, 0, w, U(4.6)], fill=(0, 0, 0, 120))                                              # status bar
scr.alpha_composite(glass); glass = Image.new("RGBA", (w, h), (0, 0, 0, 0)); gd = ImageDraw.Draw(glass)
for k_ in range(4): sd.rectangle([*sp(10 + k_ * 1.2, 33.4 - (k_ + 1) * .6), *sp(10.8 + k_ * 1.2, 33.4)], fill=C("#e8e8ec"))
sd.rounded_rectangle([*sp(83.5, 31.6), *sp(89.5, 33.6)], U(.4), outline=C("#e8e8ec"), width=max(1, U(.25)))
sd.rectangle([*sp(84, 32.0), *sp(88.2, 33.2)], fill=C("#e8e8ec"))
gd.polygon([(0, 0), (w * .50, 0), (w * .22, h * .74), (0, h * .74)], fill=(255, 255, 255, 20))   # reflection streak
gd.polygon([(w * .53, 0), (w * .60, 0), (w * .32, h * .74), (w * .25, h * .74)], fill=(255, 255, 255, 12))
scr.alpha_composite(glass)
m = Image.new("L", (w, h), 0); ImageDraw.Draw(m).rounded_rectangle([0, 0, w - 1, h - 1], U(.9), fill=255)
composite(scr, X0, Y0, m)
T(50, sy0 + sh * .22, "12:21", 9.5, C("#ffffff"))
T(50, sy0 + sh * .345, "Sun 27 Dec", 3.2, C("#dcdce4"))
for k_ in range(6):
    x_ = sx0 + 3.2 + k_ * 13.4
    if k_ == 0:
        grad(x_ - .5, sy1 - 15.2, x_ + 11.5, sy1 - 3.8, 2.4, [(0, C("#6aa5f0")), (1, C("#2f6fd0"))])
        grad(x_ - .5, sy1 - 15.2, x_ + 11.5, sy1 - 3.8, 2.4, [(0, C("#ffffff", 230)), (1, C("#ffffff", 150))], ring=.35)
        flat(x_ + 2.6, sy1 - 11.6, x_ + 8.4, sy1 - 7.4, .5, C("#ffffff", 235)); L((x_ + 2.9, sy1 - 11.2), (x_ + 5.5, sy1 - 9.3), C("#2f6fd0"), .4); L((x_ + 8.1, sy1 - 11.2), (x_ + 5.5, sy1 - 9.3), C("#2f6fd0"), .4)
    else:
        grad(x_, sy1 - 14.6, x_ + 11, sy1 - 4.4, 2.2, [(0, C("#39414f")), (1, C("#1e242e"))])
        grad(x_, sy1 - 14.6, x_ + 11, sy1 - 4.4, 2.2, [(0, C("#ffffff", 60)), (.4, C("#ffffff", 0))], ring=.3)
        disc(x_ + 5.5, sy1 - 9.5, 2.2, C("#aab2c0", 150))

# ---- hardware row ---------------------------------------------------------------------------------------------------
cy = 108
def hw_key(x0, x1, tint=None):
    top, bot = (C("#3a1518"), C("#1c0b0c")) if tint else (C("#2c2c31"), C("#121214"))
    grad(x0 + .4, 100, x1 - .4, 116, 3.2, [(0, top), (1, bot)])
    grad(x0 + .4, 100, x1 - .4, 116, 3.2, [(0, C("#ffffff", 80)), (.3, C("#ffffff", 8)), (1, C("#000000", 80))], ring=.35)
    grad(x0 + 1.2, 100.8, x1 - 1.2, 104.4, 2.0, [(0, C("#ffffff", 34)), (1, C("#ffffff", 0))])        # gloss
for x0, x1 in [(4, 22), (22, 40), (60, 78), (78, 96)]: hw_key(x0, x1, tint=(x0 == 78))
G = C("#c9e22e")                                                                                   # Call: handset
for p0, p1 in [((8.2, cy - 1.8), (8.2, cy + .4)), ((8.2, cy + .4), (9.8, cy + 2.2)), ((9.8, cy + 2.2), (16.2, cy + 2.2)), ((16.2, cy + 2.2), (17.8, cy + .4)), ((17.8, cy + .4), (17.8, cy - 1.8))]: L(p0, p1, G, 1.25)
dots = [(0, 0), (1, 0), (2, 0.35), (0, 1), (1, 1), (2, 1.35), (1, 2), (0, 2), (2, 2.35)]
for i_, (gx, gy) in enumerate(dots):                                                               # Menu: the dot-matrix mark
    flat(27 + gx * 1.7, cy - 2.7 + gy * 1.7, 27 + gx * 1.7 + 1.25, cy - 2.7 + gy * 1.7 + 1.25, .25, WHITE)
# trackpad: chrome ring around an optical lens
grad(43, cy - 7, 57, cy + 7, 3.8, CHROME)
grad(43.9, cy - 6.1, 56.1, cy + 6.1, 3.0, [(0, C("#2a2a30")), (1, C("#0a0a0c"))])
grad(44.8, cy - 5.2, 55.2, cy + 5.2, 2.4, [(0, C("#202026")), (.5, C("#0b0b0d")), (1, C("#050506"))])
grad(46.2, cy - 4.4, 53.8, cy - 1.0, 1.8, [(0, C("#ffffff", 70)), (1, C("#ffffff", 4))])             # lens glint
disc(50, cy + 1.2, 2.2, C("#1c2230", 90))
for p0, p1 in [((-3.5, -1), (2.5, -1)), ((2.5, -1), (4, .5)), ((4, .5), (2.5, 2.2)), ((2.5, 2.2), (-1.5, 2.2)), ((-3.5, -1), (-1.8, -2.6)), ((-3.5, -1), (-1.8, .6))]:
    L((69 + p0[0], cy + p0[1]), (69 + p1[0], cy + p1[1]), WHITE, 1.0)                              # Back
RD = C("#f03232")                                                                                  # End
for p0, p1 in [((-4.8, -.2), (-4.8, -2.1)), ((-4.8, -2.1), (-3.2, -3.4)), ((-3.2, -3.4), (3.2, -3.4)), ((3.2, -3.4), (4.8, -2.1)), ((4.8, -2.1), (4.8, -.2))]:
    L((87 + p0[0], cy + p0[1]), (87 + p1[0], cy + p1[1]), RD, 1.25)
cx_, cy_ = px(87, cy + 2.0); r_ = U(1.9)
d.arc([cx_ - r_, cy_ - r_, cx_ + r_, cy_ + r_], start=-60, end=240, fill=RD, width=max(1, U(.9)))
L((87, cy + .1), (87, cy + 1.7), RD, .9)

# ---- keyboard: four rows on a smile curve, each key a domed cap ---------------------------------------------------------
rows = [
 [("Q","#",1),("W","1",1),("E","2",1),("R","3",1),("T","(",1),("Y",")",1),("U","_",1),("I","-",1),("O","+",1),("P","@",1)],
 [("A","*",1),("S","4",1),("D","5",1),("F","6",1),("G","/",1),("H",":",1),("J",";",1),("K","'",1),("L",'"',1),("DEL","",1)],
 [("alt","",1),("Z","7",1),("X","8",1),("C","9",1),("V","?",1),("B","!",1),("N",",",1),("M",".",1),("$","",1),("ENTER","",1)],
 [("SHL","",1.3),("0","",1),("space","",3.2),("sym","",1.2),("SHR","",1.3)],
]
col = 89.6 / 10
def curve(cx): return 1.3 * (1 - ((cx - 50) / 45) ** 2)
def Sk(pts, x0, y0, fill, w):
    for q0, q1 in zip(pts, pts[1:]): L((x0 + q0[0], y0 + q0[1]), (x0 + q1[0], y0 + q1[1]), fill, w)
for ri, row in enumerate(rows):
    y0 = 121 + ri * 12.8
    pts = [px(5 + k * 7.5, y0 - .9 + curve(5 + k * 7.5)) for k in range(13)]
    d.line(pts, fill=C("#6b6c74"), width=max(1, U(.85)))                                           # chrome ridge above each row
    d.line([(a, b - U(.55)) for a, b in pts], fill=C("#b4b5bd", 150), width=max(1, U(.3)))
    d.line([(a, b + U(.75)) for a, b in pts], fill=C("#000000", 200), width=max(1, U(.55)))
    x = 5.2 + (col if ri == 3 else 0)
    for main, sec, wd in row:
        kw = col * wd - .9; cx = x + kw / 2; y = y0 + curve(cx)
        flat(x - .5, y - .2, x + kw + .5, y + 11.6, 2.8, C("#000000", 170))                        # shade in the gaps between caps
        grad(x, y, x + kw, y + 11, 2.5, [(0, C("#202024")), (1, C("#060607"))])                    # key body with a darker lower edge
        grad(x, y, x + kw, y + 11, 2.5, [(0, C("#a8a9b2", 170)), (.25, C("#6a6b73", 40)), (.6, C("#6a6b73", 0)), (1, C("#6a6b73", 38))], ring=.32)  # rim glint
        grad(x + .7, y + .55, x + kw - .7, y + 9.0, 2.1, [(0, C("#45454c")), (.4, C("#2b2b30")), (1, C("#18181b"))])  # domed cap
        grad(x + 1.6, y + .95, x + kw - 1.6, y + 2.9, 1.0, [(0, C("#ffffff", 70)), (1, C("#ffffff", 4))])  # cap highlight
        if main == "ENTER":
            Sk([(2.4,-2.4),(2.4,.6),(-2.4,.6)], cx, y + 5.6, WHITE, .75); Sk([(-1,-.6),(-2.4,.6),(-1,1.8)], cx, y + 5.6, WHITE, .75)
        elif main in ("SHL", "SHR"):
            ax, tx = (-3.6, 1.2) if main == "SHL" else (3.6, -1.2)
            Sk([(0,3.6),(0,-.6)], cx + ax, y + 5.6, WHITE, .75); Sk([(-1.2,.6),(0,-.6),(1.2,.6)], cx + ax, y + 5.6, WHITE, .75)
            T(cx + tx, y + 6.2, "aA", 3.4, WHITE)
        elif main == "DEL":
            T(cx, y + 3.8, "del", 3.0, WHITE)
            Sk([(2.6,0),(-2.6,0)], cx, y + 7.8, WHITE, .65); Sk([(-1.4,-1.1),(-2.6,0),(-1.4,1.1)], cx, y + 7.8, WHITE, .65)
        elif len(main) > 1:
            T(cx, y + 5.6, main, 3.4, WHITE)
        else:
            T(cx + 1.3, y + 6.9, main, 4.6, WHITE)
            if sec: T(x + .9, y + .9, sec, 3.2, DIM, anchor="la")
            if main == "$":
                Sk([(0,-.8),(1.2,-.8),(2.6,-1.8),(2.6,1.8),(1.2,.8),(0,.8),(0,-.8)], x + kw - 5.4, y + 3.0, DIM, .5)
        x += col * wd

# ---- export -------------------------------------------------------------------------------------------------------------
im = im.resize((1024, 1024), Image.LANCZOS)
os.makedirs("icon.iconset", exist_ok=True)
for sz in (16, 32, 128, 256, 512):
    im.resize((sz, sz), Image.LANCZOS).save(f"icon.iconset/icon_{sz}x{sz}.png")
    im.resize((sz * 2, sz * 2), Image.LANCZOS).save(f"icon.iconset/icon_{sz}x{sz}@2x.png")
subprocess.run(["iconutil", "-c", "icns", "icon.iconset", "-o", "icon.icns"], check=True)
shutil.rmtree("icon.iconset")
os.makedirs("docs", exist_ok=True)
im.save("docs/icon.png")
im.save("icon-preview.png")

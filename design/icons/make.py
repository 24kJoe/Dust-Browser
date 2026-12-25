"""Makes crates/browser/ui/icons.ttf out of icons.txt. Only Python itself is needed:  python design/icons/make.py

The characters are those of Windows' own icon font, so one that is not drawn here still shows, in Windows' look."""
import math, re, struct, sys
from pathlib import Path

HERE = Path(__file__).parent
EM, LINE, GROW = 1200, 1.8, 1.12   # units, width of a line, and how far a drawing fills its field
UP, DOWN = 1020, -180              # the middle of a drawing is as high as the middle of a capital letter
FINE = 0.05                        # how far a curve may be from the lines that stand for it


def arc(x1, y1, rx, ry, turn, large, sweep, x2, y2):
    """The end points and radii of SVG, as points on the arc."""
    if (x1, y1) == (x2, y2):
        return []
    if not rx or not ry:
        return [(x2, y2)]
    rx, ry, t = abs(rx), abs(ry), math.radians(turn)
    c, s = math.cos(t), math.sin(t)
    dx, dy = (x1 - x2) / 2, (y1 - y2) / 2
    x, y = c * dx + s * dy, -s * dx + c * dy
    over = (x / rx) ** 2 + (y / ry) ** 2
    if over > 1:
        rx, ry = rx * math.sqrt(over), ry * math.sqrt(over)
    below = (rx * y) ** 2 + (ry * x) ** 2
    k = math.sqrt(max(0, (rx * ry) ** 2 - below) / below) * (-1 if large == sweep else 1)
    cx, cy = k * rx * y / ry, -k * ry * x / rx
    mx, my = c * cx - s * cy + (x1 + x2) / 2, s * cx + c * cy + (y1 + y2) / 2
    a = math.atan2((y - cy) / ry, (x - cx) / rx)
    b = math.atan2((-y - cy) / ry, (-x - cx) / rx) - a
    if sweep and b < 0:
        b += 2 * math.pi
    if not sweep and b > 0:
        b -= 2 * math.pi
    n = steps(max(rx, ry), abs(b))
    out = []
    for i in range(1, n + 1):
        u = a + b * i / n
        px, py = rx * math.cos(u), ry * math.sin(u)
        out.append((c * px - s * py + mx, s * px + c * py + my))
    return out


def steps(radius, angle):
    return max(1, math.ceil(angle / (2 * math.acos(max(0, 1 - FINE / max(radius, FINE))))))


def path(d):
    """Each part of a path as points, and whether it is closed."""
    tokens = re.findall(r"[A-Za-z]|[-+]?(?:\d+\.\d*|\.\d+|\d+)", d)
    parts, points, at, x, y, cmd, last = [], [], 0, 0.0, 0.0, "", None

    def number():
        nonlocal at
        at += 1
        return float(tokens[at - 1])

    def flag():
        # The two flags of an arc may be written without anything after them, as in "0 01 2".
        nonlocal at
        token = tokens[at]
        if len(token) > 1:
            tokens[at] = token[1:]
            return token[0] == "1"
        at += 1
        return token == "1"

    while at < len(tokens):
        if tokens[at].isalpha():
            cmd = tokens[at]
            at += 1
            if cmd in "zZ":
                parts.append((points, True))
                x, y = points[0]
                points = [(x, y)]
                continue
        own, (ox, oy) = cmd.upper(), (x, y) if cmd.islower() else (0, 0)
        ctrl = None
        if own == "M":
            if len(points) > 1:
                parts.append((points, False))
            x, y = number() + ox, number() + oy
            points, cmd = [(x, y)], "l" if cmd == "m" else "L"
        elif own == "L":
            x, y = number() + ox, number() + oy
            points.append((x, y))
        elif own == "H":
            x = number() + ox
            points.append((x, y))
        elif own == "V":
            y = number() + oy
            points.append((x, y))
        elif own in "CS":
            a = (number() + ox, number() + oy) if own == "C" else (2 * x - last[0], 2 * y - last[1]) if last else (x, y)
            ctrl = number() + ox, number() + oy
            e = number() + ox, number() + oy
            for i in range(1, 11):
                t, u = i / 10, 1 - i / 10
                points.append(tuple(u ** 3 * p + 3 * u * u * t * q + 3 * u * t * t * r + t ** 3 * s for p, q, r, s in zip((x, y), a, ctrl, e)))
            x, y = e
        elif own == "A":
            rx, ry, turn, large, sweep = number(), number(), number(), flag(), flag()
            e = number() + ox, number() + oy
            points += arc(x, y, rx, ry, turn, large, sweep, *e)
            x, y = e
        else:
            raise ValueError(f"{cmd} in {d}")
        last = ctrl
    if len(points) > 1:
        parts.append((points, False))
    return parts


def shape(text):
    kind, *rest = text.split()
    if kind == "c":
        x, y, r = map(float, rest)
        return path(f"M{x - r} {y}A{r} {r} 0 1 1 {x + r} {y}A{r} {r} 0 1 1 {x - r} {y}z")
    if kind == "r":
        x, y, w, h, r = map(float, rest)
        return path(f"M{x + r} {y}H{x + w - r}A{r} {r} 0 0 1 {x + w} {y + r}V{y + h - r}A{r} {r} 0 0 1 {x + w - r} {y + h}H{x + r}A{r} {r} 0 0 1 {x} {y + h - r}V{y + r}A{r} {r} 0 0 1 {x + r} {y}z")
    return path(text)


def area(points):
    return sum(a[0] * b[1] - b[0] * a[1] for a, b in zip(points, points[1:] + points[:1])) / 2


def around(points, closed):
    """A line of some width with round corners and ends: one long pill for each piece. They lie over each other, and all run the same way."""
    r = LINE / 2
    pairs = list(zip(points, points[1:] + points[:1] if closed else points[1:]))
    for (x1, y1), (x2, y2) in pairs:
        far = math.hypot(x2 - x1, y2 - y1)
        if far < 1e-6:
            continue
        a = math.atan2(y2 - y1, x2 - x1)
        n = 6
        yield [(x2 + r * math.cos(a - math.pi / 2 + math.pi * i / n), y2 + r * math.sin(a - math.pi / 2 + math.pi * i / n)) for i in range(n + 1)] + \
              [(x1 + r * math.cos(a + math.pi / 2 + math.pi * i / n), y1 + r * math.sin(a + math.pi / 2 + math.pi * i / n)) for i in range(n + 1)]


def outlines(line):
    out = []
    for part in line:
        filled = part.startswith("fill ")
        for points, closed in shape(part.removeprefix("fill ")):
            points = [p for i, p in enumerate(points) if not i or math.dist(p, points[i - 1]) > 1e-6]
            if closed and math.dist(points[0], points[-1]) < 1e-6:
                points.pop()
            if filled:
                out.append(points)
            out += around(points, closed)
    whole = []
    for points in out:
        # Down is up in fonts.
        own = [(round(((x - 12) * GROW + 12) * EM / 24), round(UP - ((y - 12) * GROW + 12) * EM / 24)) for x, y in points]
        own = [p for i, p in enumerate(own) if p != own[i - 1]]
        if len(own) > 2 and area(own):
            whole.append(own if area(own) < 0 else own[::-1])
    return whole


def glyph(contours):
    if not contours:
        return b""
    flat = [p for c in contours for p in c]
    xs, ys = [p[0] for p in flat], [p[1] for p in flat]
    data = struct.pack(">hhhhh", len(contours), min(xs), min(ys), max(xs), max(ys))
    end = -1
    for c in contours:
        end += len(c)
        data += struct.pack(">H", end)
    data += struct.pack(">H", 0)
    flags, dx, dy, x, y = bytearray(), b"", b"", 0, 0
    for i, (px, py) in enumerate(flat):
        flag = 1 | (0x40 if not i else 0)   # on the outline; the first one says that outlines lie over each other
        for step, short, same in ((px - x, 2, 16), (py - y, 4, 32)):
            if not step:
                flag, piece = flag | same, b""
            elif abs(step) < 256:
                flag, piece = flag | short | (same if step > 0 else 0), bytes([abs(step)])
            else:
                piece = struct.pack(">h", step)
            if short == 2:
                dx += piece
            else:
                dy += piece
        flags.append(flag)
        x, y = px, py
    data += bytes(flags) + dx + dy
    return data + b"\0" * (-len(data) % 4)


def build(drawn):
    codes = sorted(drawn)
    glyphs = [b""] + [glyph(outlines(drawn[c])) for c in codes]
    contours = [[]] + [outlines(drawn[c]) for c in codes]
    count = len(glyphs)
    boxes = [(min(p[0] for c in g for p in c), min(p[1] for c in g for p in c), max(p[0] for c in g for p in c), max(p[1] for c in g for p in c)) for g in contours if g]
    box = min(b[0] for b in boxes), min(b[1] for b in boxes), max(b[2] for b in boxes), max(b[3] for b in boxes)
    loca, at = b"", 0
    for g in glyphs:
        loca += struct.pack(">L", at)
        at += len(g)
    loca += struct.pack(">L", at)
    # One segment for each run of characters.
    runs = []
    for i, c in enumerate(codes):
        if runs and runs[-1][1] == c - 1:
            runs[-1][1] = c
        else:
            runs.append([c, c, i + 1])
    runs.append([0xFFFF, 0xFFFF, 0])
    n = len(runs)
    power = 2 ** int(math.log2(n))
    sub = struct.pack(">HHHH", n * 2, power * 2, int(math.log2(power)), (n - power) * 2)
    sub += b"".join(struct.pack(">H", r[1]) for r in runs) + b"\0\0" + b"".join(struct.pack(">H", r[0]) for r in runs)
    sub += b"".join(struct.pack(">H", (r[2] - r[0]) % 65536 if r[2] else 1) for r in runs) + b"\0\0" * n
    cmap = struct.pack(">HHHHL", 0, 1, 3, 1, 12) + struct.pack(">HHH", 4, len(sub) + 6, 0) + sub
    names = {1: "Dust Icons", 2: "Regular", 3: "Dust Icons 1", 4: "Dust Icons", 5: "Version 1.0", 6: "DustIcons", 13: "Based in part on Lucide, ISC License, Copyright (c) Lucide Contributors"}
    texts, records = b"", b""
    for key, text in names.items():
        raw = text.encode("utf-16-be")
        records += struct.pack(">HHHHHH", 3, 1, 0x409, key, len(raw), len(texts))
        texts += raw
    widest = max(sum(map(len, g)) for g in contours)
    tables = {
        b"OS/2": struct.pack(">HhHHHhhhhhhhhhhh10sLLLL4sHHHhhhHHLLhhHHH", 4, EM, 400, 5, 0, 600, 600, 0, 0, 600, 600, 0, 0, 60, 300, 0, b"\0" * 10, 0, 1 << 28, 0, 0, b"DUST", 0x40, codes[0], codes[-1], UP, DOWN, 0, 1200, 300, 1, 0, 600, 840, 0, 32, 1),
        b"cmap": cmap, b"glyf": b"".join(glyphs),
        b"head": struct.pack(">LLLLHHQQhhhhHHhhh", 0x10000, 0x10000, 0, 0x5F0F3CF5, 3, EM, 3800000000, 3800000000, *box, 0, 8, 2, 1, 0),
        b"hhea": struct.pack(">LhhhHhhhhhhhhhhhH", 0x10000, UP, DOWN, 0, EM, box[0], EM - box[2], box[2], 1, 0, 0, 0, 0, 0, 0, 0, count),
        b"hmtx": b"".join(struct.pack(">Hh", EM, min((p[0] for c in g for p in c), default=0)) for g in contours),
        b"loca": loca,
        b"maxp": struct.pack(">LHHHHHHHHHHHHHH", 0x10000, count, widest, max(map(len, contours)), 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0),
        b"name": struct.pack(">HHH", 0, len(names), 6 + len(records)) + records + texts,
        b"post": struct.pack(">LLhhLLLLL", 0x30000, 0, -100, 50, 1, 0, 0, 0, 0),
    }

    def total(data):
        data += b"\0" * (-len(data) % 4)
        return sum(struct.unpack(f">{len(data) // 4}L", data)) % 2 ** 32

    power = 2 ** int(math.log2(len(tables)))
    head = struct.pack(">LHHHH", 0x10000, len(tables), power * 16, int(math.log2(power)), (len(tables) - power) * 16)
    at, index, body = 12 + 16 * len(tables), b"", b""
    where = 0
    for tag, data in sorted(tables.items()):
        if tag == b"head":
            where = at + len(body) + 8
        index += struct.pack(">4sLLL", tag, total(data), at + len(body), len(data))
        body += data + b"\0" * (-len(data) % 4)
    font = bytearray(head + index + body)
    font[where:where + 4] = struct.pack(">L", (0xB1B0AFBA - total(bytes(font))) % 2 ** 32)
    return bytes(font)


drawn = {}
for text in (HERE / "icons.txt").read_text("utf-8").splitlines():
    if text and not text.startswith("#"):
        head, *parts = [p.strip() for p in text.split(" | ")]
        code = int(head.split()[0], 16)
        assert code not in drawn, head
        try:
            drawn[code] = parts
            outlines(parts)
        except Exception as e:
            sys.exit(f"{head}: {e!r}")
font = build(drawn)
(HERE / "../../crates/browser/ui/icons.ttf").write_bytes(font)
print(len(drawn), "icons,", len(font), "bytes")

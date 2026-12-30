#!/usr/bin/env python3
"""Draws the glass pictures on the README that show live figures.

    draw.py cards OUT            stats, calendar and contributors, light and dark
    draw.py badge LABEL VALUE OUT   one badge, light and dark (OUT-light.svg, OUT-dark.svg)

The figures come from the git history in the current folder and from GitHub's REST API.
Nothing is estimated: a figure that is zero or can't be read gets no tile.
Needs Python 3.9 or later and nothing else. Letters are drawn as outlines from glyphs.json,
because GitHub shows these pictures without loading any font.
"""
import base64, collections, datetime as dt, html, json, os, pathlib, random, subprocess, sys, urllib.request

HERE = pathlib.Path(__file__).parent
FONT = json.loads((HERE / "glyphs.json").read_text(encoding="utf-8"))
WEEKS = 26          # columns in the calendar
STEPS = (1, 2, 5, 10)  # commits in a day needed for each of the four shades

DARK = dict(
    scene=("#080a28", "#14185a"), glow=("#2ad8f2", "#2f7bff", "#3bff8f"), glow_op=.55,
    ramp=("#16348c", "#1d50b8", "#2f74dc", "#4c9bf2", "#8cc6ff", "#e6f5ff"), band_op=(.16, .6),
    tint=("#0c1038", .62, .40), shine=(.95, .10, .55), top=.22, shadow=.55, edge="#ffffff",
    ink="#ffffff", sub="#c3cdf2", up=("#c9ff9e", "#22d30a"), dn=("#ecc8ff", "#8a3fd6"), line="#f2f6ff",
    cell="#ffffff", cell_op=.09, day=("#1a6f9c", "#1fa3c9", "#2ad8f2", "#c4fbff"), ring="#ffffff",
)
LIGHT = dict(
    scene=("#d3e9f8", "#b4d6f0"), glow=("#38c9ec", "#5aa2ff", "#5fe8a0"), glow_op=.55,
    ramp=("#9fcbea", "#7fb6e2", "#5a9ad6", "#3a7cc4", "#235fae", "#14418a"), band_op=(.14, .46),
    tint=("#ffffff", .66, .46), shine=(1, .35, .9), top=.65, shadow=.22, edge="#ffffff",
    ink="#101238", sub="#37416f", up=("#7be85a", "#149a05"), dn=("#d49cff", "#7a2fc4"), line="#14163f",
    cell="#14365e", cell_op=.08, day=("#8ccfe9", "#3fa9d4", "#0f79ab", "#0a4470"), ring="#101238",
)


# ---------- letters ----------

def width(s, size, weight=600, track=0):
    g, k = FONT["weights"][str(weight)], size / FONT["unitsPerEm"]
    return sum(g.get(c, g["?"])[0] * k + track for c in s) - track if s else 0


def text(s, x, y, size, fill, weight=600, anchor="start", track=0):
    g, k = FONT["weights"][str(weight)], size / FONT["unitsPerEm"]
    x -= {"start": 0, "middle": .5, "end": 1}[anchor] * width(s, size, weight, track)
    out = []
    for c in s:
        adv, path = g.get(c, g["?"])
        if path:
            out.append(f'<path transform="translate({x:.1f} {y:.1f}) scale({k:.4f} -{k:.4f})" d="{path}"/>')
        x += adv * k + track
    return f'<g fill="{fill}">{"".join(out)}</g>'


# ---------- glass ----------

def rect(x, y, w, h, r, attrs=""):
    return f'<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="{r}" {attrs}/>'


def ring(x, y, w, h, r, t):
    """The rim of a pane as one path: outer edge, then inner edge."""
    def box(x, y, w, h, r):
        return (f"M{x+r} {y}H{x+w-r}A{r} {r} 0 0 1 {x+w} {y+r}V{y+h-r}A{r} {r} 0 0 1 {x+w-r} {y+h}"
                f"H{x+r}A{r} {r} 0 0 1 {x} {y+h-r}V{y+r}A{r} {r} 0 0 1 {x+r} {y}Z")
    return box(x, y, w, h, r) + box(x + t, y + t, w - 2 * t, h - 2 * t, max(r - t, 1))


def bands(w, h, seed, p, step=13, left=0):
    """The backdrop: resting orders in an order book, one row per price, brighter where more is waiting."""
    rnd, out, y = random.Random(seed), [], 2
    while y < h:
        wall, base = rnd.random(), .72 * rnd.random() ** 2.4
        cuts = sorted([0, 1] + [rnd.uniform(.05, .97) for _ in range(rnd.choice((1, 2, 2, 3)))])
        for a, b in zip(cuts, cuts[1:]):
            v = max(0, base + rnd.uniform(-.2, .2))
            if wall > .94: v = .97
            elif wall > .84: v = max(v, .6 * rnd.choice((1, 1, .2)))
            if v < .08: continue
            shade = p["ramp"][min(5, int(v * 6))]
            op = p["band_op"][0] + p["band_op"][1] * v
            out.append(f'<rect x="{left+a*(w-left):.0f}" y="{y}" width="{(b-a)*(w-left):.0f}" height="{step-5}" rx="{(step-5)/2}" fill="{shade}" opacity="{op:.2f}"/>')
        y += step
    return "".join(out)


def trades(spots, p):
    """Trades as balls, the way the app draws them: green for buyers, violet for sellers."""
    d = "".join(f'<radialGradient id="{k}" cx=".34" cy=".28" r=".85"><stop stop-color="{p[k][0]}"/><stop offset="1" stop-color="{p[k][1]}"/></radialGradient>' for k in ("up", "dn"))
    return d + "".join(f'<circle cx="{x}" cy="{y}" r="{r}" fill="url(#{k})"/>' for x, y, r, k in spots)


def scene(w, h, seed, p, extra="", radius=30, step=13):
    """Everything behind the glass, kept once in the file and reused by each pane."""
    a, b, c = p["glow"]
    return (
        f'<linearGradient id="bg" x1="0" y1="0" x2="1" y2="1"><stop stop-color="{p["scene"][0]}"/><stop offset="1" stop-color="{p["scene"][1]}"/></linearGradient>'
        + "".join(f'<radialGradient id="g{i}"><stop stop-color="{k}" stop-opacity="{p["glow_op"]}"/><stop offset="1" stop-color="{k}" stop-opacity="0"/></radialGradient>' for i, k in enumerate((a, b, c)))
        + f'<g id="scene"><rect width="{w}" height="{h}" fill="url(#bg)"/>{bands(w, h, seed, p, step)}'
        f'<ellipse cx="{w*.12:.0f}" cy="{h*.1:.0f}" rx="{w*.34:.0f}" ry="{h*.95:.0f}" fill="url(#g0)"/>'
        f'<ellipse cx="{w*.9:.0f}" cy="{h*.95:.0f}" rx="{w*.36:.0f}" ry="{h*.95:.0f}" fill="url(#g1)"/>'
        f'<ellipse cx="{w*.62:.0f}" cy="{h*-.05:.0f}" rx="{w*.2:.0f}" ry="{h*.55:.0f}" fill="url(#g2)"/>{extra}</g>'
        f'<clipPath id="frame">{rect(0, 0, w, h, radius)}</clipPath>'
    )


def common(p):
    t, hi, mid, lo = p["tint"], *p["shine"]
    return (
        f'<linearGradient id="tint" x1="0" y1="0" x2="0" y2="1"><stop stop-color="{t[0]}" stop-opacity="{t[1]}"/><stop offset="1" stop-color="{t[0]}" stop-opacity="{t[2]}"/></linearGradient>'
        f'<linearGradient id="shine" x1="0" y1="0" x2="1" y2="1"><stop stop-color="{p["edge"]}" stop-opacity="{hi}"/><stop offset=".32" stop-color="{p["edge"]}" stop-opacity="{mid}"/>'
        f'<stop offset=".7" stop-color="{p["edge"]}" stop-opacity="{mid}"/><stop offset="1" stop-color="{p["edge"]}" stop-opacity="{lo}"/></linearGradient>'
        f'<linearGradient id="top" x1="0" y1="0" x2="0" y2="1"><stop stop-color="#fff" stop-opacity="{p["top"]}"/><stop offset="1" stop-color="#fff" stop-opacity="0"/></linearGradient>'
        '<filter id="drop" x="-20%" y="-30%" width="140%" height="180%"><feGaussianBlur stdDeviation="11"/></filter>'
    )


def pane(n, x, y, w, h, r, p, lens=14):
    """One sheet of glass over the scene. Its middle blurs what is behind it and its rim bends it, as a thick edge does."""
    cx, cy = x + w / 2, y + h / 2
    # The rim shows the scene squeezed towards the middle, so lines bend where they meet the glass.
    sx, sy = 1 - 3.2 * lens / w, 1 - 3.2 * lens / h
    bend = f'translate({cx*(1-sx):.1f} {cy*(1-sy):.1f}) scale({sx:.4f} {sy:.4f})'
    return (
        f'<clipPath id="p{n}">{rect(x, y, w, h, r)}</clipPath><clipPath id="r{n}"><path clip-rule="evenodd" d="{ring(x, y, w, h, r, lens)}"/></clipPath>'
        f'<filter id="s{n}" filterUnits="userSpaceOnUse" x="{x-28:.0f}" y="{y-28:.0f}" width="{w+56:.0f}" height="{h+56:.0f}"><feGaussianBlur stdDeviation="9"/></filter>'
        + rect(x + 4, y + 12, w - 8, h - 4, r, f'fill="#04061c" opacity="{p["shadow"]}" filter="url(#drop)"')
        + f'<g clip-path="url(#p{n})"><use href="#scene" filter="url(#s{n})"/>{rect(x, y, w, h, r, "fill=" + chr(34) + "url(#tint)" + chr(34))}'
        f'<g clip-path="url(#r{n})"><use href="#scene" transform="{bend}" opacity=".62"/></g>'
        f'{rect(x, y, w, min(h * .46, 90), r, "fill=" + chr(34) + "url(#top)" + chr(34) + " opacity=" + chr(34) + ".55" + chr(34))}</g>'
        + rect(x + .8, y + .8, w - 1.6, h - 1.6, r - .8, 'fill="none" stroke="url(#shine)" stroke-width="1.6"')
        + rect(x + lens, y + lens, w - 2 * lens, h - 2 * lens, max(r - lens, 1), f'fill="none" stroke="{p["edge"]}" stroke-opacity=".10" stroke-width="1"')
    )


def svg(w, h, label, defs, body):
    return (f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {w} {h}" width="{w}" height="{h}" role="img" aria-label="{html.escape(label, quote=True)}">'
            f'<defs>{defs}</defs>{body}</svg>\n')


# ---------- badge ----------

def badge(label, value, p):
    """A small glass pill. It has no scene of its own, so it takes on the color of the page."""
    dark, h, size = p is DARK, 40, 19
    a, b = width(label, size, 500), width(value, size, 700)
    w = round(20 + a + 10 + b + 20)
    glass = ("#24306f", "#10143f") if dark else ("#ffffff", "#cfe6f5")
    defs = (
        f'<linearGradient id="f" x1="0" y1="0" x2="0" y2="1"><stop stop-color="{glass[0]}"/><stop offset="1" stop-color="{glass[1]}"/></linearGradient>'
        f'<radialGradient id="c" cx=".88" cy="1.1" r=".75"><stop stop-color="{"#2ad8f2" if dark else "#25b9de"}" stop-opacity="{.75 if dark else .5}"/><stop offset="1" stop-color="#2ad8f2" stop-opacity="0"/></radialGradient>'
        f'<radialGradient id="v" cx=".08" cy="-.1" r=".7"><stop stop-color="{"#4f7bff" if dark else "#7aa8ff"}" stop-opacity="{.6 if dark else .35}"/><stop offset="1" stop-color="#4f7bff" stop-opacity="0"/></radialGradient>'
        f'<linearGradient id="s" x1="0" y1="0" x2="0" y2="1"><stop stop-color="#fff" stop-opacity="{.42 if dark else .95}"/><stop offset="1" stop-color="#fff" stop-opacity="{.02 if dark else .25}"/></linearGradient>'
        f'<linearGradient id="e" x1="0" y1="0" x2="1" y2="1"><stop stop-color="{"#fff" if dark else "#7fb4d6"}" stop-opacity=".95"/><stop offset=".4" stop-color="{"#fff" if dark else "#7fb4d6"}" stop-opacity="{.22 if dark else .55}"/><stop offset="1" stop-color="{"#9ff3ff" if dark else "#3b8fbd"}" stop-opacity=".85"/></linearGradient>'
    )
    body = (rect(1, 1, w - 2, h - 2, 19, 'fill="url(#f)"') + rect(1, 1, w - 2, h - 2, 19, 'fill="url(#v)"') + rect(1, 1, w - 2, h - 2, 19, 'fill="url(#c)"')
            + rect(6, 3.5, w - 12, 14, 7, 'fill="url(#s)"') + rect(1, 1, w - 2, h - 2, 19, 'fill="none" stroke="url(#e)" stroke-width="1.5"')
            + text(label, 20, 26.6, size, p["sub"], 500) + text(value, 20 + a + 10, 26.6, size, p["ink"], 700))
    return svg(w, h, f"{label}: {value}", defs, body)


# ---------- figures ----------

def api(path):
    base = os.environ.get("GITHUB_API_URL", "https://api.github.com")
    req = urllib.request.Request(base + path, headers={"Accept": "application/vnd.github+json"})
    if os.environ.get("GITHUB_TOKEN"):
        req.add_header("Authorization", "Bearer " + os.environ["GITHUB_TOKEN"])
    try:
        with urllib.request.urlopen(req, timeout=30) as r:
            return json.loads(r.read() or b"null")
    except (OSError, ValueError) as e:
        print(f"no answer for {path}: {e}", file=sys.stderr)


def picture(url):
    try:
        with urllib.request.urlopen(url + ("&" if "?" in url else "?") + "s=96", timeout=30) as r:
            kind, data = r.headers.get_content_type(), r.read(60_000)
        if kind in ("image/png", "image/jpeg") and len(data) < 60_000:
            return f"data:{kind};base64,{base64.b64encode(data).decode()}"
    except (OSError, ValueError):
        pass


def figures():
    """Commits come from git, the rest from GitHub. Automated accounts are left out of both."""
    log = subprocess.run(["git", "log", "--format=%at%x09%ae%x09%an"], capture_output=True, text=True, check=True).stdout
    rows = [r.split("\t", 2) for r in log.splitlines()]
    rows = [r for r in rows if not r[2].endswith("[bot]")]
    days = collections.Counter(dt.datetime.fromtimestamp(int(r[0]), dt.timezone.utc).date() for r in rows)

    slug = os.environ.get("GITHUB_REPOSITORY", "")
    repo = (slug and api(f"/repos/{slug}")) or {}
    releases = (slug and api(f"/repos/{slug}/releases?per_page=100")) or []
    people, page = [], 1
    while slug:
        got = api(f"/repos/{slug}/contributors?per_page=100&page={page}") or []
        people += [c for c in got if c.get("type") == "User"]
        if len(got) < 100: break
        page += 1
    faces = [(c["login"][0].upper(), c.get("avatar_url")) for c in people]
    if not faces:  # GitHub hasn't linked any commit to an account yet
        faces = [(name[:1].upper() or "?", None) for name in {r[1]: r[2] for r in rows}.values()]
    public = [r for r in releases if not r.get("draft")]
    return dict(
        days=days, commits=len(rows), faces=faces,
        stars=repo.get("stargazers_count", 0), forks=repo.get("forks_count", 0),
        release=public[0]["tag_name"] if public else None,
        downloads=sum(a.get("download_count", 0) for r in public for a in r.get("assets", [])),
    )


def short(n):
    return f"{n:,}" if n < 10_000 else f"{n/1000:.1f}k".replace(".0k", "k") if n < 1_000_000 else f"{n/1e6:.1f}M"


# ---------- cards ----------

W, PAD = 960, 22


def stats_card(f, p):
    tiles = [("Commit" if f["commits"] == 1 else "Commits", short(f["commits"]))]
    if f["release"]: tiles.append(("Latest release", f["release"]))
    for one, many, n in (("Star", "Stars", f["stars"]), ("Download", "Downloads", f["downloads"]), ("Fork", "Forks", f["forks"])):
        if n: tiles.append((one if n == 1 else many, short(n)))
    h, gap = 196, 16
    w = (W - 2 * PAD - gap * (len(tiles) - 1)) / len(tiles)
    body = f'<g clip-path="url(#frame)"><use href="#scene"/>'
    for i, (name, value) in enumerate(tiles):
        x = PAD + i * (w + gap)
        size = min(66, 66 * (w - 44) / max(width(value, 66, 700), 1))
        label = min(27, 27 * (w - 36) / width(name, 27, 500))
        body += pane(i, round(x, 1), PAD, round(w, 1), h - 2 * PAD, 26, p, 10)
        body += text(value, x + w / 2, PAD + 82, size, p["ink"], 700, "middle") + text(name, x + w / 2, PAD + 123, label, p["sub"], 500, "middle")
    return svg(W, h, ", ".join(f"{n}: {v}" for n, v in tiles), common(p) + scene(W, h, 4, p, trades([(24, 150, 17, "up"), (934, 40, 21, "dn"), (950, 168, 9, "up"), (330, 186, 8, "dn")], p)), body + "</g>")


def calendar_card(f, p, today):
    first = today - dt.timedelta(days=(today.weekday() + 1) % 7, weeks=WEEKS - 1)  # columns start on Sunday
    total = sum(n for d, n in f["days"].items() if first <= d <= today)
    cell, step, left, top = 25, 30.2, PAD + 98, PAD + 132
    h = 412
    body = f'<g clip-path="url(#frame)"><use href="#scene"/>' + pane(0, PAD, PAD, W - 2 * PAD, h - 2 * PAD, 30, p)
    head = f"{total:,}"
    body += text(head, PAD + 36, PAD + 72, 56, p["ink"], 700)
    body += text(f"{'commit' if total == 1 else 'commits'} in the last {WEEKS} weeks", PAD + 36 + width(head, 56, 700) + 14, PAD + 72, 31, p["sub"], 500)
    month = None
    for c in range(WEEKS):
        for r in range(7):
            d = first + dt.timedelta(days=c * 7 + r)
            if d > today: break
            x, y = left + c * step, top + r * step
            n = f["days"].get(d, 0)
            level = sum(n >= s for s in STEPS)
            fill = f'fill="{p["day"][level-1]}"' if level else f'fill="{p["cell"]}" fill-opacity="{p["cell_op"]}"'
            body += rect(f"{x:.1f}", f"{y:.1f}", cell, cell, 7, fill)
            if level: body += rect(f"{x+3:.1f}", f"{y+2.4:.1f}", cell - 6, 9, 4.5, 'fill="url(#top)"')
            body += rect(f"{x+.6:.1f}", f"{y+.6:.1f}", cell - 1.2, cell - 1.2, 6.4, f'fill="none" stroke="{p["edge"]}" stroke-opacity="{.5 if level else .16}" stroke-width="1.1"')
            if d == today: body += rect(f"{x-2.6:.1f}", f"{y-2.6:.1f}", cell + 5.2, cell + 5.2, 9.4, f'fill="none" stroke="{p["ring"]}" stroke-width="2.4"')
        m = first + dt.timedelta(days=c * 7)
        if m.month != month:
            # A label needs room for itself, so the first column only gets one when its month goes on.
            if c or (m + dt.timedelta(days=21)).month == m.month:
                body += text(m.strftime("%b"), left + c * step, top - 13, 25, p["sub"], 500)
            month = m.month
    for r, name in ((1, "Mon"), (3, "Wed"), (5, "Fri")):
        body += text(name, left - 16, top + r * step + 21, 25, p["sub"], 500, "end")
    kx, ky = W - PAD - 36, PAD + 48
    most = f"{STEPS[-1]}+"
    body += text(most, kx, ky + 22, 25, p["sub"], 500, "end")
    kx -= width(most, 25, 500) + 10 + 4 * 30 - 5
    for i, color in enumerate(p["day"]):
        body += rect(kx + i * 30, ky, cell, cell, 7, f'fill="{color}"') + rect(kx + i * 30 + 3, ky + 2.4, cell - 6, 9, 4.5, 'fill="url(#top)"')
    body += text(str(STEPS[0]), kx - 10, ky + 22, 25, p["sub"], 500, "end")
    return svg(W, h, f"Commit calendar: {total} in the last {WEEKS} weeks", common(p) + scene(W, h, 21, p, trades([(20, 318, 24, "dn"), (944, 92, 27, "up"), (934, 372, 11, "dn"), (520, 16, 12, "up"), (150, 398, 13, "up")], p)), body + "</g>")


def people_card(f, p):
    n, h, R = len(f["faces"]), 252, 42
    body = f'<g clip-path="url(#frame)"><use href="#scene"/>' + pane(0, PAD, PAD, W - 2 * PAD, h - 2 * PAD, 30, p)
    head = short(n)
    body += text(head, PAD + 38, PAD + 112, 100, p["ink"], 700) + text("contributor" if n == 1 else "contributors", PAD + 40, PAD + 160, 32, p["sub"], 500)
    left = PAD + max(38 + width(head, 100, 700), 40 + width("contributors", 32, 500)) + 48 + R
    room = max(1, int((W - PAD - 30 - R - left) / 98) + 1)
    rows = 1 if n < room else 2
    slots, r = rows * room, R if rows == 1 else 37
    shown = f["faces"][:slots] if n <= slots else f["faces"][:slots - 1]
    defs = (f'<radialGradient id="ball" cx=".34" cy=".26" r=".95"><stop stop-color="#fff" stop-opacity=".75"/><stop offset=".34" stop-color="#fff" stop-opacity=".10"/><stop offset=".8" stop-color="#04061c" stop-opacity=".05"/><stop offset="1" stop-color="#04061c" stop-opacity=".45"/></radialGradient>'
            f'<linearGradient id="fill" x1="0" y1="0" x2="1" y2="1"><stop stop-color="#2ad8f2"/><stop offset="1" stop-color="#4a3bd1"/></linearGradient><clipPath id="round"><circle r="{r}"/></clipPath>')
    for i in range(slots):
        cx, cy = left + (i % room) * 98, h / 2 + (0 if rows == 1 else (-43 if i < room else 43))
        g = f'<g transform="translate({cx:.1f} {cy:.1f})">'
        if i < len(shown):
            letter, url = shown[i]
            g += f'<circle r="{r}" fill="url(#fill)"/>' + text(letter, 0, 15, 42, "#ffffff", 700, "middle")
            data = url and picture(url)
            if data: g += f'<image href="{data}" x="{-r}" y="{-r}" width="{2*r}" height="{2*r}" clip-path="url(#round)" preserveAspectRatio="xMidYMid slice"/>'
            g += f'<circle r="{r}" fill="url(#ball)"/><circle r="{r-.8}" fill="none" stroke="#fff" stroke-opacity=".8" stroke-width="1.6"/>'
        elif i == slots - 1 and n > slots:
            g += f'<circle r="{r}" fill="{p["cell"]}" fill-opacity=".12"/><circle r="{r-.8}" fill="none" stroke="{p["edge"]}" stroke-opacity=".6" stroke-width="1.6"/>' + text("+" + short(n - len(shown)), 0, 10, 28, p["ink"], 700, "middle")
        else:  # an open place
            g += (f'<circle r="{r}" fill="{p["cell"]}" fill-opacity="{p["cell_op"]}"/><circle r="{r-1}" fill="none" stroke="{p["sub"]}" stroke-opacity=".7" stroke-width="1.8" stroke-dasharray="7 7"/>'
                  f'<path d="M-11 0H11M0 -11V11" stroke="{p["sub"]}" stroke-width="3.4" stroke-linecap="round"/>')
        body += g + "</g>"
    return svg(W, h, f"Contributors: {n}", common(p) + scene(W, h, 9, p, trades([(18, 60, 22, "up"), (944, 214, 25, "dn"), (430, 240, 11, "up"), (660, 14, 13, "dn")], p)) + defs, body + "</g>")


def main(args):
    if args[:1] == ["badge"] and len(args) == 4:
        for name, p in (("light", LIGHT), ("dark", DARK)):
            pathlib.Path(f"{args[3]}-{name}.svg").write_text(badge(args[1], args[2], p), encoding="utf-8")
    elif args[:1] == ["cards"] and len(args) == 2:
        out, f = pathlib.Path(args[1]), figures()
        today = dt.datetime.now(dt.timezone.utc).date()
        out.mkdir(parents=True, exist_ok=True)
        for name, p in (("light", LIGHT), ("dark", DARK)):
            for card, data in (("stats", stats_card(f, p)), ("calendar", calendar_card(f, p, today)), ("contributors", people_card(f, p))):
                (out / f"{card}-{name}.svg").write_text(data, encoding="utf-8")
    else:
        sys.exit(__doc__)


if __name__ == "__main__":
    main(sys.argv[1:])

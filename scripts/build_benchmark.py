"""Turn docs/benchmark.json into the benchmark docs, chart and site data.

Usage: python scripts/build_benchmark.py [--input docs/benchmark.json] [--out-dir .]

Writes, relative to --out-dir (the repository root by default):
  docs/BENCHMARK.md
  docs/images/benchmark.png
  site/benchmark-data.js
  art_src/bench_snippets/readme.md
  art_src/bench_snippets/site.html
"""
import argparse
import datetime
import html
import json
import math
import sys
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

ROOT = Path(__file__).resolve().parents[1]
SITE_URL = "https://fahri-hilm.github.io/boop/#benchmark"
REPO_URL = "https://github.com/Fahri-Hilm/boop"
DOC_URL = f"{REPO_URL}/blob/main/docs/BENCHMARK.md"

# id: (friendly name, one-line explanation, longer plain-language explanation)
SCENARIOS = {
    "idle": (
        "Idle",
        "The character breathes and blinks with nothing else happening.",
        "This is boop's resting state. The character only breathes and blinks, so the overlay "
        "redraws at its low idle frame rate. Use this as the baseline for every other scenario.",
    ),
    "typing": (
        "Typing",
        "The fingers keep pressing keys, as if you were typing nonstop.",
        "The built-in typing demo keeps the fingers moving the whole time. Because the character "
        "is busy, boop runs at its full frame rate. Real typing with pauses usually costs less.",
    ),
    "mouse": (
        "Moving the mouse",
        "The hand follows a pointer that keeps moving back and forth.",
        "The benchmark moves the pointer continuously and boop follows it through its normal mouse "
        "input. The character stays in its active state for the whole measurement.",
    ),
    "talking": (
        "Talking",
        "The mouth moves along with a simulated voice.",
        "The built-in talking demo animates the mouth as if someone were speaking. The microphone "
        "itself is off here, so this shows the cost of the talking animation.",
    ),
    "sleeping": (
        "Sleeping",
        "The character is asleep, as it would be after you step away.",
        "The character is held in its sleeping state. This is what boop does after a stretch of "
        "inactivity, until you type, move the mouse or speak again.",
    ),
    "microphone": (
        "Idle with microphone on",
        "The microphone is listening while the character stays idle.",
        "boop listens to the default microphone while the character remains idle. The noise gate is "
        "raised for this test so background noise does not trigger the talking animation.",
    ),
    "character_skin": (
        "Another character with a skin",
        "Marcus is shown idle with the Gold skin applied.",
        "The default character is swapped for Marcus and recolored with the Gold skin. This shows "
        "whether choosing a different character and outfit changes resource use.",
    ),
    "background_border": (
        "Animated background and border",
        "The Aurora background moves behind the character inside the Classic border.",
        "The live Aurora background is drawn behind the character with the Classic border around it. "
        "Animated backgrounds keep redrawing even while the character is idle.",
    ),
    "power_saving": (
        "Power saving idle",
        "Idle with power saving turned on, which lowers the frame rate.",
        "Power saving caps the idle frame rate at 2 frames per second and the active frame rate at "
        "30. It is meant for laptops on battery or for the lightest possible footprint.",
    ),
    "settings": (
        "Settings window open",
        "The settings window is open on its dashboard next to the overlay.",
        "The settings window is open and showing live status. While it is open, boop updates the "
        "interface more often and keeps the window's drawing resources in memory.",
    ),
}

KEY_SCENARIOS = ["idle", "typing", "talking", "microphone", "power_saving"]

FUNCTIONAL_TESTS = """| Test | Result |
|---|---|
| Overlay renders transparently over the desktop | Pass |
| Window title is `boop — by FJ_Dev` | Pass |
| Settings window opens and closes, and every tab renders | Pass |
| Overlay, click-through, and animation cycle hotkeys | Pass |
| Hand reacts to the keyboard | Pass |
| Hand and mouse react to pointer movement | Pass |
| Microphone is detected and the mouth follows the sound level | Pass |
| Character falls asleep after inactivity | Pass |
| Overlay is registered as an app window for capture | Pass |"""

NOT_TESTED = """- Direct capture inside TikTok Studio Rust. If the overlay background is captured as black, use a chroma **Backdrop** in the Overlay tab.
- Running alongside games and during live streams.
- Multi-monitor setups.
- Unplugging a physical microphone while the app is running."""

BG = (28, 28, 30)
PANEL = (36, 36, 39)
TRACK = (48, 48, 52)
TEXT = (238, 232, 220)
MUTED = (168, 160, 148)
WOOD = (139, 94, 60)
WOOD_LIGHT = (176, 124, 84)
GOLD = (212, 175, 55)
LINE = (62, 56, 44)


def pct(v):
    """Format a percentage with enough precision for small values."""
    if v == 0:
        return "0%"
    if v >= 10:
        return f"{v:.1f}%"
    if v >= 0.1:
        return f"{v:.2f}%"
    digits = min(6, max(3, 1 - math.floor(math.log10(v))))
    return f"{v:.{digits}f}%"


def core_pct(v):
    return f"{v:.2f}%" if v >= 0.01 or v == 0 else pct(v)


def total_pct(v):
    return f"{v:.3f}%" if v >= 0.001 or v == 0 else pct(v)


def mb(v):
    return f"{v:.1f} MB"


def num(v):
    return f"{v:g}"


def nice_date(iso):
    try:
        d = datetime.date.fromisoformat(iso)
    except ValueError:
        return iso
    return f"{d.strftime('%B')} {d.day}, {d.year}"


def load(path):
    data = json.loads(path.read_text(encoding="utf-8"))
    for key in ("version", "date", "executable", "machine", "overlay_size", "duration_seconds", "scenarios"):
        if key not in data:
            raise ValueError(f"{path} is missing '{key}'")
    if not data["scenarios"]:
        raise ValueError(f"{path} has no scenarios")
    for s in data["scenarios"]:
        for key in ("id", "cpu_core_pct", "cpu_total_pct", "working_set_mb", "private_mb"):
            if key not in s:
                raise ValueError(f"scenario {s.get('id', '?')} is missing '{key}'")
        fallback = s["id"].replace("_", " ").capitalize()
        name, short, detail = SCENARIOS.get(s["id"], (fallback, fallback + ".", fallback + "."))
        s.update(name=name, short=short, detail=detail)
    return data


def summarize(d):
    rows = d["scenarios"]
    by_id = {s["id"]: s for s in rows}
    idle = by_id.get("idle", rows[0])
    peak = max(rows, key=lambda s: s["cpu_core_pct"])
    peak_ram = max(rows, key=lambda s: s["working_set_mb"])
    low = min(rows, key=lambda s: s["cpu_core_pct"])
    return {"idle": idle, "peak": peak, "peak_ram": peak_ram, "low": low, "by_id": by_id}


def summary_text(d, s):
    idle, peak, ram = s["idle"], s["peak"], s["peak_ram"]
    return (
        f"While idle, boop {d['version']} uses **{core_pct(idle['cpu_core_pct'])} of one CPU core** "
        f"({total_pct(idle['cpu_total_pct'])} of the whole processor) and **{mb(idle['working_set_mb'])} of RAM**. "
        f"The busiest scenario measured was *{peak['name']}* at {core_pct(peak['cpu_core_pct'])} of one core, "
        f"and memory peaked at {mb(ram['working_set_mb'])} in *{ram['name']}*. "
        f"The app itself is a single {mb(d['executable']['size_mb'])} executable."
    )


def comparisons(d, s):
    idle, peak = s["idle"], s["peak"]
    ram = idle["working_set_mb"]
    core = idle["cpu_core_pct"]
    out = []
    if ram > 0:
        out.append(f"Idle boop takes up **{pct(ram / (16 * 1024) * 100)}** of the RAM in a 16 GB computer "
                   f"and **{pct(ram / (8 * 1024) * 100)}** of an 8 GB one.")
        copies = int(1024 // ram)
        if copies >= 1:
            out.append(f"About **{copies:,}** idle copies of boop would fit in 1 GB of RAM.")
    if core > 0:
        ms = core * 10
        out.append(f"In each second, idle boop keeps one CPU core busy for about **{ms:.1f} milliseconds**.")
        out.append(f"Over a full hour of idling, that adds up to about **{core * 36:.1f} seconds** "
                   f"of work on one CPU core.")
        if peak is not idle and peak["cpu_core_pct"] > core:
            ratio = peak["cpu_core_pct"] / core
            out.append(f"*{peak['name']}* uses about **{ratio:.1f}×** the CPU of idle, which is still "
                       f"{total_pct(peak['cpu_total_pct'])} of the test machine's total CPU.")
    saving = s["by_id"].get("power_saving")
    if saving and core > 0 and saving["cpu_core_pct"] < core:
        cut = (1 - saving["cpu_core_pct"] / core) * 100
        out.append(f"Power saving reduced idle CPU use by **{cut:.0f}%** in this run.")
    size = d["executable"]["size_mb"]
    if size > 0:
        out.append(f"The {mb(size)} executable occupies **{pct(size / (256 * 1024) * 100)}** of a 256 GB drive.")
    return out


def table(rows):
    lines = [
        "| Scenario | What it does | CPU (% of one core) | CPU (% of total) | Working set | Private memory |",
        "|---|---|---:|---:|---:|---:|",
    ]
    for s in rows:
        lines.append(f"| **{s['name']}** | {s['short']} | {core_pct(s['cpu_core_pct'])} | {total_pct(s['cpu_total_pct'])} "
                     f"| {mb(s['working_set_mb'])} | {mb(s['private_mb'])} |")
    return "\n".join(lines)


def describe_setup(s):
    parts = []
    for section, values in (s.get("config") or {}).items():
        for key, value in values.items():
            shown = json.dumps(value) if not isinstance(value, str) else value
            parts.append(f"`{section}.{key} = {shown}`")
    parts += [f"launch flag `{a}`" for a in s.get("args") or []]
    if s.get("synthetic_input") == "mouse":
        parts.append("continuous synthetic mouse movement")
    return ", ".join(parts) or "baseline configuration"


def details(title, body):
    return f"<details>\n<summary><b>{title}</b></summary>\n\n{body.strip()}\n\n</details>"


def chart_alt(s):
    idle, peak = s["idle"], s["peak"]
    return (f"Bar chart of boop CPU and memory use per scenario. Idle uses {core_pct(idle['cpu_core_pct'])} "
            f"of one CPU core and {mb(idle['working_set_mb'])} of RAM; the busiest scenario, "
            f"{peak['name']}, uses {core_pct(peak['cpu_core_pct'])} of one core.")


def benchmark_md(d, s):
    m = d["machine"]
    exe = d["executable"]
    warmup = d.get("warmup_seconds", 3)
    duration = d["duration_seconds"]
    runs = (d.get("calibration") or {}).get("runs", 5)
    setup = "\n".join(f"| {r['name']} | {describe_setup(r)} |" for r in d["scenarios"])

    methodology = f"""### Test machine

| Component | Specification |
|---|---|
| Operating system | {m['os']} |
| CPU | {m['cpu']} |
| Logical threads | {m['threads']} |
| RAM | {num(m['ram_gb'])} GB |
| boop version | {d['version']} |
| Executable | `{exe['name']}` ({mb(exe['size_mb'])}, {exe['size_bytes']:,} bytes) |
| Date | {nice_date(d['date'])} |

### Procedure

- Each scenario starts a fresh boop process with a {d['overlay_size']} px overlay.
- The process warms up for {num(warmup)} seconds and is then measured for {num(duration)} seconds.
- CPU use comes from the process cycle counter (`QueryProcessCycleTime`). One fully busy core is calibrated by spinning a thread {runs} times and keeping the highest rate.
- Total CPU use is the one-core figure divided by the {m['threads']} logical threads of the test machine.
- Memory is sampled once per second during the measurement, and the median is reported. MB means 1,048,576 bytes.
- Keyboard input, mouse input, the microphone, hotkeys and update checks are off unless a scenario enables them. The idle timeout is raised so the character does not fall asleep on its own.
- Frame rate limits are {d.get('max_fps', 60)} FPS while active and {d.get('idle_fps', 8)} FPS while idle.
- Driving and gamepad modes are not measured because they are still in development.

### Scenario setup

| Scenario | Changes from the baseline |
|---|---|
{setup}"""

    functional = f"{FUNCTIONAL_TESTS}\n\n### Not yet tested\n\n{NOT_TESTED}"
    bullets = "\n".join(f"- {c}" for c in comparisons(d, s))

    return f"""# boop Benchmark

{summary_text(d, s)}

Measured on {nice_date(d['date'])} with a {d['overlay_size']} px overlay on {m['cpu']} ({m['threads']} threads, {num(m['ram_gb'])} GB RAM).
**[Explore the interactive benchmark]({SITE_URL})** to switch metrics and compare against your own hardware.

<img src="images/benchmark.png" alt="{html.escape(chart_alt(s))}" width="100%">

## Results

{table(d['scenarios'])}

## What the numbers mean

- **% of one CPU core**: how much of a single processor thread boop uses. 100% would mean one thread is fully busy.
- **% of total CPU**: the same work spread across all {m['threads']} threads of the test machine. This is close to what Task Manager shows.
- **Working set**: the memory boop currently has loaded in RAM, including shared Windows libraries.
- **Private memory**: the memory reserved for boop alone, which no other program shares.

## Putting it in perspective

{bullets}

## Details

{details("Methodology", methodology)}

{details("Functional tests", functional)}

## Reproduce these results

On Windows with Python 3.10 or newer, close boop and run:

```powershell
python scripts/benchmark.py target\\release\\boop.exe --warmup {num(warmup)} --duration {num(duration)} --out docs/benchmark.json
python scripts/build_benchmark.py
```

The benchmark temporarily replaces `%APPDATA%\\boop\\config.toml` and restores your original settings when it finishes. Leave the mouse and keyboard alone while it runs. Regenerating the report requires Pillow (`python -m pip install pillow`).

---

[Back to README](../README.md)
"""


def readme_md(d, s):
    keys = [s["by_id"][k] for k in KEY_SCENARIOS if k in s["by_id"]] or d["scenarios"][:5]
    rows = "\n".join(
        f"| {r['name']} | {core_pct(r['cpu_core_pct'])} | {mb(r['working_set_mb'])} |" for r in keys)
    return f"""## Performance

{summary_text(d, s)}

<a href="{SITE_URL}"><img src="docs/images/benchmark.png" alt="{html.escape(chart_alt(s))}" width="100%"></a>

| Scenario | CPU (% of one core) | RAM (working set) |
|---|---:|---:|
{rows}

{details("Show all benchmark results", table(d['scenarios']))}

Measured on {d['machine']['cpu']} with {d['machine']['threads']} threads and a {d['overlay_size']} px overlay.
[Open the interactive benchmark]({SITE_URL}) · [Read the full benchmark report](docs/BENCHMARK.md)
"""


def site_html(d, s):
    idle = s["idle"]
    fallback = (f"While idle, boop {d['version']} uses {core_pct(idle['cpu_core_pct'])} of one CPU core "
                f"and {mb(idle['working_set_mb'])} of RAM.")
    return f"""    <link rel="stylesheet" href="benchmark.css">
    <section id="benchmark" class="section" aria-labelledby="benchmark-title">
      <p class="eyebrow"><span class="dot"></span> Benchmark</p>
      <h2 id="benchmark-title">Light on your PC</h2>
      <p class="sub">Real measurements of boop {html.escape(d['version'])}. Pick a scenario to see what it costs.</p>
      <div class="bm-root" data-benchmark-root>
        <p class="bm-fallback">{html.escape(fallback)}</p>
        <img src="images/benchmark.png" alt="{html.escape(chart_alt(s))}" loading="lazy">
      </div>
    </section>
    <script src="benchmark-data.js"></script>
    <script src="benchmark.js"></script>
"""


def site_data(d, s):
    payload = {
        "version": d["version"],
        "date": d["date"],
        "dateLabel": nice_date(d["date"]),
        "executable": {"name": d["executable"]["name"], "sizeMb": d["executable"]["size_mb"]},
        "machine": {
            "os": d["machine"]["os"],
            "cpu": d["machine"]["cpu"],
            "threads": d["machine"]["threads"],
            "ramGb": d["machine"]["ram_gb"],
        },
        "overlaySize": d["overlay_size"],
        "durationSeconds": d["duration_seconds"],
        "baseline": s["idle"]["id"],
        "reportUrl": DOC_URL,
        "scenarios": [
            {
                "id": r["id"],
                "name": r["name"],
                "short": r["short"],
                "detail": r["detail"],
                "cpuCore": r["cpu_core_pct"],
                "cpuTotal": r["cpu_total_pct"],
                "ram": r["working_set_mb"],
                "privateRam": r["private_mb"],
            }
            for r in d["scenarios"]
        ],
    }
    body = json.dumps(payload, indent=2, ensure_ascii=False).replace("</", "<\\/")
    return f"// Generated by scripts/build_benchmark.py from docs/benchmark.json.\nwindow.BOOP_BENCHMARK = {body};\n"


def font(size, weight=""):
    for name in (f"segoeui{weight}.ttf", "arialbd.ttf" if weight else "arial.ttf", "DejaVuSans.ttf"):
        try:
            return ImageFont.truetype(name, size)
        except OSError:
            continue
    return ImageFont.load_default()


def nice_max(v):
    if v <= 0:
        return 1.0
    exp = 10 ** math.floor(math.log10(v))
    for step in (1, 1.2, 1.5, 2, 2.5, 3, 4, 5, 6, 8, 10):
        if v <= step * exp:
            return step * exp
    return 10 * exp


def chart(d, s, path):
    k = 2  # supersample for smooth edges
    rows = d["scenarios"]
    W = 1400
    row_h = 50
    top = 300
    H = top + row_h * len(rows) + 110
    img = Image.new("RGB", (W * k, H * k), BG)
    dr = ImageDraw.Draw(img)

    def box(x0, y0, x1, y1, fill, r=0, outline=None):
        dr.rounded_rectangle([x0 * k, y0 * k, x1 * k, y1 * k], radius=r * k, fill=fill,
                             outline=outline, width=k if outline else 0)

    fonts = {}

    def text(x, y, t, size=20, fill=TEXT, weight="", anchor="lm"):
        key = (size, weight)
        if key not in fonts:
            fonts[key] = font(size * k, weight)
        dr.text((x * k, y * k), t, font=fonts[key], fill=fill, anchor=anchor)

    def width(t, size, weight=""):
        key = (size, weight)
        if key not in fonts:
            fonts[key] = font(size * k, weight)
        return dr.textlength(t, font=fonts[key]) / k

    def fit(t, size, limit, weight=""):
        if width(t, size, weight) <= limit:
            return t
        while t and width(t + "…", size, weight) > limit:
            t = t[:-1]
        return t.rstrip() + "…"

    box(0, 0, W, 6, WOOD)
    box(0, 0, 260, 6, GOLD)

    icon_path = ROOT / "assets" / "icon.png"
    title_x = 60
    if icon_path.exists():
        icon = Image.open(icon_path).convert("RGBA").resize((76 * k, 76 * k), Image.LANCZOS)
        img.paste(icon, (60 * k, 44 * k), icon)
        title_x = 156
    text(title_x, 62, "PERFORMANCE", 17, GOLD, "b")
    text(title_x, 98, f"boop {d['version']} benchmark", 38, TEXT, "b")

    idle = s["idle"]
    cards = [
        (core_pct(idle["cpu_core_pct"]), "of one CPU core, idle"),
        (mb(idle["working_set_mb"]), "of RAM, idle"),
        (mb(d["executable"]["size_mb"]), "executable size"),
    ]
    card_w = 410
    for i, (value, label) in enumerate(cards):
        x = 60 + i * (card_w + 25)
        box(x, 146, x + card_w, 226, PANEL, 16, LINE)
        text(x + 22, 186, value, 32, GOLD, "b")
        text(x + 36 + width(value, 32, "b"), 188, label, 18, MUTED)

    label_x = 60
    columns = [
        ("CPU · % of one core", "cpu_core_pct", core_pct, GOLD, 400),
        ("RAM · working set", "working_set_mb", mb, WOOD_LIGHT, 890),
    ]
    bar_w = 330
    for title, key, fmt, color, x in columns:
        text(x, 272, title.upper(), 16, color, "b")
        peak = nice_max(max(r[key] for r in rows))
        for i, r in enumerate(rows):
            y = top + i * row_h + row_h / 2
            box(x, y - 10, x + bar_w, y + 10, TRACK, 6)
            length = bar_w * max(0.0, r[key]) / peak
            if r[key] > 0:
                length = max(length, 4)
                box(x, y - 10, x + length, y + 10, color, min(6, length / 2))
            text(x + bar_w + 16, y, fmt(r[key]), 19, TEXT, "b")

    for i, r in enumerate(rows):
        y = top + i * row_h + row_h / 2
        text(label_x, y, fit(r["name"], 19, 320), 19, TEXT)

    m = d["machine"]
    foot = H - 62
    box(60, foot - 26, W - 60, foot - 25, LINE)
    info = (f"{m['cpu']} · {m['threads']} threads · {num(m['ram_gb'])} GB RAM · "
            f"{d['overlay_size']} px overlay · {num(d['duration_seconds'])} s per scenario")
    text(60, foot, fit(info, 16, 1000), 16, MUTED)
    text(W - 60, foot, "boop by FJ_Dev", 16, GOLD, "b", "rm")
    text(60, foot + 26, f"Measured {nice_date(d['date'])}. Lower is better.", 15, MUTED)

    path.parent.mkdir(parents=True, exist_ok=True)
    img.resize((W, H), Image.LANCZOS).save(path, optimize=True)


def write(path, content):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(content, encoding="utf-8", newline="\n")


def main():
    parser = argparse.ArgumentParser(description="Build the boop benchmark report, chart and site data.")
    parser.add_argument("--input", type=Path, default=ROOT / "docs" / "benchmark.json",
                        help="benchmark results (default docs/benchmark.json)")
    parser.add_argument("--out-dir", type=Path, default=ROOT,
                        help="root directory for the generated files (default: the repository root)")
    args = parser.parse_args()

    if not args.input.is_file():
        parser.error(f"{args.input} not found; run scripts/benchmark.py first")
    try:
        d = load(args.input)
    except (ValueError, KeyError, TypeError) as err:
        parser.error(str(err))
    s = summarize(d)
    out = args.out_dir

    chart(d, s, out / "docs" / "images" / "benchmark.png")
    files = {
        out / "docs" / "BENCHMARK.md": benchmark_md(d, s),
        out / "site" / "benchmark-data.js": site_data(d, s),
        out / "art_src" / "bench_snippets" / "readme.md": readme_md(d, s),
        out / "art_src" / "bench_snippets" / "site.html": site_html(d, s),
    }
    for path, content in files.items():
        write(path, content)
    for path in [out / "docs" / "images" / "benchmark.png", *files]:
        print(f"Wrote {path}")

    idle = s["idle"]
    print()
    print("Headline stats (idle):")
    print(f"  CPU: {core_pct(idle['cpu_core_pct'])} of one CPU core ({total_pct(idle['cpu_total_pct'])} of total CPU)")
    print(f"  RAM: {mb(idle['working_set_mb'])} working set ({mb(idle['private_mb'])} private)")
    return 0


if __name__ == "__main__":
    sys.exit(main())

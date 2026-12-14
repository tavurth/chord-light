"""Build both editions with Pandoc, pdfLaTeX, cwebp and ImageMagick."""
import argparse
import csv
from html import escape
from pathlib import Path
import re
import struct
import subprocess
import tempfile

HERE = Path(__file__).resolve().parent
DOCS = HERE.parent / "docs"
SOURCE = (HERE / "report.md").read_text(encoding="utf-8")
ALT = {
    "generated-0": "A wide box in the mirror gallery",
    "generated-1": "Two separated spheres in the central display",
    "generated-2": "A thin upright slab in the central display",
    "cloud-gpu-strip": "A rabbit formed of white cloud, then seen from the side and lit by a warm evening sky",
    "cloud-court": "A white rabbit floats to the right of the goal among the balls",
    "cloud-gallery": "Two translucent cloud rabbits in front of a cobalt statue and its reflections",
    "roman-orbit-streams": "Three views of Marcus Aurelius showing the effects of camera rotation and a change in lighting",
    "lights": "Jade and clear balls lit by orange and violet moving lights",
    "mirrors": "Six reflections in the mirror room",
    "base-strip": "Four Cornell box renders with different light transport methods",
    "gallery-bundles-strip": "Mirrored spheres and a colour map of first hits",
    "glass-indices": "Grid of nine glass spheres from index 1.00 to 2.42",
    "shells-strip": "Faceted solids with glass, absorption and scattering",
    "shells-transfer-strip": "Three estimators of volume lighting side by side",
    "Facets": "Faceted translucent meshes",
    "Torus": "Translucent torus",
    "mirrors-64": "The same mirror room with 64 reflections",
    "game": "A gold ball lined up with the goal",
    "jade-gallery": "A jade rabbit reflected in the gallery floor, walls and ceiling",
    "glass-rabbit": "A glass rabbit refracting the bright outlines of the mirror room",
    "painted": "Cobalt rosettes across the surface of the Stanford Bunny",
    "roman": "A jade rendering of the Roman portrait of Marcus Aurelius",
    "slider": "Arena settings showing bounces and ball count",
}
TABLES = {
    "ablation": "Glass at 384 × 384, median times and median paired reductions",
    "bundles": "Render times in milliseconds and unresolved first hits",
    "transfer": "Time and error for the procedural shells",
    "arena": "Mirror room median offscreen draw time in milliseconds",
    "rabbits": "Median offscreen draw time by view and secondary mirror limit",
    "segments": "Mirror room with 96 balls, median offscreen draw time",
    "finish": "Median offscreen draw time with plain jade and cobalt decoration",
    "shadows": "Moving-light shadows at 1536 × 1536, median draw time in milliseconds",
}


def arena_plot(head, rows):
    """Plot the measurements on linear axes, with a label on each series."""
    x0, x1, baseline = 36, 500, 254
    depth = [int(row[0]) for row in rows]
    top = 5 * (int(max(float(v) for row in rows for v in row[1:])) // 5 + 1)

    def x(n):
        return x0 + (x1 - x0) * n / max(depth)

    def y(t):
        return baseline - 220 * t / top

    svg = ['<svg class="plot" viewBox="0 0 610 325" aria-hidden="true" fill="currentColor">',
           '<text x="0" y="16">ms</text>']
    for t in range(0, top + 1, 5):
        svg.append(f'<path d="M{x0} {y(t):g}H{x1}" stroke="#c9ceca"/>'
                   f'<text text-anchor="end" x="26" y="{y(t)+5:g}">{t}</text>')
    for n in depth:
        svg.append(f'<text text-anchor="middle" x="{x(n):g}" y="279">{n}</text>')
    svg.append('<text text-anchor="middle" x="268" y="314">Mirror bounces</text>')
    for i, color in enumerate(("#465465", "#076959", "#ae4825"), 1):
        points = [(x(n), y(float(row[i]))) for n, row in zip(depth, rows)]
        coords = " ".join(f"{a:g},{b:g}" for a, b in points)
        svg.append(f'<polyline fill="none" stroke="{color}" stroke-width="2" points="{coords}"/>')
        for a, b in points:
            svg.append(f'<circle cx="{a:g}" cy="{b:g}" r="4" fill="{color}"/>')
        label = escape(head[i].removesuffix(" (ms)"))
        svg.append(f'<text x="512" y="{points[-1][1]+5:g}" fill="{color}">{label}</text>')
    return "".join(svg) + "</svg>"


def table(name, web):
    with (DOCS / (name + ".csv")).open(encoding="utf-8") as f:
        head, *rows = csv.reader(f)
    if web:
        def row(values, tag):
            return "<tr>" + "".join(f"<{tag}>{escape(v)}</{tag}>" for v in values) + "</tr>"
        body = "".join(row(r, "td") for r in rows)
        samples = (f'<a href="{name}-samples.csv" download>Raw samples ↓</a>'
                   if name in {"arena", "rabbits", "segments", "finish", "shadows"} else "")
        if name == "shadows":
            samples += '<a href="shadows-repeat.csv" download>Repeat run ↓</a>'
        if name == "ablation":
            samples = '<a href="glass-ablation.csv" download>Paired trials ↓</a>'
        if name == "bundles":
            samples = '<a href="glass-repeats.csv" download>Glass repeats ↓</a>'
        plot = arena_plot(head, rows) if name == "arena" else ""
        number = list(TABLES).index(name) + 1
        return (f'<div class="dataset"><div class="table-label">Table {number:02}</div>'
                f'<div class="table-title" id="{name}-title">{TABLES[name]}</div>{plot}'
                f'<div class="scroll"><table id="{name}" aria-labelledby="{name}-title">'
                f'<thead>{row(head, "th")}</thead><tbody>{body}</tbody></table></div>'
                f'<div class="downloads"><a href="{name}.csv" download>Download CSV ↓</a>{samples}</div></div>')
    fmt = "l" + "r" * (len(head) - 1)
    lines = [" & ".join(r) + r" \\" for r in rows]
    return "\n".join([r"\begin{center}\small\begin{tabular*}{\linewidth}{@{\extracolsep{\fill}}" + fmt + "@{}}",
                      r"\toprule", " & ".join(r"\textbf{" + h + "}" for h in head) + r" \\",
                      r"\midrule", *lines, r"\bottomrule\end{tabular*}\end{center}"])


def image_tag(name, path, *, repeat=False):
    # Reserve space before lazy loading so deep links stay on their section.
    with (DOCS / path).open("rb") as f:
        width, height = struct.unpack(">II", f.read(24)[16:])
    alt = "" if repeat else escape(ALT[name])
    preview = Path(path).with_suffix(".webp")
    return f'<img src="{preview}" width="{width}" height="{height}" alt="{alt}" loading="lazy">'


def figure(names, caption, number, web):
    images = names.split()
    paths = [f"figures/{i}.png" for i in images]
    for path in paths:
        assert (DOCS / path).is_file(), path
    if web:
        if names == "mirrors mirrors-64":
            views = "".join(
                f'<a data-bounces="{depth}" href="{path}">{image_tag(name, path)}</a>'
                for name, path, depth in zip(images, paths, (6, 64))
            )
            return f"""<figure id="comparison">
{views}
<div class="comparison-bar" hidden>
<div id="switches" role="group" aria-label="Mirror room comparison">
<button data-depth="6">6 bounces</button><button data-depth="64">64 bounces</button>
</div>
<output id="timing" aria-live="polite"></output>
</div>
<figcaption><b>Fig. {number:02}</b> The same mirror room at six and 64 bounces. Look between the repeated luminous frames. Times are native offscreen draws with 24 balls at 1536 × 1536 on an M4 Max.</figcaption>
</figure>"""
        mode = "triple" if len(images) == 3 else "pair" if len(images) > 1 else ("chart" if names == "glass-indices" else "strip")
        # Show four panels as two rows on phones, keeping the full-resolution link.
        split = names in {"base-strip", "gallery-bundles-strip", "shells-strip"}
        items = []
        for name, path in zip(images, paths):
            views = image_tag(name, path)
            if split:
                views += image_tag(name, path, repeat=True)
            items.append(f'<a href="{path}">{views}</a>')
        return (f'<figure><div class="{mode}">{"".join(items)}</div>'
                f'<figcaption><b>Fig. {number:02}</b> {escape(caption)}</figcaption></figure>')
    width = "0.47" if len(paths) == 2 else ("0.50" if names == "glass-indices" else "1")
    if len(images) == 3:
        width = "0.316"
    elif names in {"lights mirrors", "cloud-court cloud-gallery"}:
        width = "0.42"
    elif names == "game slider":
        width = "0.39"
    elif names in {"jade-gallery glass-rabbit", "painted roman"}:
        width = "0.32"
    paths = [f"figures/{name}.jpg" for name in images]
    line = r"\hspace{0.02\linewidth}".join(r"\includegraphics[width=" + width + r"\linewidth]{" + p + "}" for p in paths)
    return (r"\begin{center}" + line + r"\end{center}" + "\n" +
            r"\figtext{Figure " + str(number) + ". " + caption + "}")


def render(web):
    fmt = "html5" if web else "latex"
    counter = 0

    def custom(match):
        nonlocal counter
        if match[3] == "ray":
            if not web:
                return ""
            block = (HERE / "ray.html").read_text(encoding="utf-8")
        elif match[3]:
            block = table(match[3], web)
        else:
            counter += 1
            block = figure(match[1], match[2], counter, web)
        return "~~~{=" + ("html" if web else "latex") + "}\n" + block + "\n~~~"

    md = re.sub(r"^\[\[(.+?) \| (.+?)\]\]$|^\{\{(\w+)\}\}$", custom, SOURCE, flags=re.M)
    command = ["pandoc", "-f", "markdown", "-t", fmt, "--wrap=none", "--syntax-highlighting=none"]
    if web:
        command += ["--mathml", "--section-divs", "--shift-heading-level-by=1"]
    body = subprocess.run(command, input=md, text=True, capture_output=True, check=True).stdout
    if web:
        # Keep trailing punctuation on the same line as an inline formula.
        body = re.sub(r'<math display="inline".*?</math>[.,]?', r'<span class="formula">\g<0></span>', body)
        body = body.replace('<p><strong>Keywords</strong> · ', '<p class="keywords"><strong>Keywords</strong> ')
    else:
        body = body.replace("\n\\section{", "\n\\clearpage\n\\section{")
        body = body.replace(r"\section{References}", r"\section{References}\small\setlength{\parskip}{5pt}\interlinepenalty=10000")
        body = body.replace(r"\begin{verbatim}", r"\begingroup\footnotesize\begin{verbatim}")
        body = body.replace(r"\end{verbatim}", r"\end{verbatim}\endgroup")
    template = (HERE / ("layout.html" if web else "layout.tex")).read_text(encoding="utf-8")
    return template.replace("%REPORT%", body)


def previews():
    # Keep the PNGs as the full-resolution, lossless comparison targets.
    for src in sorted((DOCS / "figures").glob("*.png")):
        subprocess.run(["cwebp", "-quiet", "-m", "5", "-sharp_yuv", "-q", "90",
                        src, "-o", src.with_suffix(".webp")], check=True)


def pdf(version=None):
    tex = render(False)
    output = DOCS / "chordlight.pdf"
    if version:
        if not re.fullmatch(r"[0-9]+(?:\.[0-9]+)+", version):
            raise ValueError("Expected a numeric publication version such as 3.2")
        tex = re.sub(r"Working draft after v[0-9.]+", f"Preprint v{version}", tex)
        output = HERE.parent / "target" / "publication" / f"chordlight-v{version}.pdf"
    with tempfile.TemporaryDirectory() as work:
        source = Path(work) / "chordlight.tex"
        source.write_text(tex, encoding="utf-8")
        figures = Path(work) / "figures"
        figures.mkdir()
        # pdfLaTeX embeds JPEG directly. Preserve coloured edges at native resolution.
        for name in sorted(set(re.findall(r"figures/([\w-]+)\.jpg", tex))):
            subprocess.run(["magick", DOCS / "figures" / f"{name}.png", "-strip",
                            "-sampling-factor", "4:4:4", "-quality", "91", figures / f"{name}.jpg"], check=True)
        for _ in range(2):
            result = subprocess.run(["pdflatex", "-interaction=nonstopmode", "-halt-on-error",
                                     "-output-directory", work, str(source)], cwd=work,
                                    stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
            if result.returncode:
                raise SystemExit(result.stdout.decode(errors="replace")[-2000:])
        log = source.with_suffix(".log").read_text(errors="replace")
        for line in log.splitlines():
            if "Overfull" in line:
                print(line)
        output.parent.mkdir(parents=True, exist_ok=True)
        output.write_bytes(source.with_suffix(".pdf").read_bytes())
        print(f"Wrote {output}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--publication", metavar="VERSION", help="Build only a versioned PDF under target/publication")
    args = parser.parse_args()
    if args.publication:
        pdf(args.publication)
    else:
        html = render(True)
        previews()
        pdf()
        (DOCS / "index.html").write_text(html, encoding="utf-8")
        print("Wrote docs/index.html")

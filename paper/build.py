"""Build both editions with Python 3, Pandoc 3 and pdfLaTeX."""
import csv
from html import escape
from pathlib import Path
import re
import subprocess
import tempfile

HERE = Path(__file__).resolve().parent
DOCS = HERE.parent / "docs"
SOURCE = (HERE / "report.md").read_text(encoding="utf-8")
ALT = {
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
    "slider": "Arena settings showing bounces and ball count",
}
TABLES = {
    "bundles": "Render times in milliseconds and unresolved first hits",
    "transfer": "Time and error for the procedural shells",
    "arena": "Mirror room median offscreen draw time in milliseconds",
}


def table(name, web):
    with (DOCS / (name + ".csv")).open(encoding="utf-8") as f:
        head, *rows = csv.reader(f)
    if web:
        def row(values, tag):
            return "<tr>" + "".join(f"<{tag}>{escape(v)}</{tag}>" for v in values) + "</tr>"
        body = "".join(row(r, "td") for r in rows)
        samples = ' <a class="csv" href="arena-samples.csv" download>Raw samples ↓</a>' if name == "arena" else ""
        return (f'<div class="scroll"><table id="{name}"><caption>{TABLES[name]}</caption>'
                f'<thead>{row(head, "th")}</thead><tbody>{body}</tbody></table></div>'
                f'<a class="csv" href="{name}.csv" download>Download data · CSV ↓</a>{samples}')
    fmt = "l" + "r" * (len(head) - 1)
    lines = [" & ".join(r) + r" \\" for r in rows]
    return "\n".join([r"\begin{center}\small\begin{tabular*}{\linewidth}{@{\extracolsep{\fill}}" + fmt + "@{}}",
                      r"\toprule", " & ".join(r"\textbf{" + h + "}" for h in head) + r" \\",
                      r"\midrule", *lines, r"\bottomrule\end{tabular*}\end{center}"])


def figure(names, caption, number, web):
    images = names.split()
    paths = [f"figures/{i}.png" for i in images]
    for path in paths:
        assert (DOCS / path).is_file(), path
    if web:
        if names == "mirrors mirrors-64":
            views = "".join(
                f'<a data-bounces="{depth}" href="{path}"><img src="{path}" alt="{ALT[name]}" loading="lazy"></a>'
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
        items = "".join(f'<a href="{p}"><img src="{p}" alt="{ALT[i]}" loading="lazy"></a>'
                        for i, p in zip(images, paths))
        mode = "pair" if len(paths) > 1 else ("chart" if names == "glass-indices" else "strip")
        return (f'<figure><div class="{mode}">{items}</div>'
                f'<figcaption><b>Fig. {number:02}</b> {escape(caption)}</figcaption></figure>')
    width = "0.47" if len(paths) == 2 else ("0.50" if names == "glass-indices" else "1")
    if names == "game slider":
        width = "0.39"
    line = r"\hspace{0.02\linewidth}".join(r"\includegraphics[width=" + width + r"\linewidth]{" + p + "}" for p in paths)
    return (r"\begin{center}" + line + r"\end{center}" + "\n" +
            r"\figtext{Figure " + str(number) + ". " + caption + "}")


def render(web):
    fmt = "html5" if web else "latex"
    counter = 0

    def custom(match):
        nonlocal counter
        if match[3]:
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
    if not web:
        body = body.replace("\n\\section{", "\n\\clearpage\n\\section{")
        body = body.replace(r"\begin{verbatim}", r"\begingroup\footnotesize\begin{verbatim}")
        body = body.replace(r"\end{verbatim}", r"\end{verbatim}\endgroup")
    template = (HERE / ("layout.html" if web else "layout.tex")).read_text(encoding="utf-8")
    return template.replace("%REPORT%", body)


def pdf():
    with tempfile.TemporaryDirectory() as work:
        source = Path(work) / "chordlight.tex"
        source.write_text(render(False), encoding="utf-8")
        for _ in range(2):
            result = subprocess.run(["pdflatex", "-interaction=nonstopmode", "-halt-on-error",
                                     "-output-directory", work, str(source)], cwd=DOCS,
                                    stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
            if result.returncode:
                raise SystemExit(result.stdout.decode(errors="replace")[-2000:])
        log = source.with_suffix(".log").read_text(errors="replace")
        for line in log.splitlines():
            if "Overfull" in line:
                print(line)
        (DOCS / "chordlight.pdf").write_bytes(source.with_suffix(".pdf").read_bytes())


if __name__ == "__main__":
    html = render(True)
    pdf()
    (DOCS / "index.html").write_text(html, encoding="utf-8")
    print("Wrote docs/index.html and docs/chordlight.pdf")

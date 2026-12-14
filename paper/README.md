# Publishing Chordlight

The checked-in site is self-contained. Open [the page](../docs/index.html)
locally, or serve the contents of `docs/` from any static server. For
GitHub Pages, select **Deploy from a branch**, branch **main**, folder
**/docs** in the repository's Pages settings. No custom domain, account
name or root-relative URL is embedded. The site includes the PDF,
figures, downloadable tables and an interactive comparison of fixed poses.

## Rebuild both editions

Run `python3 paper/build.py` from the repository root. Use Python 3.10+
and Pandoc 3.8+ with pdfLaTeX, Times text metrics, Latin Modern Mono,
geometry, graphicx, booktabs, titlesec, fancyhdr, parskip, microtype
and hyperref. No network, GPU or Rust build is required. The local
template follows the Openwork title, byline, headings and page style.

Edit `report.md` once for both outputs. Each top-level heading starts a
PDF page and an HTML section. The builder expands a line of the form
`[[name other-name | Shared caption.]]` to adjacent PNGs in
`docs/figures/`. Supply their text alternatives in `build.py`. The
`{{arena}}`, `{{transfer}}` and `{{bundles}}` blocks use CSVs in `docs/`.
The HTML comparison reads the same timing table. The two views are
saved renders at 768 square. Their displayed timings come from separate
1536-square draws of the same pose.

## Measurement record

The figures and tables describe the original Cascade experiments through
`7d4a29d4`. The extraction changed package names and paths. The numbers
are measurements from the development runs, not acceptance thresholds.
Keep new results alongside the original data when comparing revisions.

| Output | Reproduction test or command | Notes |
| --- | --- | --- |
| Cornell field and base strip | `render_comparisons` | Scalar and field runs, plus an isolated interpolation benchmark |
| Gallery relighting | `render_gallery` | Four circuits, same camera and paths |
| Bundles and index chart | `render_bundles` | Full trace, indexed control and grouped samples |
| Shells | `render_shells` | Procedural surfaces only |
| Transfers | `--transfer --shells` and `radiance_accuracy` | The accuracy test also expects the optional research mesh |
| Preview timings | `gpu_preview` | Requires the optional research mesh described in the root README |
| Arena, facets and torus | `viewer_frames` | Offscreen sRGB images, 768 square |
| Mirror timing | `mirror_cost` | Fixed pose, nine samples after two warmups per setting |

See the [implementation guide](../README.md) for full commands and
error definitions. Run timed tests separately. The comparison jobs
write into the ignored `target/chordlight/` directory. Select the intended
figures explicitly when updating the publication. The optional scan and
its renders are not part of the site.

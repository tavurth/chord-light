# Publishing Chordlight

The checked-in site is self-contained. Open [the page](../docs/index.html)
locally to read it, or serve the contents of `docs/` from any static server. For
GitHub Pages, select **Deploy from a branch**, branch **main**, folder
**/docs** in the repository's Pages settings. No custom domain, account
name or root-relative URL is embedded. The site includes the PDF,
figures, downloadable tables, a fixed-pose comparison and a playable header.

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
The mirror plot and HTML comparison use the same timing table. The two
views are saved renders at 768 square. Their displayed timings come from
separate 1536-square draws of the same pose.

The web-only `{{ray}}` illustration comes from `ray.html`. The reading layout
is in `docs/article.css`. The arena and cover use `docs/report.css`.

## Refresh the web game

The checked-in Wasm module includes the arena simulation and shader text.
Keep the separately licensed Stanford distance field and its notice in
`docs/models/` with the deployment. The repository README explains how to
regenerate it. After changing the game, shader or web adapter, run the following commands
from the repository root. Rustup installs the target once.

```sh
rustup target add wasm32-unknown-unknown
cargo build --locked --manifest-path web/Cargo.toml --release --target wasm32-unknown-unknown
cp web/target/wasm32-unknown-unknown/release/chordlight_web.wasm docs/arena.wasm
node web/test.mjs
node web/header.test.mjs
python3 -m http.server 8000 --bind 127.0.0.1 --directory docs
```

Open the page via localhost or HTTPS. Direct file access keeps the static
comparison. The arena previews behind the title while the header is visible.
**Play arena** takes control of the same game. With reduced motion enabled,
the site waits for Play before loading WebAssembly. The adapter
in `web/lib.rs` shares the desktop simulation, shader source and uniforms.
`docs/arena.js` handles WebGPU presentation, input and fullscreen.
The live slider reads its initial value and upper bound from Rust.
The browser averages animation frame intervals over half a second of
active play. It requests no GPU timestamp features. The Node tests use
the published Wasm module and a simulated browser for the header controls.
Check the appearance and WebGPU presentation on a real device separately.
There is no build step on the host.

## Measurement record

The static experiments originate in Cascade through `7d4a29d4`.
Mirror timings were repeated in Chordlight with the empty room included.
The [samples](../docs/arena-samples.csv) contain two rounds of nine
draws per setting after warmups, rounded to 0.001 ms. The table uses
the median of the 18 recorded values per setting. These are native draws.
Browser performance depends on canvas size, device and presentation.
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

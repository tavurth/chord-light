# Publishing Chordlight

This working draft extends preprint v3.1. The [archived preprint](https://zenodo.org/records/25172852)
and the v1.0.0 release retain the original experiments.

The checked-in site is self-contained. Open [the page](../docs/index.html)
locally to read it, or serve the contents of `docs/` from any static server. For
GitHub Pages, select **Deploy from a branch**, branch **main**, folder
**/docs** in the repository's Pages settings. No custom domain, account
name or root-relative URL is embedded. The site includes the PDF,
figures, downloadable tables, a fixed-pose comparison and a playable header.

## Rebuild both editions

Run `python3 paper/build.py` from the repository root. Use Python 3.10+
and Pandoc 3.8+ with `cwebp`, ImageMagick 7 (`magick`), pdfLaTeX, Times text metrics, Latin Modern Mono,
geometry, graphicx, booktabs, titlesec, fancyhdr, parskip, microtype
and hyperref. No network, GPU or Rust build is required. The local
template follows the Openwork title, byline, headings and page style.

Edit `report.md` once for both outputs. Each top-level heading starts a
PDF page and an HTML section. The builder expands a line of the form
`[[name other-name | Shared caption.]]` to adjacent PNGs in
`docs/figures/`. Supply their text alternatives in `build.py`. The
blocks listed in `TABLES` use the corresponding CSVs in `docs/`.
The mirror plot and HTML comparison use the same timing table. The two
views are saved renders at 768 square. Their displayed timings come from
separate 1536-square draws of the same pose.

The web-only `{{ray}}` illustration comes from `ray.html`. The reading layout
is in `docs/article.css`. The arena and cover use `docs/report.css`.

The PNGs are the lossless originals. The site displays WebP copies at
quality 90 and links each figure to its PNG. The PDF embeds full-size
JPEG copies at quality 91 with 4:4:4 sampling. Use the originals for pixel
comparisons. The build creates JPEGs only in its temporary directory.

Run `python3 paper/build.py --publication 3.2` to write just
`target/publication/chordlight-v3.2.pdf` with the preprint label.
This leaves the site PDF, website and citation metadata unchanged.

## Refresh the web game

The checked-in Wasm module includes the arena simulation and shader text.
Keep all three distance fields, the sparse cloud volume and their notices in `docs/models/` with the deployment.
The repository README explains how to regenerate them. After changing the game, shader or web adapter, run the following commands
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

### Moving-light shadows and geometry checks

Appendix Q uses [the initial run](../docs/shadows-samples.csv) for its
[median table](../docs/shadows.csv). The [repeat](../docs/shadows-repeat.csv)
is a separate execution of the same four-way comparison. Both used an Apple
M4 Max with Metal. Each CSV row holds four elapsed times in milliseconds
from the same timed round. The configurations in column order are the
original renderer, first shadows, current shadows on and current shadows
off. The [harness](compare_history.rs) rotates draw order through
`1 2 4 3`, `2 3 1 4`, `3 4 2 1`, `4 1 3 2` after numbering those columns
from one. Each four-round cycle balances position and adjacent pairs.

Run `python3 paper/arena_comparison.py` from this checkout with Git history
for `944381f` and `623dbb7`, Cargo and a GPU. The script compiles the two
historical arena modules alongside the current one in a temporary crate.
Output goes to `target/arena-comparison`. It leaves the recorded data
intact. An exported source snapshot needs access to both historical
commits for this particular test.

Appendix R uses `arbitrary_bounds_match_exhaustive_overlap`,
`simultaneous_edits_reuse_only_stable_addresses` and the ignored GPU
test `viewer_frames`. The three pictures are the latter test's
`viewer-generated-0.png` through `viewer-generated-2.png` in
`target/chordlight`. Each has a matching full-cube control.


The [prior-art audit](prior-art.md) maps the manuscript's claims to the source and literature.

### Glass verification and paired comparison

On 14 December 2026 the default CPU release build (Rust 1.99.1, Apple M4 Max,
renderer at `2f4b76e`) reproduced the three original unresolved counts and zero
linear pixel differences against each control. That separate verification run
saved 1.36% on glass. It is excluded from both series below.

The [five repeats](../docs/glass-repeats.csv) use fresh processes and the original
fixed order. The [paired comparison](../docs/glass-ablation.csv) uses the new
[test harness](../src/cpu/bundles/glass/ablation.rs) and a shared band scheduler.
Reproduce each series separately from the repository root.

```sh
cargo build --locked --release
for trial in 1 2 3 4 5; do
  target/release/chordlight --glass "target/glass-$trial" 768 256
done
cargo test --locked --release glass_ablation -- --ignored --nocapture
```

Each ablation line gives trial number, full shading flag, grouping flag,
milliseconds, individual primary searches and secondary segments. Trial zero
warms both variants and is omitted. The CSV preserves execution order.
Within each output and trial, calculate `100 * (1 - grouped / individual)`.
The [summary](../docs/ablation.csv) reports medians of these reductions and
of the two time columns independently, using the logged millisecond values.
The identifier sum checks aggregate IDs per pixel. The full render separately
checks equality of the RGB arrays and secondary counts.

### Earlier measurements

The static experiments originate in Cascade through `7d4a29d4`.
Mirror timings were repeated in Chordlight with the empty room included.
The [samples](../docs/arena-samples.csv) contain two rounds of nine
draws per setting after warmups, rounded to 0.001 ms. The table uses
the median of the 18 recorded values per setting. These are native draws.
Browser performance depends on canvas size, device and presentation.
Keep new results alongside the original data when comparing revisions.

### Revision measurements

Run each test separately in release mode. The following measurements
used an Apple M4 Max. All GPU times include encoding, submission and waiting
for Metal completion. They omit simulation, presentation and readback.

- At `6be6aa5`, `shared_interior` alternates the independent and shared
  CPU classifications for nine trials and checks every grid entry.
- For the converter comparison, build the Rust example first and use the
  same `bun_zipper.ply` in both commands below. We timed each whole child
  process with `perf_counter`, warmed each once, then alternated order over
  five pairs with dependencies cached. The Python times in ms were 1718.921,
  1734.569, 1740.605, 1731.959 and 1730.482. The Rust times were 34.816,
  32.915, 31.588, 33.562 and 32.223. This includes interpreter and launcher
  overhead. Near-surface error uses the 69,308 old samples within one voxel
  of zero, measured as absolute code difference divided by eight.
- The [three-view samples](../docs/rabbits-samples.csv) come from two
  `gallery_cost` runs at `6be6aa5`. Each cell pools 18 draws. The gallery
  view uses J and the glass view turns the camera in place.
- The [96-ball samples](../docs/segments-samples.csv) come from `mirror_cost`
  at `00092a3` and `cdce50f`. These are separate nine-draw medians after
  two warmups, with the same camera and secondary limit. The first version
  already skips segments beyond the entire group. The second filters
  individual objects too. In both CSVs rank is sorted within each setting.
  The CPU run at `cdce50f` used `--segments target/chordlight 256 16`.

```sh
cargo build --locked --release --example bake_bunny
uv run --no-project --with numpy --with scipy python tools/bunny.py target/chordlight/bun_zipper.ply
target/release/examples/bake_bunny target/chordlight/bun_zipper.ply target/chordlight/rust.sdf
```

| Output | Reproduction test or command | Notes |
| --- | --- | --- |
| Cornell field and base strip | `render_comparisons` | Scalar and field runs, plus an isolated interpolation benchmark |
| Gallery relighting | `render_gallery` | Four circuits, same camera and paths |
| Bundles and index chart | `render_bundles` | Full trace, indexed control and grouped samples |
| Shells | `render_shells` | Procedural surfaces only |
| Transfers | `--transfer --shells` and `radiance_accuracy` | The accuracy test also expects the optional research mesh |
| Preview timings | `gpu_preview` | Requires the optional research mesh described in the root README |
| Arena, facets and torus | `viewer_frames` | Offscreen sRGB images, 768 square |
| Surface texture | `texture_cost` | Two runs, 18 timed pairs per setting per run after three warmup pairs. The [raw samples](../docs/finish-samples.csv) preserve pair order. The names rabbit, roman and bust correspond to the Stanford Bunny, Marcus Aurelius and Selene. |
| Directional scattering | `--streams target/chordlight 384` | One warmup and five rotated skies. The [bust samples](../docs/roman-26-streams.csv) show relighting in isolation. |
| Cloud | `--cloud-gpu target/chordlight 640` with `--features gpu` | Each strip caption is a median of nine individual submissions after the batch trials. The orbit includes the uniform write and uses four warmups and 32 timed submissions. We read back every fourth view outside the timer. |
| Mirror timing | `mirror_cost` | Fixed pose, nine samples after two warmups per setting |

The isolated cloud measurements use the denser experimental field. The game ships
a separate, more translucent bake. Run `cargo run --locked --release --features gpu -- --bake-cloud docs/models`
to regenerate it. Rebuilding the site or starting the game does not run this bake.
The original mirror, gallery and finish tables predate the clouds.

Run `cargo test --locked --release --features gpu viewer_frames -- --ignored --nocapture`
to check the volume bounds. At 768 × 768 the test compares the gallery and
two thin sheets with their respective full marches, then draws the original
court again to check that the second volume left the first one unchanged.

See the [implementation guide](../README.md) for full commands and
error definitions. Run timed tests separately. The comparison jobs
write into the ignored `target/chordlight/` directory. Select the intended
figures explicitly when updating the publication. The optional studio scan stays outside the site. The gallery renders
credit the Stanford University Computer Graphics Laboratory. Keep
[Stanford’s terms](../docs/models/LICENSE.txt) with its derived field.
Credit Musée Saint-Raymond / IMA Solutions for the [CC0 scan of Marcus Aurelius](../docs/models/roman-LICENSE.txt).

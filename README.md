# Rayloom

**Working draft after v3.1 · 14 December 2026**

Read the [PDF](docs/rayloom.pdf) or open the [illustrated study](docs/index.html). This revision includes a [prior-art review](paper/prior-art.md), a controlled glass benchmark and the [paired measurements](docs/glass-ablation.csv). Appendices Q and R cover [moving-light timings](docs/shadows.csv) and checks on unfamiliar geometry. The preprint and software have independent version numbers.

[![Preprint DOI (all versions)](https://zenodo.org/badge/DOI/10.5281/zenodo.25172851.svg)](https://doi.org/10.5281/zenodo.25172851)

**[▶ Play here](https://tavurth.github.io/rayloom/)** · [Read the illustrated report](https://tavurth.github.io/rayloom/#abstract) · [Download the PDF](docs/rayloom.pdf) · [Rebuild the publication](paper/README.md)

How much light transport can a renderer reuse? Compare a scalar reference
with cached light, bundles of rays and an interactive GPU preview.
Kick balls into a room of mirrors and walk through a cloud shaped like the Stanford Bunny.

<a href="https://tavurth.github.io/rayloom/">
  <img src="docs/figures/cloud-court.png" width="49%" alt="Play Rayloom on the court with glass balls and a cloud rabbit">
  <img src="docs/figures/cloud-gallery.png" width="49%" alt="Explore the mirrored gallery with jade, porcelain and cloud rabbits">
</a>

## What got faster

The [revised paper](https://tavurth.github.io/rayloom/#where-the-bake-gets-faster)
adds the gallery and the experiments below. All timings here are local measurements on an Apple M4 Max.

| Work measured | Before | After | Where the saving comes from |
| --- | ---: | ---: | --- |
| Classify cells for the CPU lighting bake | 4.606 ms | 0.419 ms | One inside test per uninterrupted stretch of unmarked cells |
| Convert the Stanford scan to a distance field, offline | 1.73 s | 32.9 ms | Scanline winding, triangle distances and separable distance transforms |
| Draw the 96-ball mirror room, six camera bounces | 9.995 ms | 5.167 ms | Reject balls outside each ray segment before testing intersections |

The elevenfold change covers only classification. The offline conversion
produces geometry once. Only the last row measures a draw, including CPU
setup, submission and GPU completion at 1536 × 1536. See the
[measurement record](paper/README.md#measurement-record) for revisions and samples.

## Citation for the released preprint

Rayloom was published under its former name in version 3.1. Use the original title when citing that edition.

Whitty, W. H. (2026). *Rayloom: Reusing Light Transport Across Rays and Frames*
(Version 3.1) [Preprint].

The [Zenodo DOI for all versions](https://doi.org/10.5281/zenodo.25172851) points to the latest release. The [archived v1.0.0 preprint](https://doi.org/10.5281/zenodo.25172852) has a separate citation.

See [CITATION.cff](CITATION.cff) for citation metadata and [LICENSE](LICENSE) for the software's MIT license.
The arena uses a [separately licensed distance field](docs/models/LICENSE.txt)
derived from the Stanford Bunny by the Stanford University Computer Graphics
Laboratory. Stanford permits free redistribution with credit and requires
permission for commercial use of the model or its images.

## Quick start

With Rust and Cargo installed, run these from this directory.

```sh
cargo test --locked --release
cargo run --locked --release --features gpu -- --spin --shells
```

Press **G** for the arena, **S** to back through the mirror doorway and
**J** for the jade gallery. **Tab** opens the sliders. **N** shuffles the extra balls and lights.
For a short CPU-only example try `cargo run --locked --release -- --glass target/rayloom 256 8`.
Full benchmark settings take longer. The built-in scenes need no external models.

## Use the CPU library

Run `cargo test --locked --no-default-features` to exercise the library
with no external dependencies. For a sibling checkout use
`rayloom = { path = "../rayloom", default-features = false }` under
`[dependencies]`. The default `demo` feature enables the executable and
examples. The `gpu` feature includes the demo.

[`EndpointMasks`](src/endpoints.rs) builds one axis of the segment index.
The CPU tree and the arena use its integer masks to reject unreachable
objects. The arena uploads the same rows to the GPU.

The caller traces rays and resolves receiver addresses. Three operations
can then run without scene geometry.

- [`relight`](src/lib.rs) combines independent source responses, in order.
  The gallery uses four RGB sources. A sun and sky pair needs two.
- [`diffuse::gather`](src/diffuse.rs) sums equal-weight samples for one
  receiver. A path through a mirror costs two hits. The Cornell renderer
  supplies the last two passes and handles emissive hits separately.
- [`over`](src/lib.rs) adds a segment's integrated light to the transmitted
  background. The shell renderer uses it to compose adjacent intervals.

[`TRANSPORT_WGSL`](src/transport.wgsl) supplies the RGB functions
`rayloom_pair` and `rayloom_over` as shader source without bindings. The
[cloud renderer](src/gpu/cloud.rs) prepends it to its own compute shader.

## Play in a browser

The Pages header runs the same Rust arena and WGSL as the desktop viewer.
From this directory, use `python3 -m http.server 8000 --bind 127.0.0.1 --directory docs`,
open [localhost](http://127.0.0.1:8000/) and choose **Play arena**.
Play captures the mouse where supported. Move to aim, click to kick and
press Esc to release the mouse. Drag and tap also work without capture.
Touch devices with a coarse primary pointer and no hover start with 24 balls
and four bounces. The canvas renders at up to 1.5 pixels per CSS pixel on
these devices. Other browsers use the display pixel ratio and start with
96 balls and six bounces. The live slider allows 1 to 64 bounces, and
**Settings** allows 3 to 256 balls on either profile.
Press **J** or tap **Rabbits** to visit the gallery and again to return to the court.
**V** cycles through the rabbit, Marcus Aurelius and Selene. **T** toggles a cobalt
pattern on the centrepiece. The same controls are buttons on touch screens.
Keyboard input applies while the canvas is focused. The browser reports
frame intervals measured with requestAnimationFrame. They include display
pacing and can differ from the native offscreen times in the paper.
Use **Exit** to pause the match and return to the title. The mirror room section compares the recorded views. See the
[web build instructions](paper/README.md) to refresh the WebAssembly binary.

## Dependencies

The renderer uses glam, rayon
and png. The strip writer uses ab_glyph with a system font. Set
`CORNELL_FONT` to a TrueType font path if the default fonts are unavailable.
The CPU renderer has no GPU dependencies by default. The optional GPU
preview is also independent of Bevy, game geometry and game lighting.

## Source map

Start with a scene name and follow it across folders. For example,
`shells` means the closed triangle meshes used to study scattering.

```text
rayloom/
├── README.md               Experiments, commands and limitations
├── docs/                   GitHub Pages site, images and PDF
├── paper/                  Source and publication templates
├── web/                    Rust WebAssembly adapter and browser tests
├── Cargo.toml              Optional gpu feature for the preview and window
└── src/
    ├── lib.rs              Public CPU API for relighting and diffuse transport
    ├── main.rs             Command-line dispatch
    ├── scene/              Geometry, materials, light sources and cameras
    ├── reference/          Baseline Cornell and mesh path tracers
    ├── cpu/                Accelerated rendering
    │   ├── bundles/        Classify groups of camera rays
    │   └── shells/         Surface grid, radiance bake and volume transfers
    ├── gpu/                GPU lookup, preview pipelines and WGSL
    ├── shared/             Film sampling, optics, path walks and counters
    ├── benchmarks/         Comparisons, timing, error images and strips
    ├── window/             Scene selection, input and background rendering
    └── game/               First-person arena and ball physics
```

### Trace one experiment

1. Read [the mesh studio](src/scene/shells.rs) for the camera, lighting,
   material and film samples. [The common path walk](src/shared/path.rs)
   defines how rays reflect, refract and scatter.
2. Compare [the scalar reference](src/reference/shells.rs) with
   [CPU beam plans](src/cpu/shells/mod.rs). The reference can search the
   mesh at each step. A beam plan can reuse a decision across many pixels.
   [The transfer comparison](src/benchmarks/transfer.rs) shows which
   inputs and work counters each variant uses.
3. Follow [the CPU bake](src/cpu/shells/radiance.rs) into
   [the GPU preview](src/gpu/preview.rs). The preview approximates scattered
   light with a lookup. Read [what the timings cover](#interpreting-the-timings)
   before comparing it with full paths.

### Extend the experiment

- **Add a viewer model.** For a single mesh, use `--spin --mesh FILE.ply`.
  For a built-in variant, follow `Model::torus` in [models.rs](src/scene/models.rs)
  and register it once in [the scene list](src/window/scenes.rs). The three
  viewer modes will share its geometry and camera.
- **Try another solver.** Start with the same scene and film samples. Compare
  linear RGB before display conversion. Keep setup time separate from render
  time and record which paths the method approximates. See
  [the shell comparisons](src/benchmarks/shells.rs) for examples.
- **Change interaction.** [Viewer controls](src/window/controls.rs) select
  renderers and scenes. [Game rules](src/game/mod.rs) and
  [court drawing](src/game/render.rs) live together outside the experiments.

## Reproduce the comparisons

From the repository root, render the six scene comparisons and the relighting strip with

```sh
cargo run --release -- --compare target/rayloom 768 256
```

The last three arguments are the output directory, square image width
and samples per pixel (spp). The command shows the defaults. Without a
mode flag, only the Cornell path tracer runs. It writes `direct.png`
and `reference.png` from the same paths.

Run the two comparison jobs separately for per-scene measurements.
Keep timing runs serial, including the ignored tests within a binary.

```sh
cargo test --release -- render_comparisons --ignored --nocapture
cargo test --release -- render_gallery --ignored --nocapture
```

## Reading the strips

For each pose, the four captions give elapsed CPU render times in ms.
The first three panels use the requested sample count. Compare the middle
two for the same camera rays, resolution, exposure and six-hit limit.
The last panel shows how the accelerated method looks at one sample per
pixel. Aliasing is particularly visible in small mirror reflections.

For the six scene comparisons, render times include camera rays,
intersections and writing linear RGB in memory. The one-sample panel
reports the median of eleven renders after a warmup. The other three
panels each time one render. Setup or update time appears separately.
Encoding PNGs, drawing labels and computing errors are outside both times.
The console lists resident cache bytes including allocation capacity,
excluding scratch buffers, the working images and the previous cache
during replacement. The error image shows absolute linear channel
differences multiplied by four before the common display transform.
MAE and RMSE use unscaled linear RGB. The reference has finite sampling
noise and the errors include it.

The accelerated renderers [project object bounds](src/shared/film.rs) into
8 by 8 pixel tiles once per render. A tile gives all of its camera rays
a conservative candidate mask. Reflections take a new direction and
leave that mask behind.

## Cornell box

See `base-strip.png`, then `light-strip.png` with the ceiling panel moved,
then `block-strip.png` with the short block moved as well.

The [scene](src/scene/cornell.rs) has two rotated blocks, coloured diffuse walls
and a mirror sphere. The [reference](src/reference/cornell.rs) samples the area
light at each diffuse hit, with cosine-weighted diffuse bounces and ideal
mirror reflections. Direct light includes mirror views of directly lit
surfaces. Bounced light colours the ceiling and the front of the short block.

The [octree](src/cpu/shadow.rs) partitions the room top down around diffuse
receivers. Each cube inherits 64 visibility decisions for the light panel.
Bounds on the family of segments to each lamp sample settle clear and
blocked directions. Individual rays resolve uncertain cases. Empty
children have no storage. The builder publishes the results in a
[face directory](src/cpu/field.rs) and discards the tree.

The [transport solver](src/cpu/transport.rs) caches 256 directional links per
surface sample and exchanges energy for up to six hits. The 64-cell room
edge gives roughly 3 cm sample spacing. Links use nearest receivers.
The final read interpolates four samples with buried points excluded.
Same-face filters pool indirect and reflected lamp contributions. This
can soften contact detail. Mirror views still trace a reflection ray.

For more than four samples per pixel, a tile with no candidates allows
a further shortcut. If the pixel corners all enter the room and hit the
same wall, every subpixel ray intersects that plane. The renderer keeps
all samples and tests the ceiling light at each intersection.

A change in light colour or intensity scales the response. Moving the
panel rebuilds visibility and reuses links. Editing either or both blocks and the mirror
sphere [retraces links](src/cpu/transport/motion.rs) that could intersect
the old or new geometry, including paths via the mirror. The field still
updates direct visibility and propagates indirect lighting throughout
the room. A resize can reuse links when the receiver layout stays
stable. A change to any face's start address, width or height triggers
a full retrace. This cache still uses the Cornell room's surface model.

Run `cargo test --locked --release motion_cost -- --ignored --nocapture`
to compare ten updates against fresh bakes at side 64 and 256 directions.
On an M4 Max, the block edit retraced 21.3% of links and took 15.98 ms
versus 32.85 ms for a fresh bake. The sphere edit retraced 9.5% and took
13.03 ms versus 32.77 ms. The test checks links and lighting for equality.

The separate CPU lookup benchmark starts from known diffuse
hits and includes addressing, interpolation and RGB writes. Its median
and the visibility medians cover eleven runs each after a warmup.

## Segment masks for moving objects

A ray can hit a shape only if its segment overlaps the shape's bounds
on all three axes. The [shared index](src/shared/segments.rs) takes a
stream of object IDs, centres and half extents. For each axis it sweeps
the lower endpoints forward and the upper endpoints backward across 16
bins. Lookup combines six masks, one per endpoint per axis. Ties and
out-of-range coordinates keep potential hits. The caller supplies a
conservative bound and performs its own exact test on every survivor.

The [CPU tree](src/shared/segments/tree.rs) fits a separate grid to each
node. It splits groups of more than 32 objects at the median along the
longest spread of centres. Each branch mask selects children and each
leaf mask selects original object IDs. Objects can be sparse, distant
or unevenly distributed. Rebuild the tree when the bounds change.

```rust
// Each entry is a unique usize ID, a Vec3 centre and nonnegative Vec3 half extents.
let tree = crate::shared::segments::Tree::build(objects);
tree.visit(start, end, &mut |id| {
    // Perform the exact segment test for this ID and keep the closest hit.
});
```

The hierarchy accepts more than 32 objects. The CPU gallery adapter still
uses a single 32-bit hit mask. The arena has its own fixed GPU layout.

* The [arena](src/game/frame.rs) builds 3 KiB of segment masks per draw
  for up to 256 balls. Each group of 128 IDs fits its own grid to live
  ball bounds, including balls beyond the opening room. The
  [GPU](src/shared/segments.wgsl) reads the masks 128 bits
  at a time and tests IDs in order. It clips the lookup segment to the
  highest occupied point, keeping the original ray for intersections.
  Statue bounds go through the existing
  sphere test before distance marching.
* The [CPU comparison](src/benchmarks/gallery.rs) uses one 32-bit word
  per bin for spheres and rotated panels. It uses camera tiles for the
  first hit and bounds reflected segments by the next wall. The command
  below writes a comparison strip and an error image. The original
  angular index remains available in the mirror experiment.

```sh
cargo run --locked --release -- --segments target/rayloom 256 16
cargo test --locked --release -- reflected_paths_match_full_scan
cargo test --locked --release --features gpu -- shared_interior --nocapture
```

## Walk through the clouds

![The Stanford Bunny under three viewing and lighting conditions](docs/figures/cloud-gpu-strip.png)

On the [web](https://tavurth.github.io/rayloom/), select **Play arena**.
In the native viewer press **G**. Walk through the white rabbit to the
right of the goal. Press **J** to visit four more in the gallery, or
back up with **S** through the mirror room. Both players and balls pass
through the clouds. Mirrors and glass can send a ray through them again.

The [solver](src/cpu/streams.rs) samples the two angular dimensions of
incoming light in 26 directions at each occupied 3D location. For a
neutral cloud, it solves three sky patterns together, one per colour
channel. The [camera](src/gpu/cloud.wgsl) can move and change the colour
and strength of those patterns without repeating the eight scattering
orders. A coloured medium needs separate colour responses. Changing
the density, material or set of sky patterns requires a new bake.

```sh
cargo run --locked --release -- --streams target/rayloom 384
cargo run --locked --release -- --cloud target/rayloom 640
cargo run --locked --release --features gpu -- --cloud-gpu target/rayloom 640
cargo run --locked --release --features gpu -- --bake-cloud target/rayloom
```

The first command rotates the sky and camera independently. The next
two draw the experimental cloud on CPU and GPU. The last regenerates
the arena volume with 28% of the experimental extinction. The game
loads the copy in [docs/models](docs/models/LICENSE.txt). Its 4,278,744
bytes contain one occupancy bit per voxel and eight bytes per stored
sample. All five rabbits share a single 16 MiB texture at runtime.

The [arena shader](src/game/clouds.wgsl) clips the march to the occupied
part of the ray using four horizontal bands. It fetches four samples
together and composites them in order. Each native renderer keeps the bounds
with its volume. The GPU test compares the clipped and full marches pixel
for pixel in the gallery and on two disconnected sheets one voxel thick.
It also checks that loading the second volume leaves the first image unchanged.

```sh
cargo test --locked --release --features gpu viewer_frames -- --ignored --nocapture
```

Moving lights use an approximation at the mean absorption depth. See [the arena results](https://tavurth.github.io/rayloom/#five-clouds-in-the-arena)
for timings including reflections and glass.

## Two-way transport through a volume

```sh
cargo run --locked --release -- --operators target/rayloom 384
cargo test --locked --release operators
```

The [experiment](src/benchmarks/operators.rs) moves a glowing ring through
the Stanford Bunny and the [Marcus Aurelius scan](docs/models/roman-LICENSE.txt)
and changes illumination at both ends. It writes a PNG strip and per-update
CSV for each view. The strip shows individual draws. The terminal reports
medians over eleven changes after one warmup. The three methods rotate
order. Image output and error checks are outside the timings.

Each pixel has a fixed chord of 128 samples. The [solver](src/cpu/operators.rs)
keeps two opposite streams of RGB light. A region has front and back
reflectance and reciprocal transmission. If the back of region A reflects
a fraction a and the front of B reflects b, each round trip retains ab.
The total contribution scales by 1/(1 − ab) per channel. The model assumes
loss or escape. It excludes perfectly trapped cavities.

We merge adjacent regions in a balanced tree, then pass sensitivities
back down to find the gain from each possible light depth to the eye.
The tree can now be discarded. Each ray keeps its boundary response,
a 128-bit mask and gains for the distinct gaps. Moving a sheet within
empty space leaves its gain unchanged. Counting the occupied bits up to
the sheet gives its address, including inside disconnected shapes.

The control solves every layer from back to front. A second control uses
the same occupancy masks as the lookup and skips vacuum. Both must agree
exactly. The benchmark reports the largest per-frame linear RGB RMSE and
largest absolute channel difference from the sweep. The setup comparison
uses packing for both sparse methods and charges the hierarchy to the
lookup. Response bytes include masks, offsets, roots, tile descriptors
and gains. The input volume, sampled columns, reference material IDs,
temporary tree and output image are separate.

The two-stream model allows repeated reflections along one chord.
It cannot scatter sideways into another ray. The material coefficients
are illustrative. Changing geometry, material or camera rays requires
rebuilding the affected responses. These CPU timings describe relighting
in this experiment. The playable arena uses a separate GPU solver.

## Mirror gallery

See `gallery-strip.png`, then `gallery-light-strip.png` with the luminous
ring moved, then `gallery-ball-strip.png` with the large sphere moved too.

The [gallery](src/scene/gallery.rs) contains 24 spheres, six tilted mirror panels
and illuminated walls. Every surface emits or reflects. The first panel
shows only directly visible emitters. The reference follows each reflected
ray and checks every object. The [directional index](src/cpu/angular.rs)
uses three origin coordinates and two direction coordinates on a cube
face. It rejects unreachable objects top down and publishes a 32-bit
candidate mask per cell and angle. Each reflected ray reads a mask and
checks the surviving shapes exactly. It can also exclude the convex
object it just left. This tests acceleration of specular
rays separately from the Cornell diffuse cache.

Moving the ring changes a wall's emission pattern and leaves the index
valid. A displayed 0.00 ms means the edit fell below the displayed
precision. Moving a sphere rebuilds the index. The full scan and indexed
tracer share intersection and material code, so agreement checks the
index specifically.

The [metal model](src/shared/metal.rs) uses Schlick Fresnel with RGB reflectance
at normal incidence. Polished silver stays sharp. The side panels, gold
and copper use different GGX roughnesses. Each glossy reflection samples
one visible microfacet from a spherical cap and applies Smith masking.
This costs more than an ideal mirror and adds sampling noise, most
visible in the one-sample panel. The material parameters are illustrative.

## Relighting a fixed view

In [the fixed-view experiment](src/cpu/relight.rs) the left lights, right
lights, key and fill each have an independent RGB setting. The tracer
sums each circuit's contribution to every pixel over the same paths,
including mixed emission on the halo. At 768 square this takes 27 MiB
for four RGB vectors per pixel. Changing any combination of powers and
colours takes four component-wise products and a sum per pixel. This
works in linear light, before the display transform.

In `gallery-relight-strip.png` the first panel lists the bake time after
index construction. The middle pair compares a fresh full trace with
the recombined dusk lighting. Floating-point summation order changes,
so the log reports mean and maximum absolute linear channel error. The
three recombination times are medians over eleven updates after a warmup,
including output allocation and writes. They exclude tracing and baking.
A camera, resolution, sampling, material, geometry or emitter placement
change requires a fresh response bake, even if the ray index still fits.

## Ray bundles

Use `--bundles` for all three scenes or `--glass` for the optical bench.
The other arguments follow the original command. This test renders and checks all three at 768 square and 256 spp.

```sh
cargo test --release -- render_bundles --ignored --nocapture
```

In each `*-bundles-strip.png`, read left to right. Full trace checks
each object. Accelerated uses the existing diffuse field in the Cornell
box, the original directional index in the gallery, or indexed secondary
rays on the glass bench. Ray bundles includes building and classifying
camera tiles, evaluating all the original samples, writing linear RGB
and recording first-surface decisions. The log gives field and index
setup separately. All comparisons check exact linear pixel equality
against the accelerated method. The Cornell field still approximates
diffuse bounce lighting. The two specular scenes also print the error
against full search with the same optics and depth limit.

A [volume](src/cpu/bundles/volume.rs) bounds positions and two directional
slopes. Perspective starts with one eye and a cone. Orthographic starts
with a box of origins and parallel directions. The builder splits
uncertain 8 by 8 tiles into four children, carrying candidate masks
down to individual pixels if needed. After a smooth room reflection
a box enclosing the footprint and a reflected cone give the next mask.
Rough and curved bounces can diverge immediately. The
[projected index](src/cpu/bundles/projected.rs) intersects two masks,
one for each transverse slope, using 1.5 MiB for 32 bins per axis.
It may retain an object at incompatible depths in the two projections.
An exact intersection test rejects those candidates.

The fourth panel maps the first decision. Brightness within a class
comes from the rendered image.

| Colour | Counter | Work |
| --- | --- | --- |
| Grey | constant | Known sky or uniform emitter |
| Teal | plane | Known plane, still sampled for lighting |
| Blue | curved | Known sphere, still sampled for normals and depth |
| Orange | searches | Unresolved, each sample searches for the first hit |

These four sample counts add to width squared times spp. They do not
include the separate secondary ray count. Bundle nodes and conservative
object tests are counted separately. A shared reflected mask saves
direction lookups but still requires per-ray intersection tests.

## Glass bench

`glass-indices.png` labels the nine cells of the same orthographic
render shown in `glass-bundles-strip.png`. A repeating emissive test
chart keeps the target, radius and distance identical. The upper left
cell has the same index as air, so that interface disappears. The
remaining indices are illustrative. The spheres can see each other.

[Dielectric optics](src/shared/optics.rs) uses Snell refraction
and unpolarised Fresnel power at each interface. The tracer follows
both branches, including internal reflections. Inside a solid sphere
the next interface is one chord away. The six-segment budget truncates
long paths. Indices are constant across RGB, with no absorption,
dispersion or caustics on diffuse receivers.

## Closed meshes and participating media

`--shells` draws a prism, cut gem, torus and twisted solid against the
calibration chart. `--mesh FILE.ply` draws one imported model with large
softboxes and an amber strip. Both use the same triangle and volume
transport code. Example runs from the repository root follow.

```sh
cargo run --release -- --shells target/rayloom 768 256
cargo run --release -- --mesh target/rayloom/bunny.ply target/rayloom 768 256
```

The full rendering tests are `render_shells` and `render_mesh`. The latter expects the optional scan at the path above.

### Optional research input

The Stanford Bunny scan is by the Stanford University Computer Graphics
Laboratory. [Stanford's terms](https://graphics.stanford.edu/data/3Dscanrep/)
allow research use and require permission for commercial use. The gallery uses a
distance field made from the original scan. The optional studio test
below uses a separate repaired mesh, which is excluded from this repo.
The original scan has five
openings. [MeshLabXML's repaired version](https://github.com/3DLIRIOUS/MeshLabXML/blob/master/models/bunny.txt)
has a filled chin and a flat base. Fetch it separately for a local
research run. The renderer never downloads anything.

```sh
mkdir -p target/rayloom
curl --fail --location 'https://raw.githubusercontent.com/3DLIRIOUS/MeshLabXML/master/models/bunny_flat(1Z).ply' -o target/rayloom/bunny.ply
shasum -a 256 target/rayloom/bunny.ply
```

The tested 64,566 triangle file has SHA-256
`3150e0e57a0740ad1de7ba70c19c22109b86905404dc84a262ea033890ec319a`.
The small [reader](src/scene/models.rs) accepts Z-up binary
little-endian PLY with LF headers, float XYZ and triangle lists with
uchar counts and int indices. It fits the mesh to the view and checks
indices, degeneracy, opposite edge pairs and positive signed volume.
Use outward-wound closed solids without overlaps or self-intersections.
Edge pairing alone cannot detect intersecting surfaces. A torus has a
continuous surface around its hole. A missing triangle would leave the
inside state ambiguous on a path that should have crossed that face.

### Reading the two strips

`mesh-strip.png` and `shells-strip.png` compare individual BVH searches
and bundled clear glass, followed by pure absorption and then multiple
scattering. Each panel times one CPU render. Setup, PNG writing and
comparison are separate. The two clear panels must agree exactly in
linear RGB. The small regression test checks all three materials against
individual searches with the same random sequence.

For the orthographic camera a beam's footprint on a planar facet is
a parallelogram. [Project its two half-edges](src/scene/mesh.rs)
and bound the three barycentric coordinates and hit distances. If all
rays hit the same facet first, the normal is constant. The reflected
rays stay parallel to each other, as do the refracted rays. Pass the
projected footprint along both branches for up to three segments.
Each sample still computes its own exact depth and radiance.

At edges the builder splits camera tiles down to a pixel. Ambiguous
beams keep up to eight candidate triangles in traversal order. Overflow
uses the surface grid in the bundled renderer. The log's `primary_lists` is a subset of `searches`.
`secondary_lists` and `shared_secondary` are disjoint subsets of
`secondary`. Only the latter has a single known answer for that segment.
All remaining secondary segments query the surface grid.

The mesh experiment samples one Fresnel branch per hit at index 1.46
and truncates paths reaching a sixth boundary. Facet normals stay flat.
The [64 cubed field](src/scene/medium.rs) gives local extinction.
Only path segments inside the surface consult it. Delta tracking samples
free paths at the maximum rate and accepts collisions with probability
equal to local rate divided by maximum rate. In the absorption control,
the first accepted collision ends the path. In the scattering panel,
each collision multiplies throughput by RGB albedo (0.63, 0.94, 0.85)
and picks a new direction uniformly on the sphere. This discards the
old beam plan. Light can enter and leave at different locations.
The result has Monte Carlo noise and loses energy on long paths.

### Restarting a ray after scattering

The camera beam ceases to describe a path when a collision sends it
in a random direction. The [surface grid](src/cpu/shells/grid.rs)
lets it start again anywhere inside the normalised cube. The grid
shares the medium's 64 by 64 by 64 coordinates. For each cell it
lists the triangles touching the padded cell, in the same order as
the reference BVH. A separating-axis test removes triangles whose
bounding boxes reach the cell but whose surfaces miss it.

During the lighting bake, the solver tests the first centre of each
uninterrupted row of surface-free cells along X. The entire run shares
the same inside/outside result, since no surface intersects it. A stamped
cell ends the run. This saves classification work without changing the
sample count or the scattering calculation.

Each cell also stores eight bytes, one for each combination of signs
of the ray direction. A byte gives the side length in cells of the
largest cube free of triangles extending from that cell in those
directions. Zero means the cell has candidate triangles. The builder
sweeps the grid once per octant. In a free cell, take one plus the
smallest width among its seven forward neighbours. Their overlapping
cubes cover everything except the starting cell. A scene boundary
limits the width to one along its outward direction.

For a free cube the ray can jump to its exit plane in one step.
For an occupied cell the search accepts hits only through that
cell's exit. Otherwise a facet seen a cell early can incorrectly win
a depth tie at a shared edge. Triangle depths still come from the
original ray. The log counts all searches through this grid as
`grid_walks` and advances spanning cubes wider than one cell as
`grid_jumps`.

A surface-free cube can contain participating material. First find
the exit surface, then sample the medium along the full segment,
including any skipped cells. This keeps the reference's treatment of
a failed exit and consumes the same random numbers. The grid stores
geometry only and can be reused across changes to the medium or lights.
Rebuild it when the mesh changes. The grid's reported memory excludes
temporary construction buffers and the BVH, which still classifies beams.

For the full scattering check, use the optional research mesh above and run

```sh
cargo test --release -- compare_scattering --ignored --nocapture
```

This times the same beam renderer twice per scene, first with BVH
searches and then with grid searches. The test requires exact linear
RGB equality, equal collision counts and equal secondary segment
counts before writing `shells-scattering-strip.png` and
`mesh-scattering-strip.png`. Grid setup is reported separately.

## Reusing scattered light

Use `--radiance` for the procedural shells or `--radiance --mesh FILE.ply`
for a closed scan. Both accept the usual output directory, image size
and sample count. The sample count sets both camera samples per pixel
and launch directions per probe. The left panel of each
`*-radiance-strip.png` traces every scatter. The right panel times
the complete camera render using a precomputed field. The caption
lists the separate field bake time. Both use the same surface grid,
triangle normals, camera samples and material. The loader reads
positions and indices. One normal per triangle directs both reflection
and refraction, so faceted highlights can remain visible even in the
absorption-only render.

After an isotropic scattering event, the distribution of the outgoing
direction is independent of the incoming ray. The [field](src/cpu/shells/radiance.rs)
estimates mean continuation radiance for this distribution at shared
corners of the medium's cells. Only surface-free interior cells qualify.
The first oriented crossing from the cell centre distinguishes solid
from air. A padded triangle touching the cell excludes the entire cell.
In a thin feature the tracer can therefore continue all the way to
escape or encounter an eligible scatter later.

Each probe launches stratified directions on the sphere and follows
the same stochastic walks as the reference, with one interface already
consumed. Bin escaped RGB by the number of additional interfaces crossed.
Prefix sums give the means for one through four remaining crossings,
dividing by all launches including failed paths. A path with no crossing
left cannot escape from inside. The camera follows ordinary paths up
to an eligible collision, applies the current collision's albedo once,
then interpolates eight probes at the appropriate budget. Clear rays
and paths without a scatter never use the approximation.

The field is independent of the camera. Rebuild after changes to
geometry, lights, extinction, albedo, refractive index or depth limit.
The stored RGB assumes isotropic scattering. Directional scattering
would need more information. Interpolation introduces spatial bias
and nearby pixels share probe noise. The reported bytes cover the
retained address table, corner indices and RGB records. Construction
scratch, surface grid, mesh and medium are separate.

With the local research mesh, the two repeatable comparisons are

```sh
cargo test --release -- compare_radiance --ignored --nocapture
cargo test --release -- radiance_accuracy --ignored --nocapture
```

The first command also writes `*-error-x4.png`, the absolute linear
difference multiplied by four before display mapping. Both images
contain sampling noise. The second compares both 256 spp estimates to
an independent 8192 spp trace at one randomly chosen pixel in each
8 by 8 tile of the same 768 square frame. The log reports linear RGB
root mean square error and signed mean difference over all 9216 pixels.

## Integrating and caching volume transfers

Use `--transfer` or `--transfer --mesh FILE.ply` with the same optional
arguments as `--radiance`. Each `*-transfer-strip.png` shows three CPU
renders using one light bake. The panels time the existing first-scatter
lookup, analytic integration and the same integration with reuse. Cache
construction is inside the third timing. The field bake is separate.
The previous rendering modes remain available for comparison.

[Integration](src/cpu/shells/transfer.rs) walks a straight segment
up to the actual mesh hit, splitting at voxel planes. Each cell has a
constant extinction rate. Along the ray, the trilinear continuation
light is a cubic in fractional distance u. For optical depth x, integrate
each power from zero to one with weight x exp(-x u). Four exponential
moments suffice. For thin cells a series avoids subtracting nearly
equal terms. A transfer stores source RGB S and transmission T, with
the collision albedo applied once to the accumulated source. Near and
far transfers compose in order as (S1 + T1 S2, T1 T2).

A gap is an interval without interior probes. Draw one exponential
optical distance and consume it only in gaps. A collision there uses
the transfer up to that gap, then continues in a fresh random direction.
Survival through gaps is already sampled, so only the integrated cells
contribute to T. Fresnel choices and the light bake are still sampled.
Integration removes the random first collision in probed cells, but
also visits every such cell and continues attenuated paths to surfaces
where the previous estimator often stopped early.

The [cache](src/cpu/shells/transfer/cache.rs) stores composed
transfers for straight paths between mesh hits. Each record also holds
the transfer preceding each gap. Reuse requires identical entry and
exit triangles, direction and interface count. Both endpoints must lie
within 1/16 of a voxel width of the stored endpoints. Nearby rays
approximate the interior integral by the stored one and rescale gap
lengths to their own chord. Each draws its own gap collision and uses
its own geometry. The distance threshold limits displacement, with no
guarantee on radiance error near a sharp change in extinction. More
than ten gaps bypasses storage. Each active pixel has up to 48 records
for its samples. Nothing survives a change of pixel or frame.

For both scenes with the local research mesh, run

```sh
cargo test --release -- compare_transfers --ignored --nocapture
cargo test --release -- radiance_accuracy --ignored --nocapture
```

The strip reports reuse error relative to integration across all pixels.
The separate accuracy check compares all four estimators, including
full tracing, to the same 8192 spp reference subset described above.

Use `--orbit` with the same arguments for three orthographic views
from the front and at 20 and 40 degrees around the vertical axis.
The camera rotates in world space. The object, lights, extinction
and scattered-light field remain fixed. The three frames share one
bake. Every frame recomputes visibility and fills new per-pixel
transfer caches. Unresolved camera rays starting outside the voxel
cube use the BVH to find the first surface. This experiment checks
view independence at discrete angles. It does not measure temporal
stability, dynamic lights or GPU frame times.

```sh
cargo test --release -- orbit_bunny --ignored --nocapture
```

## GPU scattering and turntable

Build the optional GPU renderer and open the local research mesh with

```sh
cargo build --release --features gpu
target/release/rayloom --spin --mesh target/rayloom/bunny.ply
```

The default window is 768 logical pixels square. Rendering follows its
physical pixel size, including 1536 square on a 2x display. The camera
orbits once every 15 seconds. Use `--shells` without a local mesh to
start on the faceted shapes. All window scenes use the mesh studio.

| Key | Viewer |
| --- | --- |
| Tab / Shift+Tab | Cycle GPU, CPU transfer and scalar reference in either direction at the current angle |
| Left / Right | Switch between the supplied mesh, faceted shapes and torus |
| Space | Pause or resume the GPU orbit |
| G | Enter the first-person arena or return to the same view |
| Esc | Close the window |

Each scene gets one bake at startup. For comparisons, the title reports
which renderer is visible. The GPU holds the pose until the first
full-resolution CPU pass arrives. The worker replaces that one-sample
preview in bands using the requested sample count (default 256 spp).
Switching away cancels work and preserves finished bands. Resuming
the orbit or changing scene invalidates both stills. CPU comparisons
can take a while at Retina resolution. A sample per CPU pixel is a
camera path, distinct from the directions used to bake each probe.

### Running independently of display refresh

`target/release/rayloom --spin --shells --uncapped` removes the 60 fps
application timer for orbit and play. The viewer requests Immediate
presentation first, then Mailbox. If only FIFO is supported, presentation
still waits for display refresh. The console prints the selected mode and
the submission rate every two seconds. The display still refreshes
at its own rate. Immediate presentation can tear and uses more power.
For GPU timing without presentation use the offscreen jobs below.

### First-person arena

From the repository root, build and open the viewer with the built-in
models. No mesh download is needed.

```sh
cargo run --release --features gpu -- --spin --shells
```

After a release build you can also run
`target/release/rayloom --spin --shells`. Press **G** to enter the
arena. Kick all three gold balls into the amber goal. The illuminated
ring marks the ball in reach, and the lights above the goal count scores.

| Input | Action |
| --- | --- |
| WASD / left Shift | Move / sprint |
| Mouse or arrow keys | Look around |
| Space or left click | Kick in the direction you face. Look up to loft the ball. |
| Tab | Pause and adjust Bounces or Balls. Drag either slider, or select with ↑/↓ and adjust with ←/→. Play or Tab resumes. |
| B | Cycle the secondary mirror limit between 2, 4 and 6 |
| T | Toggle the painted surface on the centrepiece |
| V | Cycle through the rabbit, Marcus Aurelius and Selene |
| J | Jump between the court and the jade gallery, keeping the current match |
| M | Toggle mirrors on the four walls of the main court |
| N / Shuffle | Restart with new light paths, ball positions, sizes and finishes |
| R | Restart the current layout with the same count |
| Esc | Release the pointer. Click to recapture, or press Esc again to exit. |
| G | Return to the viewer at the same angle |

Walk backwards from spawn with **S** through the cyan doorway to enter
the [mirror room](src/game/mirrors.wgsl). Its ceiling, floor and walls
reflect the connecting rooms through their openings. Balls can roll through too.
Continue through the green doorway to enter the jade gallery. Four jade
and three glass rabbits share a single 2 MiB signed distance texture for
ray marching and collisions. Glass indices are 1.33, 1.46 and 1.67. The
shader follows up to three internal segments, then falls back to tinted
reflection. Jade uses a local estimate of scattered light. Secondary
hits on statues use simplified shading. The gallery was added after
the v1.0.0 measurements.

The source PLY lists 35,947 vertices and 69,451 triangles. Its faces
reference 34,834 vertices. Closing five openings yields 69,674 triangles.
The game samples one field for all seven instances, including their
reflections. Extra mirror paths cost ray queries and shading, with no
additional vertices. The optional studio mesh uses a different repair.

The central rabbit starts painted. Toggle **T** to see plain jade, or
**V** to see the [Roman bust of Marcus Aurelius](https://commons.wikimedia.org/wiki/File:MSR-Marc_Aur%C3%A8le-Ra61b.stl)
from Musée Saint-Raymond / IMA Solutions ([CC0, source and conversion](docs/models/roman-LICENSE.txt)).
Press **V** again for [Selene](examples/bake_statue.rs), an original procedural
bust. The three 2 MiB fields share one 3D texture. Rendering and collisions
select the same model. The cobalt decoration is our own. A [256 × 256 tile](src/game/glaze.rs)
supplies the pattern. Three planar samples blend by the local normal.
The nine mip levels occupy 87,381 bytes. Regenerate Selene with
`cargo run --locked --release --example bake_statue -- docs/models/bust.sdf`.

The [Roman converter](tools/roman.py) takes the museum’s 489,920-triangle
STL, checks its hash and turns the face toward the gallery entrance.
The [paired measurements](docs/finish.csv) include whole draws at 1536 × 1536
on an M4 Max. With six camera and two secondary bounces Marcus took
11.837 ms in jade and 11.775 ms painted. The difference changes sign at
six secondary bounces. See the [samples](docs/finish-samples.csv) or run
`cargo test --locked --release --features gpu texture_cost -- --ignored --nocapture`.

The [Stanford terms](docs/models/LICENSE.txt) ship with the bunny.
Keep the `docs/models/` folder with the native game. The browser loads
the three fields once at startup. To reproduce the rabbit from Stanford's archive
with Rust, run from the repository root.

```sh
mkdir -p target/rayloom
curl -fLsS https://graphics.stanford.edu/pub/3Dscanrep/bunny.tar.gz -o target/rayloom/bunny.tar.gz
tar -xOf target/rayloom/bunny.tar.gz bunny/reconstruction/bun_zipper.ply > target/rayloom/bun_zipper.ply
cargo run --release --example bake_bunny -- target/rayloom/bun_zipper.ply docs/models/stanford-bunny.sdf
```

The [converter](examples/bake_bunny.rs) caps scan holes, classifies whole
rows by winding and computes distances directly to triangles within 2.5
voxels. Farther out it uses three one-dimensional squared distance transforms
and subtracts half a voxel diagonal to allow for the surface footprint.
The result is smoothed and quantized to 128³ bytes. The older
[Python converter](tools/bunny.py) used nearest sampled tangent planes.
The two approximations differ slightly near the surface, which can change
fine highlights and refractions. Neither converter computes lighting.

The Bounces slider sets the mirror limit for camera rays from 1 to 64
(default 6). Press **B** or tap **Secondary** to set how many mirrors a
ray may visit after reflection or transmission at a ball, statue or floor.
The default is two. The main slider caps this setting. The next solid
object still receives simplified shading. Each reflection absorbs some light. A path that
reaches its limit ends with an estimate of the remaining sky light.

The desktop [arena](src/game/arena.rs) starts with 96 balls. The Balls slider spans
3 to 256 slots including the three gold targets. Dragging preserves the
score. Shuffling keeps the gold starting positions and resets the score.
The starting layout has clear glass with refractive indices of 1.33,
1.42, 1.52 and 1.76 alongside tinted glass, metal, luminous balls,
frosted glass and jade. Frosted glass blends refraction with diffuse
light. Jade estimates scattering along the refracted chord using coloured
attenuation and light from both sides. It does not run the studio bake.

Three [moving lights](src/game/lights.rs) per room follow seeded paths
on the simulation clock. Each has a bright core inside a soft halo.
The [shader](src/game/lights.wgsl) integrates each sphere's emission
along a ray up to the next surface, including reflected and refracted
views. Nearby surfaces receive approximate coloured light with the
partition blocking it outside the doorway. Balls also cast soft shadows
on surfaces. Each frame, the CPU bins possible blockers by direction
from each light. The shader intersects these masks with the segment
masks, then estimates coverage by each remaining ball. Glass and jade
tint transmitted light. This approximates direct lighting only.

The [120 Hz simulation](src/game/mod.rs) handles gravity, wall bounces,
ball collisions and contact with the player. [The arena shader](src/game/balls.wgsl)
traces analytic sphere intersections and secondary rays for reflections
and glass transmission. Contact shadows and the lighting of secondary
hits are approximations. This is a separate interactive experiment.
The mesh studio's static scattering bake and its timings apply only to
the viewer.

For the current court, jade gallery and glass views, run
`cargo test --release --features gpu -- gallery_cost --ignored --nocapture`.
This measures 96 balls and six primary mirror bounces at 1536 × 1536,
with two warmups and nine timed offscreen draws for each secondary limit.
This test uses plain jade. At two secondary bounces, median draw times
on an M4 Max with Metal changed as follows from commit `944381f` to
the build with ball shadows. These separate runs exclude simulation
and presentation.

| View | Before (ms) | With shadows (ms) |
| --- | ---: | ---: |
| Court | 3.176 | 4.378 |
| Gallery | 14.156 | 15.194 |
| Glass | 16.081 | 17.551 |

To isolate the shading cost, run
`cargo test --locked --release --features gpu shadow_cost -- --ignored --nocapture`.
Both pipelines prepare and upload the same masks. A shader constant
disables ball shadows in the control. The test alternates draw order
and measures 12 pairs after four warmup pairs at each fixed pose.
The last column gives the median of the within-pair differences.
These M4 Max Metal results predate floor culling and use the same
resolution and bounce limits as the table above. The second pose freezes the simulation 0.5 s after
a kick.

| Balls | Pose | Shadows off (ms) | Shadows on (ms) | Paired difference (ms) |
| ---: | --- | ---: | ---: | ---: |
| 96 | Opening | 3.432 | 4.324 | 0.913 |
| 96 | After kick | 3.383 | 4.268 | 0.891 |
| 256 | Opening | 5.567 | 7.551 | 1.874 |
| 256 | After kick | 6.545 | 7.789 | 1.288 |

The floor shader now intersects two masks for unit strips along X and Z.
Each mask covers both the contact shadow and its displaced lobe. Beyond
five times the square root of radius times height, each attenuation
factor rounds to one in single precision for balls at or above the floor.
Glowing balls and the selected ball stay in every strip.

With moving-light shadows enabled, the same benchmark gave these median
draw times on the M4 Max. Each entry is the median of three run medians,
reversing build order for the second pair. Both builds include mask
preparation and upload. The poses are fixed, with no simulation or
presentation in the timed interval.

| Balls | Pose | Full floor scan (ms) | Floor masks (ms) | Time saved |
| ---: | --- | ---: | ---: | ---: |
| 96 | Opening | 4.340 | 3.653 | 16% |
| 96 | After kick | 4.290 | 3.355 | 22% |
| 256 | Opening | 7.546 | 5.040 | 33% |
| 256 | After kick | 7.537 | 4.671 | 38% |

The gallery bounds each distance field with four horizontal bands.
Each ray keeps its original first sample and stops at the farthest
intersected band. A regression test checks the bounds against all three
packaged scans, including the support needed for trilinear filtering.
The [loader](src/game/gallery.rs) computes the four bands and the enclosing
sphere from the R8 distance samples once per atlas. Replacement scans
must use the existing 128³ format and distance encoding. The browser
invalidates cached bounds when it requests a new upload pointer.

To check new geometry, run the tests below. The first compares the tree
with exhaustive box overlaps for up to 4,097 generated objects. The second
compares simultaneous Cornell edits with fresh bakes. The GPU test swaps
in a box, two disconnected spheres and a thin slab, then compares pixels
with full cube bounds and every active ball enabled.

```sh
cargo test --locked --release arbitrary_bounds_match_exhaustive_overlap
cargo test --locked --release simultaneous_edits_reuse_only_stable_addresses
cargo test --locked --release --features gpu viewer_frames -- --ignored --nocapture
```

Run `cargo test --locked --release --features gpu band_cost -- --ignored --nocapture`
to alternate draws with and without the band test. The table reports
the median time saved within each pair and the median percentage saved,
computed separately over 36 pairs per pose across three runs. The M4 Max
Metal test uses 1536 × 1536, 96 balls and six primary bounces. GPU load
varied between runs, so compare timings within pairs.

| View | Secondary limit | Time saved (ms) | Time saved (%) |
| --- | ---: | ---: | ---: |
| Court | 2 | −0.01 | −0.3% |
| Court | 6 | −0.04 | −1.2% |
| Gallery | 2 | 1.11 | 5.7% |
| Gallery | 6 | 2.23 | 5.8% |
| Glass | 2 | 1.89 | 5.1% |
| Glass | 6 | 1.67 | 4.0% |

The [gallery table](docs/rabbits.csv) predates
the ball masks and clouds. Run `cargo test --locked --release --features gpu -- texture_cost --ignored --nocapture`
to compare the two finishes on each shape at the same camera pose.

To compare reflection costs, run the fixed mirror-room view offscreen.

```sh
cargo test --release --features gpu -- mirror_cost --ignored --nocapture
```

The benchmark rotates through zero, 24 and 96 balls at 1536 × 1536.
The published timings use the v1.0.0 layouts. New layouts keep the opening
shot clear of extra balls, which changes the 96-ball scene.
Each invocation prints nine draws after two warmups per setting, from
encoding through GPU completion, excluding simulation and presentation.
The paper pools two invocations. The empty room keeps the lights and mirrors.
Differences include the change in path length when a ray hits a ball.
See [raw samples](docs/arena-samples.csv) and [medians](docs/arena.csv).

### Interpreting the timings

The CPU bakes a static light field once with 256 directions per probe
by default. Two depth passes locate the first straight chord at each
pixel. The GPU integrates trilinearly filtered extinction at the
midpoint of each voxel segment. The preview samples at optical depth
ln(2) or at the chord midpoint, whichever comes first. The surface
shader interpolates radiance and probe coverage together. Missing
corners contribute their share of an inward vertex estimate, so crossing
the last fully sampled cell keeps the lighting continuous. Short chords
also fade toward this estimate. The shader adds a Fresnel reflection
of the studio and approximate transmission. Very thin areas without a nearby probe fall back to studio
light along the normal. This approximation can miss light through
other layers and refraction and can show probe transitions in motion.
The CPU reference still traces those paths.

`--gpu` writes a diagnostic strip of only the scattered term. Pixels
without an interior probe remain black there. The numerical comparison
checks the GPU lookup against CPU interpolation at the same positions.
It measures neither path tracing accuracy nor the accuracy of selecting
one sample per chord. Run the two timing jobs separately with

```sh
cargo test --release --features gpu -- gpu_lookup --ignored --nocapture
cargo test --release --features gpu -- gpu_preview --ignored --nocapture
```

The preview job writes 768 and 1536 pixel frames and strips. Each caption
reports the median of nine submissions after two warmups, including CPU
encoding, GPU execution and waiting for completion. The offscreen pass
writes linear half-float colour. Display conversion, presentation,
readback, PNG encoding and the one-time bake are outside those timings.

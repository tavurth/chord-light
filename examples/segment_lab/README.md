# Segment queries on sampled volumes

Run from the repository root. The gpu feature supplies the half-float decoder for the bunny. The default experiment runs on one CPU thread. The explicit --beam-gpu benchmark opens a graphics device. Omit the feature to use just the synthetic volumes.

```sh
cargo test --locked --release --features gpu --example segment_lab
cargo run --locked --release --features gpu --example segment_lab
```

## Repeated queries on a known line

For each sample boundary i, store the integrated premultiplied response S_i from i to the end, the absolute first absorption moment M_i and the sum D_i of finite optical depths. Separately count fully opaque samples in each suffix. A segment [a,b) obeys S_a = S_ab + T_ab S_b, so

```
T_ab = exp(D_b - D_a)    if the opaque counts agree, otherwise zero
S_ab = S_a - T_ab S_b
M_ab = M_a - T_ab M_b - a (1 - T_ab)
```

M_ab uses the segment's own origin. This avoids dividing by transmission through the part before a. Empty steps share the following record via a 16-bit index. The example supports up to 65,535 full steps per line. It uses f32 trilinear samples and f64 accumulation. Subtraction can still lose relative precision for tiny responses.

Reuse requires the same oriented line, volume data, step size and sampling phase. A fractional last step needs one fresh weighted midpoint sample. A fractional start moves every midpoint. In a negative control, splitting off the first half step and reusing the original grid changed at least one response channel or transmission by over 1e-5 on 2,030 of 4,053 bunny lines. Trace such segments directly.

## Fresh rays

Choose the largest direction component as depth. In each transverse projection, represent the line as x = m z + c in centered coordinates. A table maps each slope and intercept bin to 32 possible depth slabs. The build expands texels by their linear filter footprint and bounds m z over the corners of each slope and depth interval. Intersect the two masks and the segment depth range. Surviving slabs still use the original sample positions. Unrelated occupied texels can overlap in projection and leave extra work.

## Example measurements

Single release run, median of seven passes per timing. Random directions through uniform points within a unit cube give a mix of whole chords, rays starting inside and partial segments. These distributions do not measure gameplay reuse or GPU frame time.

| 16,384 fresh rays | Four bands | 96 KiB mask | Mask build | Samples before → after |
|---|---:|---:|---:|---:|
| Bunny 128³ | 10.98 ms | 9.27 ms | 5.38 ms | 880,493 → 776,061 |
| Two sheets 128³ | 16.64 ms | 2.26 ms | 2.29 ms | 1,180,082 → 148,296 |
| Dense 64³ | 5.27 ms | 5.51 ms | 2.57 ms | 641,827 → 641,827 |

Both skipping methods matched the full CPU march exactly on these rays. The four bands model the existing cloud shader's support bounds. Build times exclude asset loading.

For reuse, 4,096 lines each get eight queries in successive passes. Both paths know line IDs. Direct integration uses precomputed band spans. Random intervals begin on the sample grid and end uniformly between the start and exit, rounded down for aligned queries. Long intervals start in the first quarter and end in the last quarter, rounded down. Both paths evaluate any fractional tail directly.

| Bunny, 32,768 queries | Direct | Warm table | Including 5.662 ms build | Break-even queries per line |
|---|---:|---:|---:|---:|
| Fractional end | 6.458 ms | 1.115 ms | 6.777 ms | 8.5 |
| Aligned | 5.109 ms | 0.471 ms | 6.133 ms | 9.8 |
| Long aligned | 15.033 ms | 0.414 ms | 6.076 ms | 3.1 |

The bunny table used 5,668,086 bytes including indices and line headers, excluding allocator overhead. Maximum absolute error across the three responses, transmission and local moment was 1.28e-13. Break-even estimates divide setup time by average savings per query and line. Production use would also need to account for identifying reusable lines, invalidation and memory traffic.

## Moving-camera experiment

Choose a dominant depth coordinate z. Two intercepts and two slopes describe a line by x(z) and y(z). The fifth coordinate gives the start depth and therefore the sampling phase for a fixed direction and step. The cutoff is supplied separately. A camera translation generally changes several coordinates together.

For each reference line, expand its transverse coordinates by two voxels on either side. Use a summed occupancy grid of 2³ bricks to bound this tube in each of 32 depth slabs, including trilinear filtering. Store one bit per slab that might contribute. A new segment can use this mask when both endpoints lie within the tube. Each transverse residual is affine along the segment, so the absolute residual reaches its maximum at an endpoint. This covers fractional starts, changes of direction and partial final steps. Each surviving sample uses the current ray's actual position.

Try the same pixel first, then project the segment midpoint into the reference camera to choose a second candidate. Both require the endpoint test. Misses use the original four bands. The test uses one static volume and one reference view. Changes to volume occupancy require rebuilding the bounds.

The CPU test uses 16 poses of a 64×64 pinhole camera. Inside motion moves the eye by up to 0.8475 voxels along the camera axis from the reference. Lateral motion moves up to 1.65 voxels sideways with a small horizontal shift in ray slopes. Times cover all 65,536 rays per row, excluding ray generation and setup. The mask column uses the independent 96 KiB line table for comparison.

| Volume and motion | Four bands | Mask | Tube | Tube samples / band samples |
|---|---:|---:|---:|---:|
| Bunny inside | 49.06 ms | 46.44 ms | 41.40 ms | 4,886,607 / 6,471,545 |
| Bunny lateral | 40.78 ms | 40.97 ms | 28.69 ms | 3,149,140 / 4,978,231 |
| Sheets inside | 56.92 ms | 0.60 ms | 0.51 ms | 13,528 / 7,454,872 |
| Sheets lateral | 60.71 ms | 7.08 ms | 7.95 ms | 694,896 / 7,217,100 |
| Dense inside | 28.42 ms | 30.98 ms | 30.91 ms | 3,743,916 / 3,743,916 |
| Dense lateral | 28.85 ms | 31.91 ms | 32.83 ms | 3,820,700 / 3,820,700 |

All 393,216 segments matched the full CPU march exactly for response, transmission and absorption moment. Tube coverage was 65,536 inside and 65,408 lateral. Coverage measures eligibility for skipping. Dense volumes illustrate how high coverage can still yield zero savings. The sheets surround a large empty gap and give an unusually favorable case.

Bunny setup took 2.38 ms for the 1,098,500-byte grid and about 0.68 ms for 4,096 tubes (163,840 bytes). Counting both costs once makes the lateral batch 1.28× faster than four bands. Storage scales with reference rays at 40 bytes each in this prototype. Larger camera movements can increase misses. The method only reuses empty-space bounds. Arbitrary changes of sampling phase still require evaluating the occupied portions.

## Reusing lighting while the camera moves

The CPU sampler blends x, then y, then z. For each full step i, cache four adjacent bilinear plane values B at the reference midpoint's x and y. If the origin and step retain the same x and y components, the new sample is

```
q = clamp((origin.z + (i + 0.5) * step.z) * n - 0.5, 0, n - 1)
k = floor(q)
sample = lerp(B[k], B[k + 1], q - k)
```

Four planes allow either adjacent cell as well as the reference cell. All-zero sets share one record. A pair of 16-bit indices stores the base plane and record number, limiting each dimension and stored sample count to 65,535. The tube chooses the storage range, expanded by three steps at either end. A changed x or y, a missing plane, an uncovered step or a fractional tail invokes the direct sampler. Changes to the volume invalidate all records. The algorithm still integrates samples in order and takes linear time in the surviving step count.

The inside camera translates along the volume's z axis with fixed orientation. All 196,608 rays across the three inside tests matched the full CPU march exactly. The timings below are for 16 poses together. The tube and slice timings use the same traversal and count samples, including zero records. Slice setup excludes the separately measured grid and tube construction.

| Volume | Tube only | With slices | Slice setup | Slice storage | Reused / visited steps |
|---|---:|---:|---:|---:|---:|
| Bunny | 41.69 ms | 11.38 ms | 4.95 ms | 17.05 MB | 4,886,607 / 4,886,607 |
| Sheets | 0.54 ms | 0.45 ms | 0.09 ms | 0.56 MB | 11,480 / 13,528 |
| Dense | 31.18 ms | 9.82 ms | 3.47 ms | 17.30 MB | 3,678,380 / 3,743,916 |

For the bunny, grid and tube setup added 2.37 and 0.68 ms. The combined cost was 19.38 ms versus 49.00 ms for four bands. At 4,096 reference rays, the slice cache alone averaged about 4.2 kB per ray. Memory scales with covered sample count. This CPU comparison uses software trilinear filtering. GPU texture hardware has a different cost profile.

### Diagnostic for arbitrary motion

The lateral path changes x and the direction, invalidating slice reuse. A separate test interpolates the integrated response, transmission and moment per pixel along each known path. Five reference views at offsets −8, −4, 0, 4 and 8 bracket the 16 held-out half-integer offsets. This is an approximation and requires the camera trajectory in advance.

On the lateral bunny path, the five views took 20.59 ms to compute and 0.82 MB to store. Interpolating 65,536 queries took 0.10 ms. Maximum absolute error across response channels and transmission was 0.01978, and maximum moment error was 1.653 in voxel-step units. The sheets reached 0.1102 and 14.52 respectively. These are transfer errors before shading. The experiment keeps this approximation out of the exact path.

## Piecewise formulas for arbitrary motion

Inside one filter cell the four-channel response, as a function of fractional coordinates x, y and z, is

```
F = c000 + c100 x + c010 y + c001 z
         + c110 xy + c101 xz + c011 yz + c111 xyz
```

The power-basis trial takes successive differences of corner values in x, y and z to form the coefficients. Nested evaluation gives the same function in real arithmetic. Floating-point rounding changes, however. On the lateral bunny path 47,989 of 65,536 transfers differed from the full CPU march. The largest absolute component difference across the three responses, transmission and moment was 1.642e-6. This trial is diagnostic only.

The exact variants evaluate the same function using the original sequence of linear interpolations. Group B³ cells into a brick of (B+1)³ corner values, duplicating the positive border for independent access. A zero offset marks a completely empty brick. Storage depends on volume data and is independent of the camera. The dense control uses the original grid with a single clamped lower cell coordinate. At the upper edge it uses fraction one in the last cell.

All methods below use the same tube traversal and four-band fallback. The direct column uses the original sampler. Each timing covers 65,536 rays, excluding setup. Each exact variant matched the full CPU march on all 393,216 segments. The separate arbitrary-motion test checks individual samples on random lines and at boundaries.

| CPU batch, ms | Direct | Dense control | B=1 | B=4 | B=8 | Power basis |
|---|---:|---:|---:|---:|---:|---:|
| Bunny inside | 43.34 | 42.45 | 38.73 | 33.32 | 33.94 | 33.51 |
| Bunny lateral | 29.27 | 28.79 | 31.87 | 24.20 | 25.40 | 27.52 |
| Sheets inside | 0.57 | 0.58 | 0.49 | 0.51 | 0.55 | 0.46 |
| Sheets lateral | 8.73 | 7.59 | 4.35 | 4.94 | 5.56 | 4.09 |
| Dense inside | 33.15 | 32.46 | 31.57 | 26.01 | 25.81 | 26.12 |
| Dense lateral | 33.94 | 33.20 | 35.47 | 27.09 | 26.97 | 29.15 |

For the bunny, B=4 used 20.67 MB and took 4.95 ms to build. B=8 used 18.31 MB and took 3.80 ms. The original CPU f32 grid occupies 33.55 MB. The benchmark retains the original and all variants for comparison. These sizes exclude allocator overhead and are specific to CPU storage.

For lateral motion, B=4 saved 5.07 ms over direct tube sampling, so the brick build roughly broke even in 16 views. Adding grid (2.36 ms), tube (0.68 ms) and brick setup gives 32.18 ms versus 38.34 ms for the original four-band method. A static volume can amortize the brick build over further views.

This simplifies individual samples. With an affine sample path inside a cell, each channel is at most cubic along that path. Multiplying transmission factors for m such samples can produce degree 3m, and crossing cell boundaries changes coefficients. The tested formula still walks the occupied samples. No GPU performance inference follows from the CPU layout comparison.

## Can rounding prove that a block is irrelevant?

```sh
cargo run --locked --release --features gpu --example segment_lab -- --bounds
```

This separate CPU experiment uses float32 for both filtering and accumulation. It compares 8,192 random rays with four 64×64 views per volume, two inside and two lateral. Times are medians of seven passes in milliseconds. Every timed method receives the same precomputed four-band span. Verification uses a full march. Results apply to these particular floating-point operations and inputs.

For the state-preserving test, tile the data into cubes of four texels per side. Compute componentwise maxima over padded neighborhoods using three one-dimensional passes. The two scales bound runs of up to 16 and 4 steps. Each axis moves at most one texel per step. The padding includes half the interval, linear filtering and a rounding guard. Maxima include slack for float32 interpolation. This prototype requires finite nonnegative data, opacity at most one, RGB responses at most 1e12 and cube side at most 2,048.

Test one hypothetical sample using all four maxima and the latest depth in the run. Nonnegative response and moment contributions can only increase their accumulators, and transmission can only decrease. If even this worst step rounds back to the same five values, every actual step leaves them unchanged by induction. Otherwise try the smaller scale or march normally. The empty-only control uses the same tables with the rounding test disabled.

The terminal test is independent. It checks every 16 steps when transmission is at most 0.02. That threshold only controls when to attempt a proof. A lower bound keeps accumulated light and drops the background. An upper bound retains the current background contribution and adds the remaining step count times current transmission times the global response maxima, with slack for products, accumulation and subnormal errors. Both bounds must round to the same RGB8 triplet. This test uses fixed positive light weights, background and exposure from State::pixel. It excludes glow, reflections and further processing. Its output cannot replace the full transfer.

| Volume | Table build | Direct | Empty only | Preserve state | Terminal RGB8 |
|---|---:|---:|---:|---:|---:|
| Bunny | 3.43 | 17.13 | 13.91 | 13.98 | 15.35 |
| Sheets | 2.35 | 22.89 | 2.55 | 2.49 | 20.51 |
| Dense | 0.30 | 10.05 | 10.49 | 10.69 | 5.31 |
| Faint tail | 0.30 | 10.01 | 10.48 | 6.20 | 7.40 |

The two tables occupy 1 MiB at 128³ and 128 KiB at 64³. The terminal test needs only global maxima. The faint-tail control scales the dense medium by 1e-9 after depth index 20. It demonstrates that state-preserving rejection can work on nonempty blocks. It skipped 584,648 of 1,267,599 steps there. On the bunny, all 483,443 skipped steps came from empty blocks. Rounding contributed zero extra skips. The terminal test skipped 535,272 steps on the dense control and only 30 on the bunny.

All 98,304 state-preserving queries matched full transfer. All terminal pixels matched, but 20,994 dense transfers changed. As a diagnostic, the benchmark also finds the first prefix equal to the known final result. Even with hindsight, stopping there saves just 454 of 920,939 nonzero bunny samples for full transfer, or 103,690 for this fixed RGB8 output. These ceilings apply only to stopping and returning the existing prefix. A method that predicts the remaining contribution is a different experiment.

## Sharing work across neighboring camera rays

```sh
cargo run --locked --release --features gpu --example segment_lab -- --share
```

Each batch contains two camera poses and 4,096 sampled pixels per pose. The 64×64 case covers the whole view. At 1024×1024 the test takes 256 regularly spaced 4×4 patches. This measures the effect of closer ray spacing on the same number of queries. Neither case measures GPU frame time.

Each group of 16 rays can share a tube mask. Every ray still passes the endpoint containment test or falls back to four bands. The 64-wide test uses a seven-voxel radius for groups and two voxels for individual rays. At 1024 both use two voxels. Each mode builds its masks once at the reference pose. Here misses go to four bands directly, without a second reprojection attempt.

The lighting trial bounds the affine transfer S + T times background. Its approximation is constant across a group in ray coordinates. For each step, componentwise bounds on starts, directions and lengths enclose all sampled positions, weights and depths. Each 4³-cell tile stores response and opacity extrema including its far border and padding for interpolation rounding. The lower response uses minimum transmission and source, while the lower transmission uses maximum opacity. Reverse those choices for upper bounds. All quantities are nonnegative. Missing steps have zero weight.

If all five transfer bounds coincide, the group shares that result. The exact trial splits early on divergence. A separate terminal trial also accepts matching RGB8 endpoints under the fixed lighting from the bounds experiment. It can change the transfer. Wide or unresolved groups split in half down to direct sampling. Neither path averages neighboring pixels. A test with an opaque layer checks that a nonzero transfer can be shared exactly after subdivision.

| Bunny batch, CPU ms | Individual maps | Shared map | Shared transfer | Terminal RGB8 |
|---|---:|---:|---:|---:|
| 64 inside | 4.825 | 5.368 | 6.793 | 15.047 |
| 64 lateral | 3.304 | 4.297 | 7.491 | 11.653 |
| 1024 inside patches | 4.839 | 4.749 | 5.978 | 11.700 |
| 1024 lateral patches | 3.160 | 3.207 | 5.372 | 9.177 |

These are warm timings. At 1024 lateral spacing, building 4,096 individual maps took 0.713 ms versus 0.045 ms for 256 shared maps. Including map construction, the batch went from 3.873 to 3.252 ms. Charging the common 2.393 ms occupancy grid once brings totals to 6.266 and 5.645 ms. The map arrays occupy 160 KiB and 10 KiB respectively on the measured build. The two lighting trials also require a 1 MiB tile table costing 4.280 ms to build.

The exact lighting trial shared 1,588 of 8,192 lateral bunny rays at 1024 spacing, all empty. The terminal trial accepted 1,682 and changed 130 transfers. Its clearest success was the uniform dense control at the same spacing, where 0.273 ms versus 3.703 ms preserved all fixed RGB8 pixels while changing all 8,192 transfers. That shortcut cannot supply later shading. Across the three volumes, two resolutions and two motions, all 98,304 queries passed the full-march checks for their respective outputs.

## Adaptive sharing by ray separation

```sh
cargo run --locked --release --features gpu --example segment_lab -- --adaptive
```

Project each reference line onto depth planes 0 and 1 along its dominant axis. Grow a group of consecutive rays while they have the same dominant axis and the spread in each transverse coordinate on each plane stays within 1.6 voxels. Connect the two bounding rectangle centers to define the shared line. The maximum transverse deviation is then 0.8 voxels between the planes, leaving 1.2 voxels of the two-voxel tube radius for motion. These are experimental tuning choices. The endpoint test on each actual segment decides whether to use the map. A miss uses the original four bands.

The grouping heuristic samples 16 pairs to avoid grouping overhead when rays diverge. Uniform group sizes need no per-group index. If the resulting arrays exceed individual map storage, the builder falls back to individual maps. This cap applies to retained map data, excluding temporary allocations. General use requires conservative occupancy including the filter footprint and rebuilding after occupancy changes. Only empty-space information is shared. Lighting and the absorption moment are evaluated separately per ray.

Each resolution uses 64 regularly spaced 8×8 patches in Morton order, 4,096 reference rays and two poses at offsets ±0.75 voxels. At width 64 this covers the view. Larger widths sample patches only. Compared with the preceding experiment, both modes start with precomputed reference rays and the patch layout differs. The following CPU medians compare one map build plus two passes, excluding ray generation and the common occupancy grid.

| Bunny lateral, pixel width | Adaptive maps | Adaptive map bytes | Individual ms | Adaptive ms |
|---|---:|---:|---:|---:|
| 64 | 4,096 | 163,840 | 4.317 | 4.294 |
| 256 | 1,024 | 49,152 | 4.061 | 3.690 |
| 1024 | 64 | 2,560 | 4.043 | 3.417 |

At width 1024, map construction went from 0.591 to 0.027 ms and tracing from 3.452 to 3.391 ms. Including the 2.408 ms common grid build gives 6.451 and 5.825 ms respectively. The grid can be reused for a static volume. The savings mainly come from building and storing fewer maps. Long-lived maps amortize that advantage.

The two map policies matched full float32 transfer on all 147,456 queries across the bunny, sheets and dense volumes. No misses occurred on these small motions. A separate test uses mixed group sizes, reversed rays, unrelated replacement rays and forced containment misses. These measurements do not predict GPU frame time.

## Native gallery benchmark

The GPU test compares the current glass shader with a reference that traces transmission immediately at each exit. It checks ten fixed views and six moving views byte for byte before timing.

```sh
cargo test --locked --release --features gpu --bin chordlight gallery_frames -- --ignored --nocapture
GALLERY_SIZE=769 GALLERY_CHECK_ONLY=1 cargo test --locked --release --features gpu --bin chordlight gallery_frames -- --ignored --nocapture
GALLERY_PROFILE=1 cargo test --locked --release --features gpu --bin chordlight gallery_frames -- --ignored --nocapture
```

The default size is 1536². Profiling times two additional controls that skip clouds on camera rays or on every ray. Both change the image and run only after the equality checks.

## Historical native beam results

The following native tile and quad prototypes were removed after full-frame testing. The standalone segment experiments below remain available. The native and browser renderers use the four-band path.

The GPU uses square tiles whose width varies per cloud with projected voxel size. This replaces the CPU experiment's sequential grouping with independent work per tile. Each frame a compute pass builds 32-bit depth masks around tile-center rays using a padded occupancy grid. The fragment shader checks both endpoints before tightening the existing span to the first and last occupied slabs. It keeps the original step sequence inside that span. Reflections and failed containment checks use the four bands. Storage was 1 MiB for occupancy plus 1 MiB per cloud for the fixed-capacity maps. This experiment targets the native square viewport and 128³ volumes.

On an Apple M4 Max using Metal, the two paths produced identical sRGB RGBA8 frames for 14 views each at 769 and 1536 pixels square. This includes six views with camera motion per size. A separate diagnostic marks shorter spans. At 1536 it affected 537,047 jade-view pixels and 22,678 glass-view pixels at secondary limit 6.

Two runs of the final 1536 comparison gave these median frame times in ms. Each run alternates order, discards four warmup pairs and measures 14 pairs. Wall time includes command submission, rebuilding the maps and waiting for GPU completion, excluding presentation, pipeline compilation and readback.

| Pose and secondary limit | Baseline run 1 | Maps run 1 | Baseline run 2 | Maps run 2 |
|---|---:|---:|---:|---:|
| Jade 2 | 14.071 | 14.034 | 14.065 | 14.128 |
| Jade 6 | 22.099 | 22.073 | 21.074 | 21.726 |
| Glass 2 | 15.137 | 15.162 | 15.515 | 15.927 |
| Glass 6 | 24.547 | 24.535 | 24.038 | 24.734 |

The shorter primary marches did not yield a repeatable frame-time improvement.

## Recursive beams

```sh
cargo run --locked --release --features gpu --example segment_lab -- --beams
cargo run --locked --release --features gpu --example segment_lab -- --beam-gpu
```

Both experiments use 65,536 rays per case in Morton order. The 256-wide case covers the entire view. The 1024-wide case uses sixteen 64×64 patches. Each method preserves individual ray origins, directions, sample phases, absorption moments and fractional tail weights. Each result is compared with a complete march on the same device.

### CPU traversal

Begin with a 64×64 beam. Bound origins and directions componentwise. Over a sample interval, either endpoint can minimize a coordinate when direction signs vary. Query the resulting box against a summed occupancy grid of 2³ bricks with filter padding. Skip empty boxes together. Fully occupied brick boxes end subdivision and invoke the original sampler. For mixed boxes, split either the depth interval or the beam, choosing by interval length and estimated beam width. After each depth interval the parent can resume as one beam. The deferred variant records intervals in a 64-bit mask per ray and combines contiguous runs before integration.

In a CPU release run the outside bunny view at width 256 used 42,468 occupancy queries versus 1,291,454 with the same grid traversed individually. The deferred variant used 2,703,736 samples versus 4,973,435 for the four-band path. Medians were 24.65 ms deferred, 25.19 ms immediate, 31.64 ms for shared 8×8 tubes and 34.08 ms for the four bands. The grid took 2.34 ms to build and can be reused while occupancy stays fixed. Dense data uses the four-band fallback. Timings are sensitive to compiler inlining, even for identical sample counts.

### GPU traversal

The standalone WGSL compute test uses three explicit levels of subdivision. Each 64-lane workgroup bounds an 8×8 beam. For each 16-step depth interval, mixed regions split into 4×4 and then 2×2 beams. Shared masks select surviving intervals. Each ray intersects those intervals with its precomputed four-band span. The dense GPU control runs the hierarchy to measure overhead. The GPU trials use 128³ volumes and at most 256 steps per ray. The 65³ summed grid and the shader's fixed extent depend on that resolution.

Two runs on Apple M4 Max Metal after other GPU work stopped produced the following ranges. Each entry is the median wall time per dispatch in milliseconds over 15 batches of 32, after three warmup batches, rotating method order. Timings include encoding, submission and waiting. They exclude ray generation, four-band span preparation, static grid preparation, uploads, readback and the rest of the arena renderer.

| Case | Four bands | Beam construction and march | Replay same masks |
|---|---:|---:|---:|
| Bunny outside 256 | 0.0870 | 0.0953–0.0968 | 0.0680–0.0687 |
| Bunny inside 256 | 0.0933–0.0949 | 0.1158–0.1183 | 0.0829–0.0831 |
| Bunny outside 1024 patches | 0.0835–0.0839 | 0.0926–0.0934 | 0.0580–0.0589 |
| Sheets outside 256 | 0.1110–0.1111 | 0.0502–0.0503 | 0.0298–0.0299 |
| Dense outside 256 | 0.1097–0.1104 | 0.1596–0.1610 | 0.1176–0.1180 |

All five float32 output components matched the full GPU march bit for bit across 589,824 rays in each run. In the outside 256 bunny view, the beam method reduced samples from 4,973,435 to 3,307,173. The replay control records and reuses the exact masks for identical rays and occupancy. It isolates the potential benefit when the cost of constructing a hierarchy has already been paid. Changed rays require rebuilding or a new containment proof. This benchmark leaves the live renderer unchanged.

### Predicting the beam from a central ray

The same GPU command also compares a single-level 8×8 reduction and three cheaper predictions. For a 4×4 group use its pixel at (1,1) as the representative. For an 8×8 group use (3,3). Extend this line across the possible sample indices, allowing two voxels of componentwise deviation. One workgroup barrier makes the computed masks available to the group. For each neighbor, test its displacement from the representative at step zero and at its own cutoff. The difference is affine in sample distance, so a passing segment fits throughout. Failures revert to the four-band span. This test bounds separation at matching sample indices. The earlier CPU test instead projects lines onto two planes.

The fine 4×4 variant uses eight steps per bit. A 128³ cube has a diagonal shorter than 224 steps, so 28 bits suffice. The other predictions use 16 steps per bit. The following times include building the masks for each dispatch. These are two more runs with all seven methods interleaved, using the same Metal setup as above.

| Case | Four bands, ms | Fine 4×4, ms | Four-band samples | Fine 4×4 samples |
|---|---:|---:|---:|---:|
| Bunny outside 256 | 0.0869–0.0871 | 0.0760–0.0767 | 4,973,435 | 3,305,781 |
| Bunny inside 256 | 0.0944–0.0949 | 0.0869–0.0872 | 6,442,787 | 5,034,539 |
| Bunny outside 1024 patches | 0.0831–0.0835 | 0.0682–0.0688 | 5,260,672 | 3,512,288 |
| Sheets outside 1024 patches | 0.1046–0.1052 | 0.0333–0.0335 | 7,363,326 | 660,478 |
| Dense outside 1024 patches | 0.1098–0.1112 | 0.1204–0.1217 | 7,968,542 | 7,968,542 |

The 8×8 prediction missed 26,413 of 65,536 rays at the 256-wide exterior view. Both 4×4 predictions had zero misses in these batches. All three matched the full GPU march on every tested ray, including fallbacks. This is an isolated compute experiment. The live arena fragment shader cannot directly use compute workgroup memory.

### Full native frames with predicted beams

The second prototype built one record per cloud per 4×4 tile in a compute pass, increasing the tile width above 2048 pixels. The fragment shader checks both endpoints before using the mask. Secondary rays keep the original march. The native mode reserves 40 MiB for five 512² maps and about 1 MiB for summed occupancy.

On Apple M4 Max with Metal at 1536², each entry spans two runs of 14 timed frames per renderer after four warmups, alternating order. Medians include CPU submission, mask construction and waiting for GPU completion. Readback and presentation are excluded.

| View | Secondary limit | Four bands, ms | Predicted beams, ms |
|---|---:|---:|---:|
| Textured room | 2 | 13.87–14.07 | 13.85–14.84 |
| Textured room | 6 | 22.02–23.44 | 22.33–23.41 |
| Glass, textures off | 6 | 25.41–26.40 | 25.69–26.91 |

All 16 frame comparisons at each of 769² and 1536² matched byte for byte in RGBA8. At 1536² the diagnostic showed shorter spans on 573,432 pixels in the textured room. This did not produce a consistent full-frame speedup. Four bands remain the default.

### Single-pass fragment experiments

Two single-pass prototypes tested cloud beams alone and cloud beams combined with signed-distance models. Each 2×2 pixel quad divides the 28 depth intervals between four lanes before tracing diverges. This removes the per-frame map buffer. Occupancy takes one 65³ table of 32-bit counts per volume asset.

In scene mode, a quad predicts one cloud and one statue candidate. Each ray checks its own segment endpoints against the prediction. Reflections and outgoing refractions can reuse a prediction when they fit. Other statue segments get an independent empty-box test. The statue march can terminate earlier but keeps its original sample sequence. Internal glass traversal, analytic intersections and shadow tests are unchanged.

#### Native scene results

On Apple M4 Max with Metal, scene mode matched the baseline RGBA8 output in 16 cases at each of 769² and 1536², including six moving camera poses. The table gives the range of two offscreen runs at 1536². Each run rotates the three renderers and takes the median of 14 timed frames per renderer after four warmups.

| View | Secondary limit | Four bands, ms | Cloud quads, ms | Scene quads, ms |
|---|---:|---:|---:|---:|
| Textured room | 2 | 13.95–14.40 | 14.40–14.44 | 15.38–15.77 |
| Textured room | 6 | 22.43–23.11 | 22.98–23.09 | 24.88–25.96 |
| Glass, textures off | 6 | 24.73–25.39 | 24.86–25.46 | 27.41–27.43 |

The textured room diagnostic marked 1,271,567 pixels with shorter statue bounds at limit 6. A ray may still hit the surface before either bound, so this count cannot measure saved field samples. Scene mode increased frame time in both runs.

In two separate profiling runs at limit 6, omitting camera-ray clouds saved 0.50–0.93 ms in the textured room. Omitting clouds on all rays saved 6.75–7.03 ms relative to the paired baseline. These controls change the image and may change downstream work. They suggest that secondary cloud rays merit investigation.

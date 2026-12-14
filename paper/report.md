# Abstract

We study when sharing ray intersection tests or lighting calculations reduces the cost of rendering a complete image. We compare conservative ray classification, cached scattering and precomputed lighting responses against controls in the same codebase. The primary experiment uses nine glass spheres to separate the cost of identifying a visible object from the cost of following the reflected and transmitted paths.

At 384 × 384 pixels and 256 camera samples per pixel on an Apple M4 Max, the median time saving across eight pairs was 98.1% for first-hit identification. The corresponding reduction for complete images was 1.3%. Every image pair agreed exactly in linear RGB and generated the same 231 million secondary segments. In a separate test of scattering inside closed meshes, integrating a cached field reduced sampled error by about a third at 3.6 times the rendering cost of a single lookup per eligible path. These results show why an evaluation of reuse must account for the remaining path, the accuracy of the stored quantity and how often the renderer can use it before rebuilding.

**Keywords** · light transport, ray bundles, participating media, radiance caching, real-time rendering

[[lights mirrors | The court opens into a room with six mirrored surfaces. Both views use analytic sphere intersections.]]

# Introduction

## Motivation and problem

Two neighbouring rays can strike the same glass sphere at different angles. A renderer can establish the sphere’s identity once for both. It still needs two surface normals, two sets of reflection and refraction directions and the light arriving along each resulting path. A counter that records two resolved first hits leaves all of that work invisible.

The same accounting problem arises when a renderer stores light. A lookup can replace a long scattering path, but building the table takes time and interpolation changes the estimate. Moving a camera, a lamp or a surface can invalidate different parts of the table. The practical problem is to identify which calculation can be shared and measure how much of the total cost it removes.

## Research questions

**1. How much does a shared first hit save?** We compare the cost of identifying objects alone with the cost of rendering the same samples through multiple interfaces. A diffuse room and a mirror gallery provide contrasting workloads.

**2. What does a cached scattering estimate cost in time and error?** We compare a lookup at a sampled collision with integration along a segment through the same field. We then allow similar segments to share the integral.

**3. Which changes permit reuse across frames?** We examine fixed-view lighting, changes of viewpoint and changes of incident light. An arena with moving objects tests the alternative of rebuilding a small index on every draw.

## Contributions {#contributions}

We contribute a paired experiment separating first-hit identification from full rendering, a comparison of three estimators over one probe field and measurements of preparation and reuse costs across several scene changes. The implementation, raw timing tables and image checks accompany the study. We treat the algorithms as adaptations of prior work. The evidence concerns their behaviour under the stated controls. Priority for the particular combinations remains open.

# Related work

## Sharing visibility

Arvo and Kirk (1987) classify rays in five dimensions to select candidate objects. Haines and Wallace (1994) bound possible blockers between regions. Heckbert and Hanrahan (1984) trace beams through polygonal scenes. These methods share different answers. A candidate list can shorten a search, a clear shaft can settle visibility and a beam can identify one surface for many rays.

Leyvand et al. (2003) factor regional visibility into horizontal and vertical problems. Our projected index retains a common origin depth in two tables. For moving objects we instead encode interval endpoints with cumulative bitmaps, adapting range indexing from Chan and Ioannidis (1998). Both filters can admit false positives, so exact intersection tests still follow.

Modern ray tracers commonly use bounding volume hierarchies (Meister et al., 2021). Embree provides CPU traversal kernels for coherent and incoherent rays (Wald et al., 2014). Grouping rays for parallel traversal can accelerate many individual queries. The question here is narrower. When a group shares a single first-hit decision, how much work remains after that decision?

## Sharing light

Radiosity and irradiance caching reuse diffuse illumination (Goral et al., 1984, Ward et al., 1988). Greger et al. (1998) extend the query to points in space. Jarosz et al. (2008) cache radiance in participating media. Stadlbauer et al. (2025) interpolate directional probes while marching rays for multiple viewers. We integrate a trilinear field along each covered interval and sample collisions in the gaps (Appendix F).

Müller et al. (2021) train a cache during rendering. Xing et al. (2024) use wavelets. GSCache (Bauer et al., 2026) separates radiance by scattering order. Our probes store cumulative estimates indexed by the number of surface crossings still allowed. For relighting we use linear transfer (Sloan et al., 2002, Wang et al., 2005).

## Scope of comparison

We measure changes within one renderer. Published systems differ in geometry, materials, sampling and hardware. We do not rank Chordlight against Embree, learned caches or other production systems. That would require matched scenes, image error targets and accounting for preprocessing and updates in each system.

# Approach

## Classify the camera samples

Start with an 8 × 8 pixel tile. Bound the origins and directions of all samples in the tile. For the orthographic glass test the origins form a rectangle and all directions are parallel. Enclose the rectangle in a disk of radius $h$ including a numerical margin. Let $d$ be the distance from its centre ray to a sphere centre. Reject a sphere of radius $r$ if $d>r+h$. If only one remains and $d+h<r$, all samples hit it. With no candidates it shares the background. The sphere whose index equals air is inactive.

Split an undecided tile into four and pass the surviving candidates to each child. At a single undecided pixel search those candidates separately for every sample. For a shared hit compute the actual intersection and normal at each sample before following both Fresnel branches up to the six-segment limit. Both full-image variants query the same projected index for secondary searches. Appendices A–D give the other camera models and mask construction.

## Cache a continuation or integrate a segment

Mark cells touched by triangles on a 64 × 64 × 64 grid. At the corners of fully interior cells sample outgoing directions uniformly on the sphere. Accumulate escaped radiance separately by the number of additional interfaces crossed. Prefix sums give each remaining path budget its own mean, counting failed paths as zero. At an eligible collision interpolate eight means, apply the scattering albedo once and terminate the walk.

Alternatively, intersect the segment with successive cells. For constant extinction, integrate the cubic source along each covered interval against exponential attenuation. Multiply each interval’s contribution by the transmission of all preceding intervals. Engel et al. (2001) pre-integrate between scalar samples. Here we cache entire chords. For nearby chords within one pixel, retain the total and the partial integral before each uncovered interval. Sample collisions in those gaps afresh. Appendices E–G give the moments, match tolerances and preview approximations.

## Choose what survives a scene change

For fixed geometry and scattering, solve once for each lighting basis function. Combine responses in linear RGB at each pixel for a fixed view or at each voxel for a moving view. For moving objects rebuild six cumulative endpoint tables instead. Intersect their masks over the segment ending at the nearest known boundary. Test surviving objects in order. Appendices H–P describe the arena, geometry preparation and directional sweeps.

# Experimental design

## Isolating first-hit work

The glass bench repeats a chart behind equal spheres. Their common radius and viewing distance control the projected footprint while the refractive indices vary the branching weights. The repeated chart makes distortion visible. The Cornell room tests diffuse endpoints that can terminate at a lookup. The gallery tests whether coherence survives planar reflections. These scenes deliberately vary path structure. Differences between scenes cannot isolate the effect of any single material.

Hold camera samples fixed so both searches must produce the same image. The sample count fixes the input. Search counts and secondary segment counts are outputs. We count secondary segments separately. A sample counts as resolved if a tile or pixel determined the first object or background without an individual search.

For the glass ablation, render 384 × 384 pixels with 256 samples each. In both variants schedule the same bands of rows, allocate the same buffers and collect counters. The control searches active spheres per sample. The grouped variant classifies tiles. First compute only the sum of object identifiers per pixel, with zero for background. A decided tile contributes its identifier times the sample count. Then repeat both searches with full shading. Compare identifier sums, linear RGB pixels and secondary counts within pairs. Equal sums alone cannot prove individual sample equality.

On an Apple M4 Max, warm up each variant once. Run eight pairs per output, alternating which search runs first. Time each draw including allocation, classification and coverage writes, excluding scene setup and comparisons. Report the median of the eight within-pair percentage reductions. Appendix C reports a separate 768-square comparison with different scheduling.

## Testing illumination reuse

Hollow and curved shells expose gaps in probe coverage. Hold their field fixed and compare render time and linear RGB error on a common subset against a higher-sample random walk (Appendix F). The bust lets us rotate the sky independently of the view. The cloud tests motion inside the volume. The arena varies object count and reflection depth independently. We report CPU preparation, relighting and offscreen GPU draw times separately. Each appendix specifies the corresponding workload and control.

# Evaluation

## First-hit identification and full rendering

Grouping resolved 36,790,272 of 37,748,736 primary samples in the 384-square glass experiment. Only 958,464 required individual searches. The identification task could replace a loop over 256 samples with a multiplication at a resolved pixel.

{{ablation}}

The time columns show separate medians. The final column uses paired reductions, so it can differ from the ratio of the time columns. Full-image savings ranged from 0.2% to 10.6%. All eight RGB pairs agreed exactly. Both searches generated 231,254,109 secondary segments per image. A sphere identifier still leaves the hit point, normal and both branches to compute. The identification task omits those operations, so subtracting its time from a full draw would give a misleading estimate of shading time.

At 768 square, grouping resolved 98.8% of the glass samples. The original comparison saved 4.6%. Five separate repeats ranged from 1.6% slower to 1.7% faster. By contrast, the original Cornell comparison saved 39% at similar first-hit coverage. A diffuse lookup can finish a path where a glass hit starts further searches. The workloads also differ in geometry and shading, so the comparison suggests an explanation without isolating its size.

## Scattering and relighting

Integration reduced sampled RMSE from 0.019326 to 0.012715 but took 3.6 times as long as first-scatter lookup. It visits crossed cells beyond the location where a sampled path could stop. Reusing nearby integrals saved 19.9% of integration time. The small RMSE difference between cached and uncached integration does not establish a quality improvement.

For the bust, a 364 ms bake saves about 12.5 ms per lighting update. At those medians, 30 updates recover the bake cost if the basis and medium remain fixed. This estimate excludes camera rendering. Changing the density sooner can remove that advantage.

# Conclusion

Shared first-hit decisions removed most of the cost of identifying objects on the glass bench. The same decisions had a small and variable effect on complete images. Every shaded sample still required its own optical calculation. Counting how often rays agreed on an object would have missed this distinction.

The illumination experiments show a second trade-off. Integrating a cached field reduced sampled error but increased the work along each ray. Reusing an integral recovered some of that time. Precomputing lighting responses paid off only after enough changes within the supported lighting basis. A useful evaluation therefore measures the entire query, includes preparation over the expected lifetime of the data and checks the image against a stated reference.

The arena shows how the baseline changes the answer. With 256 balls after a kick, the revised renderer drew shadows in less time than the original took without them. Disabling shadows in the revised renderer reduced draw time further (Appendix Q).

## Limitations

The glass ablation uses an orthographic camera, disjoint analytic spheres and a bounded path length. Its identifier sum is a diagnostic with a shortcut unavailable when shading individual samples. Its timing cannot be extrapolated to arbitrary triangle scenes. The 768-square repeats used fixed order. The gallery comparison changed the index and the grouping strategy together. The CPU and GPU results reflect particular scenes and hardware, and selected pixel matches provide regression checks for those views.

The scattering reference has finite sampling error. Agreement between a relit field and a fresh solve using the same directions measures the accuracy of recombination. It leaves the angular discretisation error unmeasured. The cloud and arena use additional approximations described in the appendices.

A comparison with an external renderer would need identical geometry and optical conventions, matched termination and image quality, and separate reporting of setup and drawing. For these workloads, the most informative comparison pairs the work a shortcut eliminates with the time and error of the complete image.

# A. Where the tree ends {#where-the-tree-ends}

Imagine a valley at sunrise. A ridge hides the sun from a thousand points below it. Why should each point have to discover the same ridge?

Start with a coarse description of empty space. A large cell could span most of a valley. Subdivide only where an obstacle changes which light paths are possible. If a parent already knows that a light is visible or blocked, every suitable child can inherit that answer. The renderer can then address the answers directly.

Haines and Wallace (1994) use *shaft culling* to exclude objects outside the volume joining two regions. In the Cornell room we also test whether one object blocks every segment from a receiver cell to a lamp sample.

The room has two rotated blocks, a mirror sphere and one area light. Diffuse receivers sit roughly 3 cm apart. For each occupied cube and each of 64 lamp samples, the builder bounds the whole family of segments. If the bounds leave visibility uncertain, it splits the cube or tests individual rays.

[[base-strip | Cornell box. From left to right, direct light, scalar paths, the diffuse field and a one-sample field render. Compare the ceiling and the shadow under the short block.]]

## A lookup still needs a surface

Diffuse reuse spans radiosity (Goral et al., 1984) and irradiance caching (Ward et al., 1988). Here we keep a face directory. Each receiver has 256 directional links for up to six hits. A query interpolates four nearby values, excluding buried samples. Mirror views still trace their reflected rays. Interpolation and filtering soften some contact detail.

In the initial pose, direct visibility took **1.58 ms** with inheritance and **2.79 ms** with individual segments. The masks matched. The complete field took **39.88 ms** to build for 25,757 receivers. Reading 65,536 *known* diffuse hits on one CPU thread took **0.450 ms**, including address calculation, interpolation and RGB writes.

Generating a camera image adds visibility and sampling. At 256 samples per pixel the field took 265.44 ms against 3,384.94 ms for scalar paths, with linear RGB root mean square error (RMSE) of 0.01337. Moving the lamp cost 9.72 ms to update. The original block edit required a 34.23 ms rebuild. Appendix R tests selective updates. These are room measurements. Extending the hierarchy to a planet and its atmosphere remains open.

# B. How many dimensions does light need? {#how-many-dimensions-does-light-need}

Stand by a red wall and move your head sideways. Almost the same patch of red stays in view. Now replace the wall with a mirror. A small movement reveals another part of the room. Storing one colour at that point no longer tells us what we will see.

## Five coordinates for a ray

Choose a starting point $(x,y,z)$ and a direction. A direction has two independent coordinates because its length is fixed. On a cube face we can use two slopes $(a,b)$. For a ray travelling towards increasing $z$, its transverse position at depth $z'$ is

$$x'=x+a(z'-z),\qquad y'=y+b(z'-z).$$

Arvo and Kirk (1987) classify rays by dividing this five-dimensional space into cells. Each cell describes a bundle and carries a list of possible hits. If its entire footprint misses a sphere, we can discard the sphere for every ray in that bundle. A single bit in a mask records the decision.

## When four are enough

Picture the light slab of Levoy and Hanrahan (1996) as two transparent sheets across the room. Mark where a ray crosses each sheet. Two marks, each with two coordinates, specify an oriented line once we choose a crossing order. In empty, clear space the radiance stays the same as we slide along it. The fifth coordinate appears redundant.

{{ray}}

Now put a ball between the sheets. Start just before the ball and the ray hits it. Start just beyond it and the ray misses. The two marks are unchanged. A first-hit query needs to know *where along the line the ray starts*. This is why the gallery retains depth. The two-sheet picture explains a possible reduction. The running program uses five coordinates.

## What about colour and time?

A spectral description can add wavelength and time, giving $L(x,y,z,a,b,\lambda,t)$. Chordlight stores RGB values and updates a scene clock. It samples neither a wavelength axis nor a history of scenes. Even one extra coordinate with 32 bins multiplies a dense table by 32. The practical question is whether a particular answer depends on that coordinate at all.

# C. A volume of rays {#a-volume-of-rays}

The gallery contains 24 spheres and six tilted panels. A 32-bit word can tag all 30 objects. Where Arvo and Kirk (1987) subdivide ray space adaptively, the gallery uses a regular grid and stores one candidate mask per cell. A set bit means an object is worth testing. The closest surviving intersection still decides what the ray sees.

Leyvand et al. (2003) split 4D regional visibility into horizontal and vertical problems. Here both projections retain the ray’s starting depth. The gallery stores separate masks for $(z,x,a)$ and $(z,y,b)$ and intersects them. An object can survive at different depths in the two projections. This costs an extra test but preserves real hits. With 32 bins per coordinate and six orientations the two tables need 1.5 MiB. A dense five-axis version at that resolution would need 768 MiB.

An 8 × 8 tile spans a cone from a perspective eye or a prism of parallel rays. Subdivision stops at a shared decision or one pixel. A flat mirror can preserve a bundle. Curvature and roughness usually break it apart.

[[gallery-bundles-strip | Gallery. The last panel shows the first decision. Teal marks a plane, blue a sphere, grey a constant result and orange an unresolved search.]]

## What the bundles saved

{{bundles}}

Each CPU render covers 150,994,944 primary samples. Times exclude field and index setup but include tile construction. All bundled images matched their controls exactly in linear RGB. Cornell shares an approximate diffuse field. Glass shares the projected index. The gallery changes both grouping and index, from a dense grid with eight bins per coordinate to the projected tables with 32. Its timing combines both changes.

Five further glass runs on an M4 Max used fresh processes in fixed order (full, control, bundle). All matched the control. Median paired saving was 0.6%.

# D. Glass and closed solids {#glass-and-closed-solids}

Where did the upper-left sphere go? The optical bench repeats the same chart behind nine equal spheres. Only the refractive index changes, from 1.00 to 2.42. At the upper left, light passes between two media with the same index. The interface disappears. Further along the chart, increasing the index bends the pattern and strengthens the reflected image.

[[glass-indices | The nine-index bench uses an orthographic camera. The chart, sphere radius and viewing distance stay fixed.]]

The tracer follows reflected and transmitted rays (Whitted, 1980). It uses Snell refraction and unpolarised Fresnel power. Both branches can split again. Inside a sphere the next boundary lies one chord away. The six-segment limit truncates longer paths. The model omits dispersion and caustics on diffuse receivers.

## From spheres to triangles

On a planar triangle, parallel rays in a beam project to a parallelogram. Bounds on barycentric coordinates and distance can prove that the whole footprint hits that triangle first. An unresolved beam keeps a short candidate list or falls back to a general search.

The mesh tracer samples one Fresnel branch per hit. A closed, outward-wound mesh makes entry and exit meaningful. A hole can leave a path inside forever. Pairing opposite edges catches open boundaries, although it cannot rule out self-intersections. Facet normals stay flat, so a sharp highlight can be a property of the mesh.

# E. After a scattering event {#after-a-scattering-event}

Imagine freezing a path at its first collision inside jade. If we know where it stopped, do we still need to know which way it came in?

In this model a collision picks a fresh direction. The original camera cone no longer bounds the path. Two independent structures help here. One describes where a surface can occur. The other estimates how much radiance remains after a collision.

[[shells-strip | Procedural shells. The first two views compare clear glass with individual and bundled searches. Absorption darkens the third. Multiple scattering returns coloured light in the fourth.]]

## Skipping empty geometry

Triangle-box tests (Akenine-Möller, 2001) populate a 64 × 64 × 64 grid. As in the directional distance maps of Deakin and Knackstedt (2020), each cell records, for each of eight octants, the largest surface-free cube starting there. A ray can jump to the exit of that cube. It must still account for the medium along the full distance. A cube may contain no triangles and still absorb nearly all incoming light.

The reference uses delta tracking (Novák et al., 2018). It samples candidate collisions at the maximum extinction rate and accepts them in proportion to the local rate. The absorption control stops at the first collision. The scattering model multiplies throughput by RGB albedo (0.63, 0.94, 0.85) and chooses a direction uniformly on the sphere.

## Sharing the continuation

Greger et al. (1998) sample irradiance throughout a volume so a surface can query it by position and normal. Jarosz et al. (2008) cache scattered radiance inside participating media. We use a regular grid and keep separate answers for different numbers of remaining interface crossings.

Isotropic scattering makes the new direction independent of the old one. The bake samples that distribution at corners of fully interior cells. At an eligible collision the renderer applies albedo once, interpolates eight probes and stops tracing that continuation. Thin features can have no eligible probes. There the ordinary walk continues.

The field survives camera motion. Changes to geometry, lights, the medium, the refractive index or the path budget invalidate it. Spatial interpolation introduces bias and nearby pixels share noise. Directional scattering would need a representation that retains angle.

# F. Integrating a chord {#integrating-a-chord}

Along a ray a trilinear field is at most cubic (Parker et al., 1998, Weiss and Westermann, 2021). For constant extinction, fractional distance $u$ and optical depth $x$, we integrate four moments and compose intervals front to back (Max, 1995).

$$M_k(x)=\int_0^1 u^k x e^{-xu}\,du,\qquad k=0,1,2,3.$$

$$(S_1,T_1)\circ(S_2,T_2)=(S_1+T_1 S_2,\ T_1 T_2).$$

Here $S$ is source RGB and $T$ is transmission. Ribardière et al. (2011) place new records in coverage gaps. We cache the partial integral before each gap and sample a fresh optical distance across gaps per ray. Each pixel caches up to 48 transfers. Faces, direction and interface count must match. Endpoints may differ by 1/16 voxel, risking error at sharp extinction changes.

[[shells-transfer-strip | The same baked field drives three CPU estimators. The timings include the per-pixel cache where used. The shared bake took 461.28 ms.]]

{{transfer}}

We timed 768 × 768 renders at 256 samples per pixel. Linear RGB RMSE uses 9,216 pixels and an independent 8,192-sample reference with residual noise. A 256-sample random walk scored 0.03120.

De la Cruz Rodríguez and Piskunov (2013) integrate cubic sources in optical depth. Here eight probes define the cubic. For thin cells we approximate the moments with a seventh-order series.

# G. What survives a moving camera {#what-survives-a-moving-camera}

As in image-based relighting (Debevec et al., 2000), we combine fixed-view responses. We render one RGB response per pixel for each of four lighting circuits. Changing a circuit's colour or power requires four component-wise products and a sum per pixel in linear light. At 768 × 768 the responses occupy about 27 MiB. A dusk update took a median **0.269 ms** after a **2,692 ms** bake. The mean absolute difference from a fresh trace was below 0.00000008. A camera move invalidates these responses.

The mesh preview keeps the field in object space and uses GPU volume ray casting (Krüger and Westermann, 2003). Front and back depth passes locate a straight chord. The shader integrates extinction along that chord and samples continuation radiance at optical depth $\ln 2$ or the chord midpoint, whichever comes first.

[[Facets Torus | Built-in meshes in the GPU turntable. The surface and the view change while the interior samples stay in object space.]]

## Coverage at sharp edges

At a corner, several neighbours of a trilinear lookup may lie outside the solid. The preview interpolates premultiplied radiance and coverage together. An inward vertex estimate supplies the missing weight. This softens the step at the last fully sampled voxel. The diagnostic mode keeps missing probes black so they remain countable.

In three offscreen views of a separate 64,566-triangle research mesh, the preview took 1.02 to 1.10 ms at 768 square and 1.62 to 2.57 ms at 1536 square. These medians exclude the bake and presentation. The preview approximates transmission and can miss other layers or bent paths. The CPU reference follows those paths. Three poses cannot establish temporal stability.

# H. A room that changes every frame {#a-room-that-changes-every-frame}

The live arena moves the lights and the balls. A fixed image response would expire each frame. Instead the shader intersects rays with spheres and room planes and follows successive mirror reflections. The court has a goal. Walk backwards through the cyan doorway and the floor, ceiling and all four walls become mirrors.

[[mirrors mirrors-64 | One camera pose with 24 balls. Six bounces on the left and 64 on the right. The extra depth is most visible between the repeated luminous frames.]]

## Moving volumes

Each room has three moving spheres of light with a bright core and a soft halo. As in the quartic fog example by matejlou (2025), the shader integrates a radial density proportional to $(1-r^2)^2$ inside the unit sphere. Clipping the chord at the next hit keeps a foreground ball in front of the glow. Reflection and transmission rays sample the same moving volumes.

The shader estimates coloured spill on nearby surfaces and checks the partition at the door. The original build omitted ball shadows from these lights. Appendix Q measures the updated shader. Clear balls in the starting layout use indices 1.33, 1.42, 1.52 and 1.76. Frosted glass blends a diffuse response with transmission. Jade approximates scattering from chord length and lighting at both ends.

## Choosing a stopping point

The camera follows up to 64 mirror bounces. In version 1.0.0 secondary rays from balls and the polished court floor followed at most two. Each mirror absorbs a fraction of the light. At the limit the shader estimates the remaining illumination from the sky. A ray hitting an ordinary surface can finish earlier. The limit controls the longest path, while the view determines how many pixels pay for it.

# I. The cost of another reflection {#the-cost-of-another-reflection}

{{arena}}

At six bounces the empty room takes 1.37 ms. Adding 24 balls costs another 1.56 ms. Going from 24 to 96 adds 5.83 ms. At 64 bounces the empty room alone costs more than twice the entire 24-ball scene at six.

These differences include paths that end sooner when they hit a ball. The baseline keeps the lights, mirror geometry and shader. Each number covers CPU encoding, submission and GPU completion for one native offscreen draw. It excludes simulation, display and readback. The arena runs its own analytic tracer. This table cannot tell us the cost of a lookup in the static solver.

We held a 1536 × 1536 view fixed on an Apple M4 Max with Metal. We rotated the order of the settings, discarded two warmups per setting per run and pooled nine draws from each of two runs. Each cell is the median of 18 draws in milliseconds.

[[game slider | The opening kick and the settings panel. The sliders change the ball count and the camera ray limit independently.]]

## Choosing what to reuse

A diffuse wall can forget the viewing direction. A mirror can rule out objects beyond a bundle’s reach. An isotropic collision can forget the incoming path. Each shortcut starts by asking what the next answer can afford to forget.

# J. Where the bake gets faster {#where-the-bake-gets-faster}

After version 1.0.0 we revisited two questions about geometry. Where can the studio place a light probe? How far can a ray in the game travel before it reaches a surface? The first question comes up when the studio bakes lighting. The second lets us prepare one shape for the game before it ships.

## One test for a stretch of empty cells

Imagine a line through a doughnut. It enters the dough, crosses the hole, enters the dough again and emerges on the other side. If we know where the surface might be, how often do we need to ask whether we are inside?

Solid voxelisation can use crossing parity (Nooruddin and Turk, 2003). Here the studio marks cells that might touch a triangle. In the gaps between marks, a line joining adjacent cell centres cannot cross the shell. We test the first centre in each gap along $x$ and copy the result until the next mark or the end of the row. We start afresh after every mark. A grazing contact can split a gap without changing sides, so simply flipping the answer at each mark would fail.

At each tested centre we trace in one fixed direction and compare the nearest entering and exiting faces. On a closed, outward-facing mesh an exit comes first if we are inside. For $F$ unmarked cells in $R$ runs the number of nearest-face queries falls from $2F$ to $2R$. We still visit every cell.

On the procedural shells, including the torus, both methods agreed on all 262,144 entries of the $64^3$ grid. We alternated their order over nine trials on an Apple M4 Max. Median CPU classification time fell from **4.606 ms to 0.419 ms**, about elevenfold. That saves 4.19 ms during setup. The subsequent scattering walks and the number of samples per probe stay the same.

## From a scan to a distance field

The arena uses a different representation. The Stanford Bunny file lists 35,947 vertices. Its 69,451 triangles reference 34,834 of them. We close five boundary loops with fans of triangles, bringing the total to 69,674. This is a different input from the repaired mesh in the moving camera experiment.

The old converter sampled 21 points per triangle and used a spatial index to find nearby tangent planes. The new converter tracks surface crossings along each row to determine the sign. Within 2.5 voxels of the surface it measures distance directly to triangles. Farther out, we apply the separable squared distance transform of Felzenszwalb and Huttenlocher (2012). We smooth the result and store one byte per voxel.

With dependencies cached and the Rust binary built, median time from process launch to exit fell from **1.73 s to 32.9 ms** over five runs each. This includes loading the scan and writing the field. The two fields disagree on the sign of 930 of 2,097,152 samples. Within one voxel of the old surface the mean absolute change was 0.016 voxel and the largest was 0.75. A small shift can move a highlight or bend a refracted ray.

# K. Seven rabbits, one shape {#seven-rabbits-one-shape}

How many rabbits do you see? In this experiment four jade statues and three glass ones share a single $128^3$ distance field, just 2 MiB. Each reflected view sends rays back through the same scene. The mirrors add work without adding a single vertex.

[[jade-gallery glass-rabbit | Two views of the gallery at 768 × 768. The floor repeats the jade statue. The glass bends the luminous frames behind it. Stanford Bunny courtesy of the Stanford University Computer Graphics Laboratory.]]

## Which rays can reach a statue?

Each frame we find the largest $z$ coordinate reached by any ball, including its radius. A segment entirely beyond that plane skips every ball. We clip the ray at the nearest wall or ball and test it against seven spheres enclosing the statues. For surviving statues we march by sampled distance. Hart’s sphere tracing (1996) requires a conservative distance bound. Smoothing and quantisation leave that guarantee unproven here.

Holding the field fixed, three saved views matched byte for byte before and after this change.

## What do extra reflections cost?

Press **J** or tap **Rabbits**. Use **B** or **Secondary** to allow two, four or six mirror bounces after a reflection or transmission at an object or the court floor. The camera limit caps this choice. The next solid receives simplified shading. Inside a glass rabbit the shader separately follows up to three segments, allowing two internal reflections before the last exit attempt.

{{rabbits}}

With 96 balls and six camera bounces, we rotated through three views at 1536 × 1536 on an M4 Max with Metal. Each median covers 18 draws over two runs, after two warmups per setting and view in each run. We timed CPU encoding through GPU completion, excluding simulation, display and readback.

Raising the secondary limit from two to six cost 0.14 ms on the court and 6.75 ms facing jade.

# L. Six lookups for a segment {#six-lookups-for-a-segment}

A ball rolls through the doorway. The next frame has to put it in the right place in every mirror. Can we rule it out for a whole family of rays without saving a single reflection?

## Store the endpoints

Take one axis. A ball covers an interval $[l,h]$ and the ray segment projects to $[a,b]$, with the smaller coordinate first. They can meet only if $l \le b$ and $h \ge a$. That gives us two questions we can answer for all the balls at once.

We adapt range-encoded bitmap indexing (Chan and Ioannidis, 1998). Divide the axis into 16 bins. In the first table, mark each object's bit in the bin of its lower endpoint. Sweep from left to right, carrying forward every bit seen so far. Do the same for upper endpoints in reverse. Read the first table at $b$ and the second at $a$. Intersect those masks and repeat for the other two axes.

We store six rows of 16 masks, each 256 bits wide in the arena. That is **3,072 bytes** for 256 slots. The CPU rebuilds the rows from the current bounds for each draw. The shader reads six masks per block of 128 objects and tests surviving IDs in their original order.

An endpoint can share a bin with a near miss. A diagonal can pass beside an object while overlapping it on all three axes. Both cases cost an extra intersection test. We pad the bounds outwards, retain touching intervals and clamp coordinates beyond the grid to the end bins. The final shape test decides the hit.

## The same rule on two renderers

{{segments}}

The camera faces the mirrors at 1536 × 1536 with two secondary bounces. We ran the same native Metal test on the M4 Max before and after adding the masks, with two warmups and nine timed draws per setting at each revision. At six camera bounces the median fell from 9.995 to 5.167 ms. All 13 saved arena views matched byte for byte. Those checks cover selected poses, and the two timing runs took place separately.

The CPU gallery gives the same builder the bounds of spheres and tilted panels. For a panel we take the absolute rotation matrix times its local half extents. Reflected segments end at the next wall. At 256 × 256 and 16 samples per pixel, one render took 59.50 ms with a full scan and 19.79 ms with masks. Both use the same paths. The indexed render also uses the existing camera tile masks, so the difference includes both shortcuts. All three gallery regression poses matched the full scan exactly.

# M. A pattern on the surface {#a-pattern-on-the-surface}

Follow one blue flower from the rabbit’s cheek into the mirror. It should stay put as you walk. How much does it cost to keep it there?

We generate a 256 × 256 tile once. Its nine levels of detail occupy 87,381 bytes. The shader uses triplanar texturing (Geiss, 2007) in the statue’s own coordinates. It weights each sample by the eighth power of the corresponding normal component. Longer paths see a coarser level, which keeps the pattern legible in reflections.

[[painted roman | The Stanford Bunny with cobalt decoration and Marcus Aurelius in jade. Scans courtesy of the Stanford University Computer Graphics Laboratory and Musée Saint-Raymond / IMA Solutions (CC0 for the Roman scan).]]

Press **J** to visit the gallery. **V** cycles through the rabbit, [Marcus Aurelius](https://commons.wikimedia.org/wiki/File:MSR-Marc_Aur%C3%A8le-Ra61b.stl) and Selene, a procedural bust. **T** changes the finish. The Roman scan has 489,920 triangles. Each shape occupies 2 MiB in the game. Neither the mirrors nor the new finish require another copy.

{{finish}}

We held the camera fixed at 1536 × 1536 with 96 balls and six camera bounces on the M4 Max. We alternated which finish went first, discarded three warmup pairs per setting and pooled 18 pairs from each of two runs. Each column gives the median of 36 complete offscreen draws. Painting Marcus changed the median by $-0.062$ ms at two secondary bounces and +0.102 ms at six. With differences this small, run-to-run variation matters.

# N. When light turns sideways {#when-light-turns-sideways}

Put a lamp behind one ear of a rabbit. Can it light the other ear? A calculation confined to one line through the head has no way to move light sideways.

We first tried a two-stream version of layer adding (Prahl, 1995). Each layer transmits light and reflects some back. If the two facing surfaces reflect fractions $a$ and $b$, each round trip multiplies the remaining light by $ab$. Summing the series gives $1/(1-ab)$ when $ab<1$. We can join adjacent layers, then join the results until a single response describes the whole line. Moving a light along that line is cheap. Moving the camera changes the line.

## A response at each voxel

Now let light travel along the axes, face diagonals and body diagonals of a cube. This discrete ordinates calculation (Fiveland, 1988) uses the 26-point Lebedev rule (1976). At each occupied voxel we average the incoming light with angular weights, multiply by the scattering albedo and send the result out in every direction on the next sweep. Empty stretches transmit the light unchanged.

[[roman-orbit-streams | Marcus Aurelius in a scattering medium. First the camera turns, then the light turns. The captions time the CPU camera pass only. Scan by Musée Saint-Raymond and IMA Solutions (CC0).]]

Sloan et al. (2002) use spherical harmonics for precomputed radiance transfer. Wang et al. (2005) relight translucent objects with single and multiple scattering. We solve once for each incident direction and add the responses with new weights. Each of the bust’s 105,288 occupied voxels stores 26 RGB responses. The whole set occupies 31.3 MiB.

Xing et al. (2024) combine ray tracing with a wavelet cache of incoming radiance. Here each stored value tells us how much a particular sky direction contributes when lit at unit intensity. Changing the sky changes only the weights.

On the M4 Max, baking those responses took 364 ms. Changing the light took **0.307 ms** against **12.799 ms** for a fresh six-order solve. These are CPU medians over five skies. Drawing the lit volume at 384 × 384 took another 1.00 ms across five camera angles. The largest absolute channel difference between the two fields was below 0.000001. Both methods use the same angular approximation.

# O. A rabbit you can walk through {#a-rabbit-you-can-walk-through}

Walk towards the white rabbit to the right of the goal. The markings on the wall fade. Keep walking and they come back. Light scattered towards your eye replaces the light lost along the path through the cloud.

[[cloud-gpu-strip | A cloud shaped from the Stanford Bunny. First the eye moves, then the sky changes. Each panel is a separate 640 × 640 offscreen draw on Metal.]]

We perturbed the rabbit’s distance field with four scales of noise. The resulting cloud fills 502,408 voxels. We kept all 26 directions and eight scattering orders. How many responses do we need to store if the sky only changes between daylight and evening?

We restrict the lighting basis to three patterns, applying the same linear transfer principle as Sloan et al. (2002). One represents the sky gradient and two represent broad sun patterns. The cloud scatters every colour equally, so a single solve can carry one pattern in each colour channel. The renderer assigns colours later. Since the opacity stays fixed, it can even wait until the end of a camera ray before mixing the three contributions.

On the M4 Max the CPU bake took 91 ms. Packing and uploading the 16 MiB texture took 12 ms. With the eye and sky changing together, 32 draws took a median **0.447 ms** each, including the uniform update, submission and wait. We excluded readback and display. Across eight checked angles, the largest linear RGB root mean square error against the CPU camera rounded to 0.000081. The GPU uses half-precision texels and hardware filtering.

Changing the camera leaves the three responses intact. Changing the density, the scattering properties or the set of sky patterns calls for a new solve. A material that scatters red and blue differently would also need separate colour responses for each pattern.

# P. Five clouds in the arena {#five-clouds-in-the-arena}

Walk through the rabbit on the court and look back. The cloud stays put, but the distance you see through it changes with every step. Press **J** to reach the other four. In a mirror, a single line of sight can cross the same cloud several times.

[[cloud-court cloud-gallery | The court and the far gallery. All five clouds share one texture. Stanford Bunny courtesy of the Stanford University Computer Graphics Laboratory.]]

The arena uses 28% of the experiment’s extinction so that a player inside the cloud can still see the ball. We recomputed the scattering with the same grid, 26 directions and eight orders. Players and balls pass straight through. For moving lights we approximate the glow by splitting it at the mean depth of absorption. The lights do not change the baked scattering.

## How much of the box is empty?

The ears occupy a narrow part of the cube. At load time we divide the volume into four horizontal bands and bound the occupied texels in each, allowing for the reach of trilinear filtering. A ray can skip everything before the first possible contribution and after the last. We keep the original sample positions, fetch four texels together and accumulate them in order. Each volume keeps its own bounds.

We checked the shortcut against a full march in the gallery and in a second scene with two disconnected sheets, each one voxel thick. Both 768 × 768 images matched their controls pixel for pixel. Loading the sheets and drawing the original court again left its image unchanged.

In separate runs on the M4 Max, the median court draw fell from **3.90 to 3.24 ms**. The gallery fell from **21.39 to 14.29 ms** and the view towards glass from **26.11 to 16.30 ms**. These are complete offscreen draws at 1536 × 1536 with 96 balls, plain surfaces, six camera bounces and two secondary bounces. Each median covers nine draws after two warmups, from CPU submission through GPU completion. Browser frame intervals also include presentation and scheduling.

# Q. What do moving shadows cost? {#moving-shadow-cost}

In the original comparison build, walls blocked moving lights outside the doorway, but balls cast no shadows from those lights. The revised shader intersects the light’s direction masks with the finite segment masks from Appendix L. For each surviving ball it estimates how much of the bright core is covered. Glass and jade tint the transmitted light. This approximation affects direct illumination. It does not trace refracted caustics.

## Four versions of the same draw

**Original** is the build without ball shadows (`944381f`). **First shadows** adds them (`623dbb7`). **Current on** ([`1dee704`](https://github.com/tavurth/chord-light/commit/1dee704c79f89642abe28102cbbe63000d014f69be2b75920f0315e4ac15d59f)) also culls distant floor contact terms, fits segment grids to the balls and bounds statue marches more tightly. **Current off** disables the shadow calculation in that shader while retaining mask construction and upload. Only the last two columns isolate the cost of shading with those masks.

{{shadows}}

The first column gives the ball count and pose. Each time is the median of 32 offscreen draws in milliseconds on an Apple M4 Max using Metal at 1536 × 1536. Each round drew all four versions in a balanced order after four warmup rounds per view. We allowed six camera and two secondary mirror bounces. The kick poses freeze the simulation after 0.5 s. Times include frame preparation, upload, submission and GPU completion. They exclude simulation and presentation.

## When the savings cover the extra work

We computed the percentage reduction within each round, then took the median. Against first shadows, the current shader saved 15.9% and 17.7% in the 96-ball opening and kick poses, and 29.2% and 34.9% at 256 balls. The original floor loop visited every ball per floor pixel. Spatial masks now skip distant contact terms that round to unit attenuation. The comparison includes several changes, so it cannot assign the entire saving to floor culling.

With 256 balls after the kick, **current on beat the original in all 32 rounds** (15.7% median saving). A second run gave 31 of 32 and 11.5%. The smaller opening advantage of 1.3% reversed to a 0.4% cost on repeat. Both 96-ball court poses remained slower than the original. The current shader with shadows off was faster in every court round. In the gallery and glass views the current version beat the original in only 17 and 18 of 32 rounds, respectively.

# R. Do the bounds transfer to new geometry? {#geometry-checks}

A useful bound must retain every potential hit as the geometry changes. We checked three different failure modes by comparing candidate sets, rendered pixels and cached lighting with controls that bypass the shortcut under test.

## Sparse and clustered objects

The CPU tree splits objects at the median along the widest spread of centres. Each node fits a 16-bin grid per axis to its contents. A bit selects a child or, at a leaf, an original object ID. The GPU arena fits grids to groups of 128 IDs each frame and retains a 256-ball limit.

We generated sets of 0, 1, 32, 33, 1,024 and 4,097 objects with sparse IDs, flat clusters and point bounds. For each set, 256 queries included zero-length segments, axis-parallel segments and long diagonals. Across all 1,536 queries, the tree retained every object whose box overlapped the segment’s endpoint box. Extra candidates still require exact intersection tests.

## Replacing a distance field

The loader derives a sphere and four horizontal bands from each 128³ distance field, allowing for trilinear filtering. The shader keeps the first sample fixed and shortens the march at the last possible exit. We replaced the packaged scans after the bounds cache had been used.

[[generated-0 generated-1 generated-2 | Replacement fields at 768 × 768. A wide box, two separated spheres and a thin slab test coverage near the cube edges, across gaps and along narrow features.]]

All three images matched the full-cube control byte for byte. The control also enabled all active ball candidates. These tests check culling for the sampled views. Both paths use the same distance samples and marching rule.

## Editing cached geometry

In the Cornell room we changed both blocks, the mirror and the lamp together over 12 steps at grid side 16 with 97 directions. Each update retraced fewer links than a full bake. Every link and both lighting arrays matched a fresh bake. When a resize changed receiver addresses, the renderer retraced the full field. This test covers the Cornell surface model.

# Reproducing the experiments

Run these commands from the [Chordlight repository](https://github.com/tavurth/chord-light) with Rust and Cargo. The built-in scenes ship with the code. If font discovery fails, set `CORNELL_FONT` to a TrueType file.

~~~sh
cargo test --locked --release glass_ablation -- --ignored --nocapture
cargo test --locked --release --features gpu
cargo run --release -- --compare target/chordlight 768 256
cargo run --release -- --bundles target/chordlight 768 256
cargo run --release -- --transfer --shells target/chordlight 768 256
cargo run --release -- --operators target/chordlight 384
cargo run --release -- --streams target/chordlight 384
cargo run --release --features gpu -- --cloud-gpu target/chordlight 640
cargo run --release --features gpu -- --spin --shells --uncapped
~~~

Use v1.0.0 for the original mirror table. At `6be6aa5` run `shared_interior` and `gallery_cost`. Compare `mirror_cost` at `00092a3` and `cdce50f`. Use `texture_cost` at `7e37a65` for finishes. Run each GPU test separately, substituting the test name below.

~~~sh
cargo test --release --features gpu viewer_frames -- --ignored --nocapture
~~~

For Appendix Q, run `python3 paper/arena_comparison.py` with both historical commits available. Appendix R uses the CPU tests and `viewer_frames`, which also saves the cloud images.

## In the browser

Select **Play arena**, kick a ball and back through the cyan door. The browser counter includes display pacing. WebAssembly runs the simulation and WebGPU draws the scene. Saved views remain available without WebGPU.

## At the keyboard

In the viewer, Left and Right select meshes, Space pauses the orbit and Tab cycles rendering modes. Press **G** to enter or leave the arena. Move with WASD, sprint with Shift, aim with the mouse and kick with Space or a click. **M** toggles mirrored court walls. **Tab** opens settings. **R** replays the layout and **N** shuffles balls and lights.

## Source and scope

The repository README maps experiments to files and describes the closed PLY workflow. The gallery includes derived data and images of the Stanford Bunny under [separate terms](https://graphics.stanford.edu/data/3Dscanrep/). The source scan is omitted.

The experiments began in Cascade (checkpoint `7d4a29d4`). Chordlight adds empty-room controls and repeat runs. Compare CPU timings within each experiment. The static field, turntable and arena use different approximations and bounded paths.

# References

Akenine-Möller, T. (2001). [Fast 3D triangle-box overlap testing](https://doi.org/10.1080/10867651.2001.10487535). *Journal of Graphics Tools*, 6(1).

Arvo, J. and Kirk, D. (1987). [Fast ray tracing by ray classification](https://doi.org/10.1145/37402.37409). *ACM SIGGRAPH Computer Graphics*, 21(4), 55–64.

Bauer, D., Wu, Q., Gadirov, H. and Ma, K.-L. (2026). [GSCache: Real-time radiance caching for volume path tracing using 3D Gaussian splatting](https://doi.org/10.1109/TVCG.2025.3634634). *IEEE Transactions on Visualization and Computer Graphics*, 32(1), 901–911.

Chan, C. Y. and Ioannidis, Y. E. (1998). [Bitmap index design and evaluation](https://doi.org/10.1145/276304.276336). *SIGMOD*.

De la Cruz Rodríguez, J. and Piskunov, N. (2013). [DELO-Bézier formal solutions of the polarized radiative transfer equation](https://doi.org/10.1088/0004-637X/764/1/33). *The Astrophysical Journal*, 764(1), 33, §4.

Deakin, L. J. and Knackstedt, M. A. (2020). [Efficient ray casting of volumetric images using distance maps for empty space skipping](https://doi.org/10.1007/s41095-019-0155-y). *Computational Visual Media*, 6, 53–63.

Debevec, P., Hawkins, T., Tchou, C., Duiker, H.-P., Sarokin, W. and Sagar, M. (2000). [Acquiring the reflectance field of a human face](https://doi.org/10.1145/344779.344855). *SIGGRAPH*.

Engel, K., Kraus, M. and Ertl, T. (2001). [High-quality pre-integrated volume rendering using hardware-accelerated pixel shading](https://doi.org/10.1145/383507.383515). *Graphics Hardware*.

Felzenszwalb, P. F. and Huttenlocher, D. P. (2012). [Distance transforms of sampled functions](https://theoryofcomputing.org/articles/v008a019/). *Theory of Computing*, 8, 415–428.

Fiveland, W. A. (1988). [Three-dimensional radiative heat-transfer solutions by the discrete-ordinates method](https://doi.org/10.2514/3.105). *Journal of Thermophysics and Heat Transfer*.

Geiss, R. (2007). [Generating complex procedural terrains using the GPU](https://developer.nvidia.com/gpugems/gpugems3/part-i-geometry/chapter-1-generating-complex-procedural-terrains-using-gpu). *GPU Gems 3*, ch. 1.

Goral, C. M., Torrance, K. E., Greenberg, D. P. and Battaile, B. (1984). [Modeling the interaction of light between diffuse surfaces](https://doi.org/10.1145/964965.808601). *ACM SIGGRAPH Computer Graphics*, 18(3).

Greger, G., Shirley, P., Hubbard, P. M. and Greenberg, D. P. (1998). [The irradiance volume](https://www.gene.greger-weltin.org/professional/publications/irradiance_volume_ieee.html). *IEEE Computer Graphics and Applications*, 18(2), 32–43.

Haines, E. A. and Wallace, J. R. (1994). [Shaft culling for efficient ray-cast radiosity](https://erich.realtimerendering.com/ShaftCulling91.pdf). In P. Brunet and F. W. Jansen (eds.), *Photorealistic Rendering in Computer Graphics*, pp. 122–138. Springer. Presented at the Second Eurographics Workshop on Rendering, Barcelona, 1991.

Hart, J. C. (1996). [Sphere tracing, a geometric method for the antialiased ray tracing of implicit surfaces](https://doi.org/10.1007/s003710050084). *The Visual Computer*, 12, 527–545.

Heckbert, P. S. and Hanrahan, P. (1984). [Beam tracing polygonal objects](https://doi.org/10.1145/964965.808588). *ACM SIGGRAPH Computer Graphics*, 18(3), 119–127.

Jarosz, W., Donner, C., Zwicker, M. and Jensen, H. W. (2008). [Radiance caching for participating media](https://doi.org/10.1145/1330511.1330518). *ACM Transactions on Graphics*, 27(1), 7.

Krüger, J. and Westermann, R. (2003). [Acceleration techniques for GPU-based volume rendering](https://doi.org/10.1109/VISUAL.2003.1250384). *IEEE Visualization*.

Lebedev, V. I. (1976). [Quadratures on a sphere](https://doi.org/10.1016/0041-5553(76)90100-2). *USSR Computational Mathematics and Mathematical Physics*, 16(2), 10–24.

Levoy, M. and Hanrahan, P. (1996). [Light field rendering](https://graphics.stanford.edu/papers/light/). *Proceedings of SIGGRAPH ’96*, pp. 31–42.

Leyvand, T., Sorkine, O. and Cohen-Or, D. (2003). [Ray space factorization for from-region visibility](https://doi.org/10.1145/882262.882313). *ACM Transactions on Graphics*, 22(3).

matejlou (2025). [Analytic fog rendering with volumetric primitives](https://matejlou.blog/2025/02/11/analytic-fog-rendering-with-volumetric-primitives/). Technical blog, 11 February, “Quartic Density”.

Max, N. (1995). [Optical models for direct volume rendering](https://doi.org/10.1109/2945.468400). *IEEE Transactions on Visualization and Computer Graphics*, 1(2).

Meister, D., Ogaki, S., Benthin, C., Doyle, M. J., Guthe, M. and Bittner, J. (2021). [A survey on bounding volume hierarchies for ray tracing](https://doi.org/10.1111/cgf.142662). *Computer Graphics Forum*, 40(2).

Müller, T., Rousselle, F., Novák, J. and Keller, A. (2021). [Real-time neural radiance caching for path tracing](https://doi.org/10.1145/3450626.3459812). *ACM Transactions on Graphics*, 40(4).

Nooruddin, F. S. and Turk, G. (2003). [Simplification and repair of polygonal models using volumetric techniques](https://doi.org/10.1109/TVCG.2003.1196006). *IEEE Transactions on Visualization and Computer Graphics*, 9(2).

Novák, J., Georgiev, I., Hanika, J. and Jarosz, W. (2018). [Monte Carlo methods for volumetric light transport simulation](https://doi.org/10.1111/cgf.13383). *Computer Graphics Forum*, 37(2).

Parker, S., Shirley, P., Livnat, Y., Hansen, C. and Sloan, P.-P. (1998). [Interactive ray tracing for isosurface rendering](https://doi.org/10.1109/VISUAL.1998.745713). *IEEE Visualization*.

Prahl, S. A. (1995). [The adding–doubling method](https://omlc.org/~prahl/pubs/pdf/prahl95c.pdf). *Optical-Thermal Response of Laser-Irradiated Tissue*, ch. 5.

Ribardière, M., Carré, S. and Bouatouch, K. (2011). [Adaptive records for volume irradiance caching](https://doi.org/10.1007/s00371-011-0573-z). *The Visual Computer*, 27(6–8).

Sloan, P.-P., Kautz, J. and Snyder, J. (2002). [Precomputed radiance transfer for real-time rendering in dynamic, low-frequency lighting environments](https://www.microsoft.com/en-us/research/publication/precomputed-radiance-transfer-real-time-rendering-dynamic-low-frequency-lighting-environments/). *ACM Transactions on Graphics*, 21(3), 527–536.

Stadlbauer, P., Tatzgern, W., Mueller, J. H., Winter, M., Stojanovic, R., Weinrauch, A. and Steinberger, M. (2025). [Adaptive multi-view radiance caching for heterogeneous participating media](https://doi.org/10.1111/cgf.70051). *Computer Graphics Forum*, 44(2), e70051.

Wald, I., Woop, S., Benthin, C., Johnson, G. S. and Ernst, M. (2014). [Embree: A kernel framework for efficient CPU ray tracing](https://doi.org/10.1145/2601097.2601199). *ACM Transactions on Graphics*, 33(4).

Wang, R., Tran, J. and Luebke, D. (2005). [All-frequency interactive relighting of translucent objects with single and multiple scattering](https://doi.org/10.1145/1073204.1073333). *ACM Transactions on Graphics*, 24(3).

Ward, G. J., Rubinstein, F. M. and Clear, R. D. (1988). [A ray tracing solution for diffuse interreflection](https://eta.lbl.gov/publications/ray-tracing-solution-diffuse). *ACM SIGGRAPH Computer Graphics*, 22(4).

Weiss, S. and Westermann, R. (2021). [Analytic ray splitting for controlled precision DVR](https://doi.org/10.2312/evs.20211051). *EuroVis Short Papers*.

Whitted, T. (1980). [An improved illumination model for shaded display](https://doi.org/10.1145/358876.358882). *Communications of the ACM*, 23(6), 343–349.

Xing, Y., Pan, G., Chen, X., Wu, J., Wang, L. and Wang, B. (2024). [Real-time all-frequency global illumination with radiance caching](https://doi.org/10.1007/s41095-023-0367-z). *Computational Visual Media*, 10(5), 923–936.

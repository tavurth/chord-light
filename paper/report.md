# Abstract

At first the numbers looked like a mistake. In a scene of nine glass spheres we gave the renderer 151 million camera samples. It could settle the first hit for nearly 99% of them in groups. The image matched the accelerated control pixel for pixel. How much time did that save? Less than five percent.

The missing work was on the far side of the glass. A single camera ray can split into a reflection and a transmission. Those paths can split again. By the time the image was complete, the renderer had processed 925 million secondary segments.

Chordlight asks which part of a light path we can compute once and which part we must follow again. We start with a room whose walls remember light, add mirrors that make direction matter, then follow a ray into a translucent solid where it can lose its direction entirely.

At six bounces the mirror room took 1.37 ms to draw empty and 2.93 ms with 24 balls. Rejecting balls in groups cut a later 96-ball draw from 10.00 to 5.17 ms on an Apple M4 Max. Finally, we turned the Stanford Bunny into a cloud the player can walk through.

**Keywords** · light transport, ray bundles, participating media, radiance caching, real-time rendering

[[lights mirrors | The court opens into a room with six mirrored surfaces. Both views use analytic sphere intersections.]]

# Where the tree ends

Imagine a valley at sunrise. A ridge hides the sun from a thousand points below it. Why should each point have to discover the same ridge?

The original idea was to describe empty space from the top down. A large cell could span most of a valley. Subdivide only where an obstacle changes which light paths are possible. If a parent already knows that a light is visible or blocked, every suitable child can inherit that answer. The renderer can then address the answers directly.

The Cornell experiment tests this idea in a room with two rotated blocks, a mirror sphere and one area light. It starts with diffuse receivers spaced roughly 3 cm apart. For each occupied cube, the builder bounds the family of segments from its receivers to each of 64 lamp samples. It accepts a shared decision only when the bounds settle the whole family. Uncertain cases split or use individual visibility rays.

[[base-strip | Cornell box. From left to right, direct light, scalar paths, the diffuse field and a one-sample field render. Compare the ceiling and the shadow under the short block.]]

## A lookup still needs a surface

The builder publishes a face directory and discards the tree. Each receiver has 256 directional links for up to six hits. A query interpolates four nearby values, excluding buried samples. Mirror views still trace their reflected rays. Interpolation and filtering soften some contact detail.

In the initial pose, direct visibility took **1.58 ms** with inheritance and **2.79 ms** with individual segments. The masks matched. The complete field took **39.88 ms** to build for 25,757 receivers. Reading 65,536 *known* diffuse hits on one CPU thread took **0.450 ms**, including address calculation, interpolation and RGB writes.

Generating a camera image adds visibility and sampling. At 256 samples per pixel the field took 265.44 ms against 3,384.94 ms for scalar paths, with linear RGB root mean square error (RMSE) of 0.01337. Moving the lamp cost 9.72 ms to update. Moving the block required a 34.23 ms rebuild. These are room measurements. Extending the hierarchy to a planet and its atmosphere remains open.

# How many dimensions does light need?

Stand by a red wall and move your head sideways. Almost the same patch of red stays in view. Now replace the wall with a mirror. A small movement reveals another part of the room. Storing one colour at that point no longer tells us what we will see.

## Five coordinates for a ray

Choose a starting point $(x,y,z)$ and a direction. A direction has two independent coordinates because its length is fixed. On a cube face we can use two slopes $(a,b)$. For a ray travelling towards increasing $z$, its transverse position at depth $z'$ is

$$x'=x+a(z'-z),\qquad y'=y+b(z'-z).$$

A range of values for each coordinate describes a bundle. If its entire footprint misses a sphere, we can discard the sphere for every ray in that bundle. A single bit in a mask records the decision.

## When four are enough

Put two transparent sheets across the room. Mark where a ray crosses each sheet. Two marks, each with two coordinates, specify an oriented line once we choose a crossing order. In empty, clear space the radiance stays the same as we slide along it. The fifth coordinate appears redundant.

{{ray}}

Now put a ball between the sheets. Start just before the ball and the ray hits it. Start just beyond it and the ray misses. The two marks are unchanged. A first-hit query needs to know *where along the line the ray starts*. This is why the gallery retains depth. The two-sheet picture explains a possible reduction. The running program uses five coordinates.

## What about colour and time?

A spectral description can add wavelength and time, giving $L(x,y,z,a,b,\lambda,t)$. Chordlight stores RGB values and updates a scene clock. It samples neither a wavelength axis nor a history of scenes. Even one extra coordinate with 32 bins multiplies a dense table by 32. The practical question is whether a particular answer depends on that coordinate at all.

# A volume of rays

The gallery contains 24 spheres and six tilted panels. A 32-bit word can tag all 30 objects. The five-coordinate index stores one such mask at each address. A set bit means an object is worth testing. The closest surviving intersection still decides what the ray sees.

The projected variant makes a useful trade. It stores separate masks for $(z,x,a)$ and $(z,y,b)$ and intersects them. An object can survive at different depths in the two projections. This costs an extra test but preserves real hits. With 32 bins per coordinate and six orientations the two tables need 1.5 MiB. A dense five-axis version at that resolution would need 768 MiB.

The camera groups samples into 8 × 8 pixel tiles. A perspective tile spans a cone from one eye. An orthographic tile spans parallel directions from an area. When the builder cannot prove one answer for a tile, it splits the tile into four, down to a single pixel if necessary. A flat mirror can preserve a bundle. Curvature and roughness usually break it apart.

[[gallery-bundles-strip | Gallery. The last panel shows the first decision. Teal marks a plane, blue a sphere, grey a constant result and orange an unresolved search.]]

## What the bundles saved

{{bundles}}

Each row covers 150,994,944 primary samples. Times are CPU milliseconds for one render per method, excluding field or index setup. The control uses the diffuse field or an index for secondary rays. The bundled column includes tile construction. All three bundled images matched their respective controls exactly in linear RGB. The Cornell control itself approximates indirect light.

Regrouping the Cornell rays cut the control time by 39%. In the gallery 420 million secondary segments remained. Glass left 925 million. The same shortcut saved just 4.6% there.

# Glass and closed solids

Where did the upper-left sphere go? The optical bench repeats the same chart behind nine equal spheres. Only the refractive index changes, from 1.00 to 2.42. At the upper left, light passes between two media with the same index. The interface disappears. Further along the chart, increasing the index bends the pattern and strengthens the reflected image.

[[glass-indices | The nine-index bench uses an orthographic camera. The chart, sphere radius and viewing distance stay fixed.]]

The sphere tracer uses Snell refraction and unpolarised Fresnel power. It follows both branches, including internal reflections. Inside a sphere the next boundary lies one chord away. The six-segment limit truncates longer paths. The model omits dispersion and caustics on diffuse receivers.

## From spheres to triangles

On a planar triangle, parallel rays in a beam project to a parallelogram. Bounds on barycentric coordinates and distance can prove that the whole footprint hits that triangle first. An unresolved beam keeps a short candidate list or falls back to a general search.

The mesh tracer samples one Fresnel branch per hit. A closed, outward-wound mesh makes entry and exit meaningful. A hole can leave a path inside forever. Pairing opposite edges catches open boundaries, although it cannot rule out self-intersections. Facet normals stay flat, so a sharp highlight can be a property of the mesh.

# After a scattering event

Imagine freezing a path at its first collision inside jade. If we know where it stopped, do we still need to know which way it came in?

In this model a collision picks a fresh direction. The original camera cone no longer bounds the path. Two independent structures help here. One describes where a surface can occur. The other estimates how much radiance remains after a collision.

[[shells-strip | Procedural shells. The first two views compare clear glass with individual and bundled searches. Absorption darkens the third. Multiple scattering returns coloured light in the fourth.]]

## Skipping empty geometry

A 64 × 64 × 64 surface grid stores triangle candidates. For each of eight direction octants a cell also records the largest surface-free cube starting there. A ray can jump to the exit of that cube. It must still account for the medium along the full distance. A cube may contain no triangles and still absorb nearly all incoming light.

In the reference, delta tracking samples candidate collisions at the maximum extinction rate and accepts them in proportion to the local rate. The absorption control stops at the first collision. The scattering model multiplies throughput by RGB albedo (0.63, 0.94, 0.85) and chooses a direction uniformly on the sphere.

## Sharing the continuation

Isotropic scattering makes the new direction independent of the old one. The bake samples that distribution at corners of fully interior cells. It groups escaping light by the remaining interface budget. At an eligible collision the renderer applies albedo once, interpolates eight probes and stops tracing that continuation. Thin features can have no eligible probes. There the ordinary walk continues.

The field survives camera motion. Changes to geometry, lights, the medium, the refractive index or the path budget invalidate it. Spatial interpolation introduces bias and nearby pixels share noise. Directional scattering would need a representation that retains angle.

# Integrating a chord

Within a voxel the extinction rate is constant. A trilinear radiance field restricted to a straight line is a cubic polynomial. With fractional distance $u$ and optical depth $x$, the four moments below suffice to integrate the source. The second equation joins intervals in ray order.

$$M_k(x)=\int_0^1 u^k x e^{-xu}\,du,\qquad k=0,1,2,3.$$

$$(S_1,T_1)\circ(S_2,T_2)=(S_1+T_1 S_2,\ T_1 T_2).$$

Here $S$ is emitted or scattered RGB and $T$ is transmission. Gaps in probe coverage use stochastic collisions. Each active pixel may cache up to 48 transfers. Reuse requires matching faces, direction and interface count, with both endpoints within 1/16 of a voxel width. The cache expires after each pixel. Sharp changes in extinction can introduce error.

[[shells-transfer-strip | The same baked field drives three CPU estimators. The timings include the per-pixel cache where used. The shared bake took 461.28 ms.]]

{{transfer}}

Times cover the full 768 × 768 procedural scene at 256 samples per pixel. Linear RGB RMSE compares 9,216 sampled pixels with an independent 8,192-sample reference. The ordinary 256-sample random walk scored 0.03120 on that subset. A finite reference still contains noise.

Integration reduced sampling noise while increasing work. The renderer visits each crossed cell and continues to a surface where a sampled walk might have stopped. Reuse recovered some of that cost. First-scatter lookup remained fastest on this scene.

# What survives a moving camera

For a fixed gallery view, bake one RGB response per pixel for each of four lighting circuits. Changing a circuit's colour or power requires four component-wise products and a sum per pixel in linear light. At 768 × 768 the responses occupy about 27 MiB. A dusk update took a median **0.269 ms** after a **2,692 ms** bake. The mean absolute difference from a fresh trace was below 0.00000008. A camera move invalidates these responses.

The mesh preview takes a different approach. It keeps the light field in object space. Front and back depth passes locate a straight chord. The shader integrates extinction along that chord and samples continuation radiance at optical depth $\ln 2$ or the chord midpoint, whichever comes first.

[[Facets Torus | Built-in meshes in the GPU turntable. The surface and the view change while the interior samples stay in object space.]]

## Coverage at sharp edges

At a corner, several neighbours of a trilinear lookup may lie outside the solid. The preview interpolates premultiplied radiance and coverage together. An inward vertex estimate supplies the missing weight. This softens the step at the last fully sampled voxel. The diagnostic mode keeps missing probes black so they remain countable.

In three offscreen views of a separate 64,566-triangle research mesh, the preview took 1.02 to 1.10 ms at 768 square and 1.62 to 2.57 ms at 1536 square. These medians exclude the bake and presentation. The preview approximates transmission and can miss other layers or bent paths. The CPU reference follows those paths. Three poses cannot establish temporal stability.

# A room that changes every frame

The live arena moves the lights and the balls. A fixed image response would expire each frame. Instead the shader intersects rays with spheres and room planes and follows successive mirror reflections. The court has a goal. Walk backwards through the cyan doorway and the floor, ceiling and all four walls become mirrors.

[[mirrors mirrors-64 | One camera pose with 24 balls. Six bounces on the left and 64 on the right. The extra depth is most visible between the repeated luminous frames.]]

## Moving volumes

Each room has three moving spheres of light with a bright core and a soft halo. Along each visible ray segment the shader integrates a radial density proportional to $(1-r^2)^2$ inside the unit sphere. Clipping the chord at the next hit keeps a foreground ball in front of the glow. Reflection and transmission rays sample the same moving volumes.

The shader estimates coloured spill on nearby surfaces and checks the partition at the door. Individual balls do not cast shadows from each moving light. Clear balls in the starting layout use indices 1.33, 1.42, 1.52 and 1.76. Frosted glass blends a diffuse response with transmission. Jade approximates scattering from chord length and lighting at both ends.

## Choosing a stopping point

The camera follows up to 64 mirror bounces. In version 1.0.0 secondary rays from balls and the polished court floor followed at most two. Each mirror absorbs a fraction of the light. At the limit the shader estimates the remaining illumination from the sky. A ray hitting an ordinary surface can finish earlier. The limit controls the longest path, while the view determines how many pixels pay for it.

# The cost of another reflection

{{arena}}

At six bounces the empty room takes 1.37 ms. Adding 24 balls costs another 1.56 ms. Going from 24 to 96 adds 5.83 ms. At 64 bounces the empty room alone costs more than twice the entire 24-ball scene at six.

These differences include paths that end sooner when they hit a ball. The baseline keeps the lights, mirror geometry and shader. Each number covers CPU encoding, submission and GPU completion for one native offscreen draw. It excludes simulation, display and readback. The arena runs its own analytic tracer. This table cannot tell us the cost of a lookup in the static solver.

We held a 1536 × 1536 view fixed on an Apple M4 Max with Metal. We rotated the order of the settings, discarded two warmups per setting per run and pooled nine draws from each of two runs. Each cell is the median of 18 draws in milliseconds.

[[game slider | The opening kick and the settings panel. The sliders change the ball count and the camera ray limit independently.]]

## Choosing what to reuse

A diffuse wall can forget the viewing direction. A mirror can rule out objects beyond a bundle’s reach. An isotropic collision can forget the incoming path. Each shortcut starts by asking what the next answer can afford to forget.

# Where the bake gets faster

After version 1.0.0 we revisited two questions about geometry. Where can the studio place a light probe? How far can a ray in the game travel before it reaches a surface? The first question comes up when the studio bakes lighting. The second lets us prepare one shape for the game before it ships.

## One test for a stretch of empty cells

Imagine a line through a doughnut. It enters the dough, crosses the hole, enters the dough again and emerges on the other side. If we know where the surface might be, how often do we need to ask whether we are inside?

The studio already marks every grid cell that a triangle might touch. In the gaps between marks, a line joining adjacent cell centres cannot cross the shell. We test the first centre in each gap along $x$ and copy the result until the next mark or the end of the row. We start afresh after every mark. A grazing contact can split a gap without changing sides, so simply flipping the answer at each mark would fail.

At each tested centre we trace in one fixed direction and compare the nearest entering and exiting faces. On a closed, outward-facing mesh an exit comes first if we are inside. For $F$ unmarked cells in $R$ runs the number of nearest-face queries falls from $2F$ to $2R$. We still visit every cell.

On the procedural shells, including the torus, both methods agreed on all 262,144 entries of the $64^3$ grid. We alternated their order over nine trials on an Apple M4 Max. Median CPU classification time fell from **4.606 ms to 0.419 ms**, about elevenfold. That saves 4.19 ms during setup. The subsequent scattering walks and the number of samples per probe stay the same.

## From a scan to a distance field

The arena uses a different representation. The Stanford Bunny file lists 35,947 vertices. Its 69,451 triangles reference 34,834 of them. We close five boundary loops with fans of triangles, bringing the total to 69,674. This is a different input from the repaired mesh in the moving camera experiment.

The old converter sampled 21 points per triangle and used a spatial index to find nearby tangent planes. The new converter tracks surface crossings along each row to determine the sign. Within 2.5 voxels of the surface it measures distance directly to triangles. Farther out, three passes propagate squared distances along the grid axes. We smooth the result and store one byte per voxel.

With dependencies cached and the Rust binary built, median time from process launch to exit fell from **1.73 s to 32.9 ms** over five runs each. This includes loading the scan and writing the field. The two fields disagree on the sign of 930 of 2,097,152 samples. Within one voxel of the old surface the mean absolute change was 0.016 voxel and the largest was 0.75. A small shift can move a highlight or bend a refracted ray.

# Seven rabbits, one shape

How many rabbits do you see? In this experiment four jade statues and three glass ones share a single $128^3$ distance field, just 2 MiB. Each reflected view sends rays back through the same scene. The mirrors add work without adding a single vertex.

[[jade-gallery glass-rabbit | Two views of the gallery at 768 × 768. The floor repeats the jade statue. The glass bends the luminous frames behind it. Stanford Bunny courtesy of the Stanford University Computer Graphics Laboratory.]]

## Which rays can reach a statue?

Each frame we find the largest $z$ coordinate reached by any ball, including its radius. A segment entirely beyond that plane skips every ball. We clip the ray at the nearest wall or ball and test it against seven spheres enclosing the statues. Only statues whose spheres overlap the segment need distance samples. Neighbouring pixels can march towards different statues together.

Holding the field fixed, three saved views matched byte for byte before and after this change.

## What do extra reflections cost?

Press **J** or tap **Rabbits**. Use **B** or **Secondary** to allow two, four or six mirror bounces after a reflection or transmission at an object or the court floor. The camera limit caps this choice. The next solid receives simplified shading. Inside a glass rabbit the shader separately follows up to three segments, allowing two internal reflections before the last exit attempt.

{{rabbits}}

With 96 balls and six camera bounces, we rotated through three views at 1536 × 1536 on an M4 Max with Metal. Each median covers 18 draws over two runs, after two warmups per setting and view in each run. We timed CPU encoding through GPU completion, excluding simulation, display and readback.

Raising the secondary limit from two to six cost 0.14 ms on the court and 6.75 ms facing jade.

# Six lookups for a segment

A ball rolls through the doorway. The next frame has to put it in the right place in every mirror. Can we rule it out for a whole family of rays without saving a single reflection?

## Store the endpoints

Take one axis. A ball covers an interval $[l,h]$ and the ray segment projects to $[a,b]$, with the smaller coordinate first. They can meet only if $l \le b$ and $h \ge a$. That gives us two questions we can answer for all the balls at once.

Divide the axis into 16 bins. In the first table, mark each object's bit in the bin of its lower endpoint. Sweep from left to right, carrying forward every bit seen so far. Do the same for upper endpoints in reverse. Read the first table at $b$ and the second at $a$. Intersect those masks and repeat for the other two axes.

We store six rows of 16 masks, each 256 bits wide in the arena. That is **3,072 bytes** for 256 slots. The CPU rebuilds the rows from the current bounds for each draw. The shader reads six masks per block of 128 objects and tests surviving IDs in their original order.

An endpoint can share a bin with a near miss. A diagonal can pass beside an object while overlapping it on all three axes. Both cases cost an extra intersection test. We pad the bounds outwards, retain touching intervals and clamp coordinates beyond the grid to the end bins. The final shape test decides the hit.

## The same rule on two renderers

{{segments}}

The camera faces the mirrors at 1536 × 1536 with two secondary bounces. We ran the same native Metal test on the M4 Max before and after adding the masks, with two warmups and nine timed draws per setting at each revision. At six camera bounces the median fell from 9.995 to 5.167 ms. All 13 saved arena views matched byte for byte. Those checks cover selected poses, and the two timing runs took place separately.

The CPU gallery gives the same builder the bounds of spheres and tilted panels. For a panel we take the absolute rotation matrix times its local half extents. Reflected segments end at the next wall. At 256 × 256 and 16 samples per pixel, one render took 59.50 ms with a full scan and 19.79 ms with masks. Both use the same paths. The indexed render also uses the existing camera tile masks, so the difference includes both shortcuts. All three gallery regression poses matched the full scan exactly.

# A pattern on the surface

Follow one blue flower from the rabbit’s cheek into the mirror. It should stay put as you walk. How much does it cost to keep it there?

We generate a 256 × 256 tile once. Its nine levels of detail occupy 87,381 bytes. At each painted hit the shader projects the tile along three axes in the statue’s own coordinates. It weights each sample by the eighth power of the corresponding normal component. Longer paths see a coarser level, which keeps the pattern legible in reflections.

[[painted roman | The Stanford Bunny with cobalt decoration and Marcus Aurelius in jade. Scans courtesy of the Stanford University Computer Graphics Laboratory and Musée Saint-Raymond / IMA Solutions (CC0 for the Roman scan).]]

Press **J** to visit the gallery. **V** cycles through the rabbit, [Marcus Aurelius](https://commons.wikimedia.org/wiki/File:MSR-Marc_Aur%C3%A8le-Ra61b.stl) and Selene, a procedural bust. **T** changes the finish. The Roman scan has 489,920 triangles. Each shape occupies 2 MiB in the game. Neither the mirrors nor the new finish require another copy.

{{finish}}

We held the camera fixed at 1536 × 1536 with 96 balls and six camera bounces on the M4 Max. We alternated which finish went first, discarded three warmup pairs per setting and pooled 18 pairs from each of two runs. Each column gives the median of 36 complete offscreen draws. Painting Marcus changed the median by $-0.062$ ms at two secondary bounces and +0.102 ms at six. With differences this small, run-to-run variation matters.

# When light turns sideways

Put a lamp behind one ear of a rabbit. Can it light the other ear? A calculation confined to one line through the head has no way to move light sideways.

We tried that simpler calculation first. Each layer transmits light and reflects some back. If the two facing surfaces reflect fractions $a$ and $b$, each round trip multiplies the remaining light by $ab$. Summing the series gives $1/(1-ab)$ when $ab<1$. We can join adjacent layers, then join the results until a single response describes the whole line. Moving a light along that line is cheap. Moving the camera changes the line.

## A response at each voxel

Now let light travel along the axes, face diagonals and body diagonals of a cube. That gives 26 directions. We sample three coordinates of position and two of direction. At each occupied voxel we average the incoming light with angular weights, multiply by the scattering albedo and send the result out in every direction on the next sweep. Empty stretches transmit the light unchanged.

[[roman-orbit-streams | Marcus Aurelius in a scattering medium. First the camera turns, then the light turns. The captions time the CPU camera pass only. Scan by Musée Saint-Raymond and IMA Solutions (CC0).]]

For a fixed material, doubling the incident light doubles the scattered field. We can solve once for each incident direction and add the responses with new weights. Each of the bust’s 105,288 occupied voxels stores 26 RGB responses. The whole set occupies 31.3 MiB.

On the M4 Max, baking those responses took 364 ms. Changing the light took **0.307 ms** against **12.799 ms** for a fresh six-order solve. These are CPU medians over five skies. Drawing the lit volume at 384 × 384 took another 1.00 ms across five camera angles. The largest absolute channel difference between the two fields was below 0.000001. Both methods use the same angular approximation.

# A rabbit you can walk through

Walk towards the white rabbit to the right of the goal. The markings on the wall fade. Keep walking and they come back. Light scattered towards your eye replaces the light lost along the path through the cloud.

[[cloud-gpu-strip | A cloud shaped from the Stanford Bunny. First the eye moves, then the sky changes. Each panel is a separate 640 × 640 offscreen draw on Metal.]]

We perturbed the rabbit’s distance field with four scales of noise. The resulting cloud fills 502,408 voxels. We kept all 26 directions and eight scattering orders. How many responses do we need to store if the sky only changes between daylight and evening?

Three suffice here. We chose a sky gradient and two broad sun patterns. The cloud scatters every colour equally, so a single solve can carry one pattern in each colour channel. The renderer assigns colours later. Since the opacity stays fixed, it can even wait until the end of a camera ray before mixing the three contributions.

On the M4 Max the CPU bake took 91 ms. Packing and uploading the 16 MiB texture took 12 ms. With the eye and sky changing together, 32 draws took a median **0.447 ms** each, including the uniform update, submission and wait. We excluded readback and display. Across eight checked angles, the largest linear RGB root mean square error against the CPU camera rounded to 0.000081. The GPU uses half-precision texels and hardware filtering.

Changing the camera leaves the three responses intact. Changing the density, the scattering properties or the set of sky patterns calls for a new solve. A material that scatters red and blue differently would also need separate colour responses for each pattern.

# Five clouds in the arena

Walk through the rabbit on the court and look back. The cloud stays put, but the distance you see through it changes with every step. Press **J** to reach the other four. In a mirror, a single line of sight can cross the same cloud several times.

[[cloud-court cloud-gallery | The court and the far gallery. All five clouds share one texture. Stanford Bunny courtesy of the Stanford University Computer Graphics Laboratory.]]

The arena uses 28% of the experiment’s extinction so that a player inside the cloud can still see the ball. We recomputed the scattering with the same grid, 26 directions and eight orders. Players and balls pass straight through. For moving lights we approximate the glow by splitting it at the mean depth of absorption. The lights do not change the baked scattering.

## How much of the box is empty?

The ears occupy a narrow part of the cube. At load time we divide the volume into four horizontal bands and bound the occupied texels in each, allowing for the reach of trilinear filtering. A ray can skip everything before the first possible contribution and after the last. We keep the original sample positions, fetch four texels together and accumulate them in order. Each volume keeps its own bounds.

We checked the shortcut against a full march in the gallery and in a second scene with two disconnected sheets, each one voxel thick. Both 768 × 768 images matched their controls pixel for pixel. Loading the sheets and drawing the original court again left its image unchanged.

In separate runs on the M4 Max, the median court draw fell from **3.90 to 3.24 ms**. The gallery fell from **21.39 to 14.29 ms** and the view towards glass from **26.11 to 16.30 ms**. These are complete offscreen draws at 1536 × 1536 with 96 balls, plain surfaces, six camera bounces and two secondary bounces. Each median covers nine draws after two warmups, from CPU submission through GPU completion. Browser frame intervals also include presentation and scheduling.

# Reproducing the experiments

The standalone package is **chordlight**. Its built-in scenes require no model downloads. Run these commands from the repository root with Rust and Cargo installed. A comparison strip needs a system TrueType font. Set `CORNELL_FONT` to a font path if automatic discovery fails.

~~~sh
cargo test --locked --release
cargo test --locked --release --features gpu
cargo run --release -- --compare target/chordlight 768 256
cargo run --release -- --bundles target/chordlight 768 256
cargo run --release -- --transfer --shells target/chordlight 768 256
cargo run --release -- --operators target/chordlight 384
cargo run --release -- --streams target/chordlight 384
cargo run --release --features gpu -- --cloud-gpu target/chordlight 640
cargo run --release --features gpu -- --spin --shells --uncapped
~~~

Use version 1.0.0 for the original mirror table. At `6be6aa5` use `shared_interior` for classification and `gallery_cost` for the rabbits. Compare `mirror_cost` at `00092a3` and `cdce50f` for the masks. Use `texture_cost` at `7e37a65` for finishes. Run `viewer_frames` in this revision for cloud images. Run separately.

~~~sh
cargo test --release --features gpu mirror_cost -- --ignored --nocapture
~~~

## In the browser

Select **Play arena** on the web edition. Try a kick before moving. Back through the cyan door and slide from six bounces to 64. Drag to aim and tap to kick. WebAssembly runs the Rust game and WebGPU draws it. The live counter measures browser frame intervals, including display pacing. The saved views work without WebGPU.

## At the keyboard

In the viewer, use Left and Right to select a mesh. Space pauses the orbit. Tab cycles the GPU preview, CPU transfer and scalar reference. Press **G** to play. Move with WASD, sprint with Shift, aim with the mouse and kick with Space or a click. Back up with **S** to enter the mirror room. **M** toggles mirrored court walls.

In the arena, **Tab** pauses play. Drag the sliders or use Up and Down to select and Left and Right to adjust. **R** replays a layout. **N** shuffles the extra balls and light paths. **G** returns to the viewer.

## Source and scope

The source tree separates scene descriptions, shared sampling, reference paths, CPU methods, GPU passes, benchmarks, the window and the game. The repository README maps experiments to files and gives the optional closed PLY workflow. The gallery ships a derived field and images of the Stanford Bunny from the Stanford University Computer Graphics Laboratory under [separate terms](https://graphics.stanford.edu/data/3Dscanrep/). The source scan is omitted.

The experiments began in Cascade (checkpoint `7d4a29d4`). The empty-room controls and repeat runs were added after extraction into Chordlight. CPU comparisons come from separate runs of the individual experiments. Compare columns within a run. Each uses finite sampling and bounded paths. The static field, turntable and arena answer distinct questions and have different error sources.

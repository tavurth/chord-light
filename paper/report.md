# Abstract

What can two rays share before a renderer has to follow them separately? In a room with diffuse walls, they may share the light arriving at a surface. In a mirror they can share a list of objects that might be visible. Inside a translucent solid they can share an estimate of where light will go after scattering. Each kind of reuse has a different lifetime.

Chordlight implements these choices alongside scalar references in Rust. At 768 × 768 pixels and 256 samples per pixel, a Cornell box requires 150,994,944 camera samples. Grouping rays leaves 2,322,176 first hits unresolved while preserving every sample of the accelerated renderer. The same strategy helps much less on glass, where the workload shifts to reflected and refracted paths.

A separate GPU arena tests the opposite case. Lights and objects move while the camera walks between two rooms. With 24 balls and six mirror bounces, the measured median was 3.59 ms at 1536 × 1536 on an Apple M4 Max. That figure covers offscreen drawing through GPU completion. It excludes simulation and display.

**Keywords** · light transport, ray bundles, participating media, radiance caching, real-time rendering

[[lights mirrors | Two views of the live experiment. The court opens into a room with six mirrored surfaces. Both use analytic sphere intersections.]]

# Where the tree ends

The original idea was to describe empty space from the top down. A large cell could span most of a valley. Subdivide only where an obstacle changes which light paths are possible. If a parent already knows that a light is visible or blocked, every suitable child can inherit that answer. The renderer can then address the answers directly.

The Cornell experiment tests this idea in a room with two rotated blocks, a mirror sphere and one area light. It starts with diffuse receivers spaced roughly 3 cm apart. For each occupied cube, the builder bounds the family of segments from its receivers to each of 64 lamp samples. It accepts a shared decision only when the bounds settle the whole family. Uncertain cases split or use individual visibility rays.

[[base-strip | Cornell box. From left to right, direct light, scalar paths, the diffuse field and a one-sample field render. Compare the ceiling and the shadow under the short block.]]

## A lookup still needs a surface

The builder publishes a face directory and discards the tree. Each receiver has 256 directional links for up to six hits. A query interpolates four nearby values, excluding buried samples. Mirror views still trace their reflected rays. Interpolation and filtering soften some contact detail.

In the initial pose, direct visibility took **1.58 ms** with inheritance and **2.79 ms** with individual segments. The masks matched. The complete field took **39.88 ms** to build for 25,757 receivers. Reading 65,536 *known* diffuse hits on one CPU thread took **0.450 ms**, including address calculation, interpolation and RGB writes.

Generating a camera image adds visibility and sampling. At 256 samples per pixel the field took 265.44 ms against 3,384.94 ms for scalar paths, with linear RGB root mean square error (RMSE) of 0.01337. Moving the lamp cost 9.72 ms to update. Moving the block required a 34.23 ms rebuild. These are room measurements. Extending the hierarchy to a planet and its atmosphere remains open.

# A volume of rays

A ray needs three coordinates for its origin and two for its direction. The mirror gallery encodes direction as a face of a cube plus two slopes. The resulting five coordinates address a mask of possible hits. For 24 spheres and six tilted panels the mask fits in 32 bits. Each ray still tests surviving objects and chooses the closest hit.

The camera groups samples into 8 × 8 pixel tiles. A perspective tile spans a cone from one eye. An orthographic tile spans parallel directions from an area. When the builder cannot prove one answer for a tile, it splits the tile into four, down to a single pixel if necessary. A flat mirror can preserve a bundle. Curvature and roughness usually break it apart.

[[gallery-bundles-strip | Gallery. The last panel shows the first decision. Teal marks a plane, blue a sphere, grey a constant result and orange an unresolved search.]]

## What the bundles saved

{{bundles}}

Each row covers 150,994,944 primary samples. Times are CPU milliseconds for one render per method, excluding field or index setup. The control uses the diffuse field or an index for secondary rays. The bundled column includes tile construction. All three bundled images matched their respective controls exactly in linear RGB. The Cornell control itself approximates indirect light.

In the gallery the bundled tracer still processed 420 million secondary segments. In glass it processed 925 million. Eliminating most first-hit searches has a modest effect when later intersections dominate. The first useful measurement is the work remaining after a shared decision.

# Glass and closed solids

The optical bench repeats the same chart behind nine equal spheres. Only the refractive index changes, from 1.00 to 2.42. At the upper left, light passes between two media with the same index. The interface disappears. Further along the chart, increasing the index bends the pattern and strengthens the reflected image.

[[glass-indices | The nine-index bench uses an orthographic camera. The chart, sphere radius and viewing distance stay fixed.]]

The sphere tracer uses Snell refraction and unpolarised Fresnel power. It follows both branches, including internal reflections. Inside a sphere the next boundary lies one chord away. The six-segment limit truncates longer paths. The model omits dispersion and caustics on diffuse receivers.

## From spheres to triangles

On a planar triangle, parallel rays in a beam project to a parallelogram. Bounds on barycentric coordinates and distance can prove that the whole footprint hits that triangle first. An unresolved beam keeps a short candidate list or falls back to a general search.

The mesh tracer samples one Fresnel branch per hit. A closed, outward-wound mesh makes entry and exit meaningful. A hole can leave a path inside forever. Pairing opposite edges catches open boundaries, although it cannot rule out self-intersections. Facet normals stay flat, so a sharp highlight can be a property of the mesh.

# After a scattering event

A collision inside a translucent object picks a fresh direction. The original camera cone no longer bounds the path. Two independent structures help here. One describes where a surface can occur. The other estimates how much radiance remains after a collision.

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

The camera follows up to 64 mirror bounces. Secondary rays from balls and the polished court floor follow at most two. Each mirror absorbs a fraction of the light. At the limit the shader estimates the remaining illumination from the sky. A ray hitting an ordinary surface can finish earlier. The limit controls the longest path, while the view determines how many pixels pay for it.

# The cost of another reflection

{{arena}}

The measurements use the same mirror-room camera at 1536 × 1536 on an Apple M4 Max with Metal. For each setting, two warmup draws precede nine timed draws. The table gives the median wall time from CPU encoding to GPU completion with the simulation held still. The numbers exclude presentation, input, physics, image readback and PNG encoding.

At 48 Hz one refresh takes 20.83 ms. In this pose the 96-ball case took 18.69 ms at 24 bounces and 23.38 ms at 64. The first leaves little room for other work and the second exceeds a refresh period. A faster offscreen draw does not increase the panel's refresh rate. The viewer can request uncapped presentation, subject to platform support.

[[game slider | The opening kick and the settings panel. The sliders change the ball count and the camera ray limit independently.]]

## Choosing what to reuse

Start with the quantity that stays fixed. For a lighting edit in a fixed view, cache circuit responses. For camera motion around a static medium, cache the continuation in object space. For a moving mirror room, trace the changing segments directly. A useful next experiment would hold the camera path fixed and measure error over time as a moving emitter invalidates parts of the field.

# Reproducing the experiments

The standalone package is **chordlight**. Its built-in scenes require no model downloads. Run these commands from the repository root with Rust and Cargo installed. A comparison strip needs a system TrueType font. Set `CORNELL_FONT` to a font path if automatic discovery fails.

~~~sh
cargo test --locked --release
cargo test --locked --release --features gpu
cargo run --release -- --compare target/chordlight 768 256
cargo run --release -- --bundles target/chordlight 768 256
cargo run --release -- --transfer --shells target/chordlight 768 256
cargo run --release --features gpu -- --spin --shells --uncapped
~~~

For the fixed-pose timing, run the following test on its own. To save the offscreen views, substitute `viewer_frames` for `mirror_cost`.

~~~sh
cargo test --release --features gpu mirror_cost -- --ignored --nocapture
~~~

## At the keyboard

In the viewer, use Left and Right to select a mesh. Space pauses the orbit. Tab cycles the GPU preview, CPU transfer and scalar reference. Press **G** to play. Move with WASD, sprint with Shift, aim with the mouse and kick with Space or a click. Back up with **S** to enter the mirror room. **M** toggles mirrored court walls.

In the arena, **Tab** pauses play. Drag the sliders or use Up and Down to select and Left and Right to adjust. **R** replays a layout. **N** shuffles the extra balls and light paths. **G** returns to the viewer.

## Source and scope

The source tree separates scene descriptions, shared sampling, reference paths, CPU methods, GPU passes, benchmarks, the window and the game. The repository README maps experiments to files and gives the optional closed PLY workflow. The Stanford Bunny is credited to the Stanford University Computer Graphics Laboratory. The scan and its renders are excluded from this distribution.

This report records the experiments developed in Cascade through commit `7d4a29d4`. CPU comparisons come from separate runs of the individual experiments. Compare columns within a run. Each uses finite sampling and bounded paths. The static field, turntable and arena answer distinct questions and have different error sources.

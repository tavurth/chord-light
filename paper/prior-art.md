# Chordlight prior-art audit

Reviewed 14 December 2026. This is a targeted literature review of the algorithms in the revised study. It assesses attribution and the scope of the evidence. It cannot certify priority. The [bibliography](report.md#references) links the sources, including a technical blog for the analytic glow.

## Search and comparison method

Starting with the six suggested works, search by the operation each implementation performs. Include alternate terminology from graphics, radiative transfer and indexing. Examples include “ray space factorization”, “range encoded bitmap”, “anisotropic Chebyshev distance maps”, “cubic source function optical depth” and “radiance caching for participating media”. Compare the inputs, stored quantities, query, invalidation conditions and measured output. Treat a shared principle as a reason to cite the source. Claim an identical algorithm only where the construction matches. This review did not enumerate all publications, patents or unpublished implementations.

## Claim decisions

| Implementation and appendix | Established work | What the evidence supports here |
| --- | --- | --- |
| [Receiver visibility](../src/cpu/shadow.rs) and [diffuse links](../src/cpu/transport.rs), A | Haines and Wallace, Goral et al., Ward et al. | A receiver cube can inherit a lamp bit. The solver keeps sampled directional links and a face directory. The reported equality applies to the direct masks. Interpolated indirect light remains approximate. |
| [Dense](../src/cpu/angular.rs) and [projected](../src/cpu/bundles/projected.rs) candidates, B–C | Arvo and Kirk, Levoy and Hanrahan, Leyvand et al. | Two projections retain starting depth. True hits must survive both, while false positives can survive at incompatible depths. The two-plane light field is explanatory. The 768 MiB number is a calculation at 32 bins, not an allocation in the eight-bin control. |
| [Tile decisions](../src/cpu/bundles/mod.rs), [triangle beams](../src/scene/mesh.rs) and [glass](../src/cpu/bundles/glass.rs), C–D | Heckbert and Hanrahan, Whitted, Wald et al., Meister et al. | The paired test isolates grouping under common scheduling. The gallery changes the index too. A comparison against a tuned BVH remains unmeasured. |
| [Grid](../src/cpu/shells/grid.rs) and [continuations](../src/cpu/shells/radiance.rs), E | Akenine-Möller, Deakin and Knackstedt, Novák et al., Greger et al., Jarosz et al. | The eight directional bounds skip surface tests only. Interface budgets distinguish cached continuations. Neither empty-space skipping nor volumetric caching is a new principle. |
| [Chord integration](../src/cpu/shells/transfer.rs) and [reuse](../src/cpu/shells/transfer/cache.rs), F | Parker et al., Weiss and Westermann, de la Cruz Rodríguez and Piskunov, Max, Engel et al. | Restriction gives a cubic. Constant extinction makes optical depth linear in distance. Integrate its four coefficients against exponential moments. Thin-cell series, probe interpolation and approximate chord matching limit accuracy. The cache retains prefixes at gaps and draws new random events. |
| [Circuit responses](../src/cpu/relight.rs) and [preview](../src/gpu/preview.wgsl), G | Debevec et al., Krüger and Westermann | Only the image responses require a fixed view. A front/back chord can omit other layers and refracted paths. |
| [Reflections](../src/game/mirrors.wgsl) and [glow](../src/game/lights.wgsl), H–I | Whitted, matejlou’s quartic fog example | Evaluate a known radial polynomial between clipped endpoints. The arena measures bounded recursion with approximate shading. |
| [Interior runs](../src/cpu/shells/radiance.rs) and [distance bake](../examples/bake_bunny.rs), J | Nooruddin and Turk, Felzenszwalb and Huttenlocher | Reclassify after every surface mark. The converter uses crossing parity separately. The converter comparison changes both algorithm and language, and the fields differ. |
| [Statue traversal and texture](../src/game/gallery.wgsl), K and M | Hart, Geiss | Shared approximate distance fields and triplanar mapping. Selected matching frames do not prove a geometric error bound. |
| [Segment masks](../src/shared/segments.rs), L | Chan and Ioannidis | A cumulative bitmap implements each endpoint inequality. Six lookups reject candidates conservatively. The GPU revision comparison measures a complete draw. The CPU comparison also includes tile masks. |
| [Layer composition](../src/cpu/operators.rs) and [directional sweeps](../src/cpu/streams.rs), N | Prahl, Fiveland, Lebedev, Sloan et al., Wang et al. | Axis, edge and corner weights are 1/21, 4/105 and 9/280 per direction. Recombination tests linearity in this discretisation. Müller et al. and Xing et al. provide context for different cache strategies. |
| [Cloud integration](../src/game/clouds.wgsl), O–P | Max, Sloan et al., Deakin and Knackstedt | Neutral scattering permits three sky responses in RGB. Four occupied bands bound a fixed sample sequence. Thin sheets test disjoint occupancy. |

## Closest comparisons for the chord cache

- [Ribardière, Carré and Bouatouch (2011)](https://doi.org/10.1007/s00371-011-0573-z), Algorithm 1 and §5, locate segments outside existing records’ influence to guide placement of new records. Chordlight keeps the field fixed. It stores the contribution and transmission up to each gap, so a later ray can sample a different collision without reintegrating the covered cells.
- [Stadlbauer et al. (2025)](https://doi.org/10.1111/cgf.70051), §4.4, evaluate spherical harmonics for each viewer and interpolate probe values during ray marching. Chordlight integrates the cubic produced by a trilinear source along a ray under constant cell extinction. The cached source is an isotropic continuation estimate.
- [Bauer et al. (2026)](https://doi.org/10.1109/TVCG.2025.3634634) separate radiance by path length. The [GSCache implementation](https://github.com/DBauer15/gscache/blob/71c34aa912ccb351ea1c34d1a3ee934a19aa61c2/gscache/gscache_device.h#L60-L94) queries a pixel and scattering index. Chordlight uses the remaining surface crossing budget at each probe. Multiple scattering events can occur between two surface crossings. The [2025 preprint](https://arxiv.org/abs/2507.19718) precedes the 2026 journal issue.

The [repeated-chord test](../src/cpu/shells/transfer/tests.rs) compares cached and uncached outcomes over 512 seeds for an identical chord. It does not bound the error from reusing a nearby chord. None of the three comparisons establishes priority for the combined method.

## Limits on novelty and inference

The most specific combinations are the two depth-sharing masks, the budget-indexed field with cached gap prefixes and the CPU/GPU layout for endpoint masks. Priority remains unresolved for each. The paper claims implementation and comparative measurements. It does not establish a new transport equation, a new class of ray acceleration or superiority over current renderers.

The [measurement record](README.md#measurement-record) distinguishes original runs, verification and the controlled follow-up. The strongest finding is the difference between the work eliminated in the identifier diagnostic and the work remaining in a complete image. A statistically reliable speedup for arbitrary glass scenes would require broader sampling.

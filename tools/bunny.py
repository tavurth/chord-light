"""Original sampled-plane comparison. The shipped field uses examples/bake_bunny.rs."""
from hashlib import sha256
from pathlib import Path
import sys

import numpy as np
from scipy import ndimage
from scipy.spatial import cKDTree

source = Path(sys.argv[1])
if sha256(source.read_bytes()).hexdigest() != "b1acc63bece78444aa2e15bdcc72371a201279b98c6f5d4b74c993d02f0566fe":
    sys.exit("Expected Stanford's original bun_zipper.ply")
with source.open() as f:
    for _ in range(12):
        next(f)
    vertices = np.loadtxt(f, max_rows=35947, usecols=(0, 1, 2))
    faces = np.loadtxt(f, dtype=int)[:, 1:]
# Coordinate origin at the centre of the volume. Leave a border for gradients.
size = 128
v = (vertices - vertices.min(0)) * (118 / np.ptp(vertices[:, 1]))
v += (size - 1 - v.max(0)) / 2
# Cap each boundary loop with a fan, opposing the existing edge winding.
edges = set(zip(faces.flat, np.roll(faces, -1, axis=1).flat))
border = dict(edges - {(j, i) for i, j in edges})
while border:
    ring = [min(border)]
    while (other := border.pop(ring[-1])) != ring[0]:
        ring.append(other)
    cap = [[j, i, len(v)] for i, j in zip(ring, ring[1:] + ring[:1])]
    v = np.vstack((v, v[ring].mean(0)))
    faces = np.vstack((faces, cap))
a, b, c = v[faces].transpose(1, 0, 2)
normals = np.cross(b - a, c - a)
normals /= np.maximum(np.linalg.norm(normals, axis=1, keepdims=True), 1e-12)

# Sample each triangle densely, then query the closest tangent plane near
# the surface. The coarse transform avoids a tree query in empty space.
samples = []
for i in range(6):
    for j in range(6 - i):
        samples.append(a + (b - a) * (i / 5) + (c - a) * (j / 5))
points = np.vstack(samples)
shell = np.zeros((size,) * 3, dtype=bool)
shell[tuple(points.round().astype(int).T)] = True
near = np.array(np.where(ndimage.distance_transform_edt(~shell) < 3)).T
distance, index = cKDTree(points).query(near, workers=4)
projection = ((near - points[index]) * normals[index % len(a)]).sum(1)
# Propagate signs into the solid, close scan holes, then re-distance the
# resulting volume. Keep subvoxel offsets on measured surfaces.
band = np.zeros(shell.shape)
band[tuple(near.T)] = projection
nearest = ndimage.distance_transform_edt(band == 0, return_distances=False, return_indices=True)
inside = band[tuple(nearest)] < 0
# Discard isolated sign errors at folds and constrain to the scan bounds.
inside = ndimage.median_filter(inside, 3)
for axis, coords in enumerate(np.ogrid[:size, :size, :size]):
    inside &= (coords >= v[:, axis].min()) & (coords <= v[:, axis].max())
labels, _ = ndimage.label(inside)
inside = ndimage.binary_fill_holes(labels == np.bincount(labels.flat)[1:].argmax() + 1)
field = ndimage.distance_transform_edt(~inside) - ndimage.distance_transform_edt(inside)
field -= 0.5 * np.sign(field)
valid = (distance < 2) & (inside[tuple(near.T)] == (projection < 0))
field[tuple(near[valid].T)] = projection[valid]
field = ndimage.gaussian_filter(field, 0.62)
# R8Unorm, eight levels per voxel, X fastest for WebGPU.
out = Path(__file__).resolve().parents[1] / "target/chordlight/stanford-bunny-python.sdf"
out.parent.mkdir(exist_ok=True)
np.clip(np.rint(127.5 + 8 * field), 0, 255).astype(np.uint8).T.tofile(out)

"""Bake the Musée Saint-Raymond Marcus Aurelius scan into Chordlight's R8 format.

From the repository root:
    curl -fL https://upload.wikimedia.org/wikipedia/commons/d/d1/MSR-Marc_Aur%C3%A8le-Ra61b.stl -o /tmp/marcus.stl
    uv run --no-project --with numpy==2.5.4 --with scipy==1.18.1 tools/roman.py /tmp/marcus.stl
See docs/models/roman-LICENSE.txt for provenance.
"""
from hashlib import sha256
from pathlib import Path
import sys

import numpy as np
from scipy import ndimage
from scipy.spatial import cKDTree

source = Path(sys.argv[1])
if sha256(source.read_bytes()).hexdigest() != "24866b3104c26098fae4e41aa94a83e10b5b4ae8d58d7bdb4c004985f3ef7660":
    sys.exit("Expected MSR-Marc Aurèle-Ra61b.stl from Wikimedia Commons")

# Binary STL has an 80-byte header and a 4-byte triangle count.
record = np.dtype([("normal", "<f4", 3), ("vertices", "<f4", (3, 3)), ("attr", "<u2")])
faces = np.fromfile(source, dtype=record, offset=84)["vertices"].astype(float)
vertices = faces.reshape(-1, 3)
vertices -= (vertices.min(0) + vertices.max(0)) * 0.5
vertices *= 0.90 * 128 / np.ptp(vertices[:, 1])
vertices *= [-1, 1, -1]  # Rotate about Y to look toward -Z.
vertices += 63.5

# Triangle centres are densely spaced (median edge length 0.39 texels).
# Use a local tangent plane to keep fractional surface positions in the narrow band.
a, b, c = faces.transpose(1, 0, 2)
normals = np.cross(b - a, c - a)
normals /= np.maximum(np.linalg.norm(normals, axis=1, keepdims=True), 1e-12)
points = faces.mean(1)
shell = np.zeros((128,) * 3, dtype=bool)
shell[tuple(np.rint(points).astype(int).T)] = True
inside = ndimage.binary_fill_holes(shell)
near = np.argwhere(ndimage.distance_transform_edt(~shell) <= 2)
distance, index = cKDTree(points).query(near, workers=4)
projection = ((near - points[index]) * normals[index]).sum(1)
inside[tuple(near.T)] = projection < 0
inside = ndimage.binary_fill_holes(inside)
# A broken surface would leave an empty core after the flood fill.
volume = (np.cross(b - a, c - a) * a).sum() / 6
if abs(inside.sum() / volume - 1) > 0.03:
    sys.exit(f"Voxel volume {inside.sum()} does not match mesh volume {volume}")

field = ndimage.distance_transform_edt(~inside) - ndimage.distance_transform_edt(inside)
field -= 0.5 * np.sign(field)
valid = (distance < 1.8) & (inside[tuple(near.T)] == (projection < 0))
field[tuple(near[valid].T)] = projection[valid]
field = ndimage.gaussian_filter(field, 0.48)
out = Path(__file__).resolve().parents[1] / "docs/models/roman.sdf"
# Eight quantisation steps per voxel. Store X fastest, then Y, then Z.
np.clip(np.rint(127.5 + 8 * field), 0, 255).astype(np.uint8).T.tofile(out)

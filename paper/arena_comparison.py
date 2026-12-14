"""Run the four arena pipelines together or convert an existing run to CSV."""
import argparse
import ast
from collections import defaultdict
import csv
from pathlib import Path
import shutil
from statistics import median
import subprocess
from tempfile import TemporaryDirectory

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent
SCENES = {(96, "opening"): "96 opening", (96, "kick"): "96 after kick",
          (256, "opening"): "256 opening", (256, "kick"): "256 after kick",
          (96, "gallery"): "96 gallery", (96, "glass"): "96 glass"}


def run():
    """Compile the historical modules alongside this checkout in a temporary crate."""
    def git(*args):
        return subprocess.check_output(["git", *args], cwd=ROOT)

    with TemporaryDirectory() as directory:
        tmp = Path(directory)
        for file in ["Cargo.lock", "Cargo.toml"]:
            shutil.copy(ROOT / file, tmp)
        shutil.copytree(ROOT / "src", tmp / "src")
        shutil.copytree(ROOT / "docs/models", tmp / "docs/models")
        for name, commit in [("old", "944381f"), ("first", "623dbb7")]:
            files = git("ls-tree", "-r", "--name-only", commit, "src/game",
                        "src/shared/segments.rs", "src/shared/segments.wgsl")
            for path in files.decode().splitlines():
                dst = tmp / "src" / name / Path(path).relative_to("src")
                dst.parent.mkdir(parents=True, exist_ok=True)
                data = git("show", f"{commit}:{path}")
                # Keep each revision's segment code and test imports local.
                if dst.name == "frame.rs":
                    data = data.replace(b"use crate::shared::segments;",
                                        b'#[path = "../shared/segments.rs"] mod segments;')
                if dst.name == "mod.rs":
                    data = data.replace(b"#[cfg(test)]\nmod tests;", b"")
                if dst.name == "lights.rs":
                    data = data.replace(b"use crate::game::", f"use crate::{name}::".encode())
                dst.write_bytes(data)
            with (tmp / "src/main.rs").open("a") as f:
                f.write(f'\n#[path="{name}/game/mod.rs"] mod {name};\n')
        with (tmp / "src/game/tests.rs").open("a") as f:
            f.write("\n" + (HERE / "compare_history.rs").read_text())
        return subprocess.check_output(
            ["cargo", "test", "--locked", "--release", "--features", "gpu", "compare_history",
             "--", "--nocapture"], cwd=tmp, text=True)


def write(log, out):
    samples = defaultdict(list)
    for line in log.splitlines():
        if line.startswith("PAIR "):
            _, count, pose, times = line.split(" ", 3)
            values = ast.literal_eval(times)
            assert len(values) == 4 and all(v > 0 for v in values)
            samples[int(count), pose].append(values)
    if samples.keys() != SCENES.keys() or any(len(v) != 32 for v in samples.values()):
        raise ValueError("Expected 32 complete rounds per scene")
    out.mkdir(parents=True, exist_ok=True)
    with (out / "shadows.csv").open("w", newline="") as table, (out / "shadows-samples.csv").open("w", newline="") as data:
        summary = csv.writer(table, lineterminator="\n")
        raw = csv.writer(data, lineterminator="\n")
        summary.writerow(["View", "Original", "First shadows", "Current on", "Current off"])
        raw.writerow(["balls", "pose", "round", "original_ms", "first_shadows_ms", "current_on_ms", "current_off_ms"])
        for key, label in SCENES.items():
            rows = samples[key]
            for i, row in enumerate(rows, 1):
                raw.writerow([*key, i, *row])
            summary.writerow([label, *(f"{median(col):.3f}" for col in zip(*rows))])
            for i, baseline in [(0, "original"), (1, "first shadows"), (3, "current off")]:
                reduction = median(100 * (1 - row[2] / row[i]) for row in rows)
                wins = sum(row[2] < row[i] for row in rows)
                print(f"{label} vs {baseline}, {reduction:.1f}% saved, {wins}/32 faster")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--log", type=Path, help="Use a saved compare_history log instead of running Metal")
    parser.add_argument("--out", type=Path, default=ROOT / "target/arena-comparison")
    args = parser.parse_args()
    write(args.log.read_text() if args.log else run(), args.out)

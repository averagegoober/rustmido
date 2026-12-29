"""Fresh process per trial, reporting wall time and process high-water RSS."""
import gc
import importlib
import json
from pathlib import Path
import statistics
import subprocess
import sys
import tempfile
import time


def fixture(n):
    body = bytes.fromhex("00903c4018803c00") * n + bytes.fromhex("00ff2f00")
    return bytes.fromhex("4d546864000000060000000101e04d54726b") + len(body).to_bytes(4, "big") + body


def trial(engine, case, folder):
    if sys.platform == "win32":
        import psutil
    lib = importlib.import_module(engine)
    paths = sorted(Path(folder).glob("*.mid"))
    p = paths[0] if case.startswith("small") else paths[-1]
    if case == "objects":
        f = lib.MidiFile(p)
    gc.collect()
    start = time.perf_counter_ns()
    if case == "batch":
        if engine == "rustmido":
            result = lib.process_files(paths[:-1])
        else:
            result = []
            for path in paths[:-1]:
                t = lib.MidiFile(path).tracks[0]
                notes = [m for m in t if m.type == "note_on" and m.velocity]
                result.append(dict(count=len(notes), lowest=min(m.note for m in notes),
                                   highest=max(m.note for m in notes),
                                   mean_velocity=sum(m.velocity for m in notes)/len(notes)))
    elif case == "objects":
        result = list(f.tracks[0])
    else:
        f = lib.MidiFile(p)
        result = list(f.tracks[0]) if case.endswith("+list") else f
    ms = (time.perf_counter_ns()-start)/1e6
    if sys.platform == "win32":

        peak = psutil.Process().memory_info().peak_wset / 2**20
    else:
        import resource
        peak = resource.getrusage(resource.RUSAGE_SELF).ru_maxrss / (2**20 if sys.platform=="darwin" else 1024)
    print(json.dumps([ms, peak]))


if __name__ == "__main__":
    if len(sys.argv) > 1:
        trial(*sys.argv[1:])
    else:
        with tempfile.TemporaryDirectory() as folder:
            for i in range(128):
                (Path(folder) / f"{i:03}.mid").write_bytes(fixture(128))
            (Path(folder) / "large.mid").write_bytes(fixture(50000))
            for case in ["small", "small+list", "large", "objects", "large+list", "batch"]:
                for engine in ["mido", "rustmido"]:
                    rows = [json.loads(subprocess.check_output(
                        [sys.executable, __file__, engine, case, folder])) for _ in range(5)]
                    print(case, engine, *[round(statistics.median(col), 4) for col in zip(*rows)], flush=True)



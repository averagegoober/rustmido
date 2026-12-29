# Local release measurements

Windows x64, Ryzen 7 7445HS, CPython 3.14.0, mido 1.3.3, Rust 1.100.1,
PyO3 0.27.2, maturin 1.17.3. Run `python bench/run.py` after installing
the release wheel and psutil. Values are medians of five fresh subprocesses
per cell, measured with perf_counter_ns and Windows peak working set.
Times exclude imports, startup and fixture generation. Memory is the
high-water mark for the whole process, including imports and setup.
No disk cache flushing or CPU isolation was performed.

| Workload | mido ms | rustmido ms | mido MiB | rustmido MiB |
|---|---:|---:|---:|---:|
| Small load | 1.387 | 0.399 | 25.47 | 25.57 |
| Small load and list | 1.412 | 0.646 | 25.50 | 25.64 |
| Large load | 428.743 | 2.034 | 43.83 | 27.82 |
| Large list after loading | 0.614 | 129.789 | 44.18 | 46.07 |
| Large load and list | 403.174 | 141.238 | 44.09 | 45.98 |
| 128 files with statistics | 152.395 | 11.663 | 25.48 | 26.54 |

Small and large are generated type 0 files containing 128 and 50,000
pairs of note events respectively, each with a final end marker. The batch
uses 128 distinct small files with the same contents and compares sequential
mido statistics against process_files with default Rayon parallelism.
These results apply to this machine and these synthetic workloads.

Mido builds messages on load. Its list-only timing copies references.
Rustmido defers decoding until access, so the list-only row includes
creating Python messages. Retaining the full list used more peak memory
with rustmido. The combined row measures both steps in a single trial.
Independent medians can differ due to scheduling and cache noise.

## Profile and tuning history

Before tuning, `python bench/profile_load.py` measured 0.841 s under cProfile
for loading and listing 100,001 events from memory. Message.from_bytes
accounted for 0.602 s cumulative. Building validated channel fields directly
and reserving bounded event capacity produced a 0.374 s profiled run.
The first unprofiled load-and-list measurement peaked at 53.16 MiB.
Switching the index cache to 256-entry blocks reduced that median to
45.98 MiB. The median combined time went from 129.78 to 141.24 ms across
these two runs. The table reports the block-cache build. Profiling adds
overhead and its timings are separate from the wall-clock benchmark.


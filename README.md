# rustmido

Read, edit and analyze Standard MIDI Files from Python. Rust handles parsing,
writing and bulk operations. Index a track to get an editable [mido](https://github.com/mido/mido)
message, or process an entire collection without building a Python object per event.

**[Quick start](#quick-start) · [Benchmarks](BENCHMARKS.md) · [How it works](#storage-and-python-boundary) · [Compatibility](#compatibility-limits-and-intentional-differences)**

## When to use it

- **Index a MIDI collection.** Get note counts, pitch ranges and mean velocities
  for many files in parallel with `process_files`.
- **Prepare a dataset.** Transpose pitches, select event types and merge tracks
  while preserving absolute ticks.
- **Inspect a large sequence.** Open a file and access just the tracks and
  messages you need. Types 0, 1 and 2, running status, SysEx and meta events
  are supported.

## Performance

Median wall time over five fresh processes on a Ryzen 7 7445HS, Windows x64,
CPython 3.14 and mido 1.3.3. The fixtures are generated type 0 files.

| Task | mido | rustmido | Speedup |
|---|---:|---:|---:|
| Load 257 events | 1.39 ms | 0.40 ms | 3.5× |
| Load 100,001 events | 428.74 ms | 2.03 ms | 210.8× |
| Load and list all 100,001 messages | 403.17 ms | 141.24 ms | 2.9× |
| Summarize 128 small files | 152.39 ms | 11.66 ms | 13.1× |

**Why the gap?** Mido creates every Python message during loading. Rustmido
first records compact events in Rust and defers Python allocation until access.
A batch scan also distributes files across Rayon workers while the GIL is
released. The batch comparison uses sequential mido.

For the large file, lazy loading used **27.82 MiB** peak process memory
versus **43.83 MiB** for mido. Keeping the entire list used **45.98 MiB**
versus **44.09 MiB** because the cache retains both representations.
Use the load-and-list row if your code touches every message.

[Full measurements and methodology](BENCHMARKS.md) · [Benchmark script](bench/run.py)

## Quick start

Use Python 3.10 or newer in a virtual environment with stable Rust, Git and
a native linker. Install directly from this repository.

```sh
python -m pip install "git+https://github.com/averagegoober/rustmido.git"
```

Read a file and inspect a directory of MIDI files.

```python
from pathlib import Path
import rustmido as midi

song = midi.MidiFile("input.mid")
print(song.type, song.ticks_per_beat, len(song.tracks))
print(song.note_statistics())

paths = sorted(Path("collection").glob("*.mid"))
for path, stats in zip(paths, midi.process_files(paths)):
    print(path.name, stats["count"], stats["lowest"], stats["highest"])
```

### Build from a checkout

```sh
git clone https://github.com/averagegoober/rustmido.git
cd rustmido
python -m pip install -U maturin mido pytest psutil
maturin develop --release
cargo test
python -m pytest -q
maturin build --release
```

The release profile uses LTO and one codegen unit. Install a built wheel with
`python -m pip install path/to/wheel.whl`. The Windows GNU build requires MinGW-w64
including gcc and dlltool on PATH. The distributable is in target/wheels after a local build.

### Edit and create MIDI files

```python
import rustmido as midi

file = midi.MidiFile("input.mid")
print(file.note_statistics())
shifted = file.transpose(2)
shifted.save("shifted.mid")
notes = shifted.filter(["note_on", "note_off", "set_tempo"])
merged = midi.merge_tracks(notes.tracks)
print(midi.process_files(["input.mid", "shifted.mid"]))

out = midi.MidiFile(type=0, ticks_per_beat=480)
track = out.add_track("Example")
track.append(midi.Message("note_on", note=60, velocity=70))
track.append(midi.Message("note_off", note=60, time=480))
track.append(midi.MetaMessage("end_of_track", time=0))
out.save("example.mid")
```

Track iteration yields editable messages with delta ticks. File iteration merges
tracks and yields copies with delta seconds. Type 2 has independent timelines,
so file iteration, merged_track and length reject it. Explicit merge_tracks
accepts any sequence of tracks. Same-tick events retain track order and then
event order. Merge emits one end_of_track at the latest tick.

* transpose returns a new file, shifting note_on, note_off and polytouch on all
  channels, including percussion. A pitch outside 0 through 127 raises ValueError.
* filter takes a type name or an iterable of names. It returns a new file,
  preserving absolute ticks and track endings. Keep set_tempo to preserve the
  conversion to seconds. Deltas beyond the four-byte limit raise ValueError.
* note_statistics counts note_on events with positive velocity. Its dictionary
  gives count, lowest, highest and mean_velocity. The last three are None for
  an empty selection.
* process_files takes paths and returns those dictionaries in input order.
  Rayon reads, parses and summarizes each file without the GIL. An error
  aborts the batch with the offending path. Set RAYON_NUM_THREADS before first
  use to bound concurrency and memory.

## Storage and Python boundary

A path is read directly into one Rust Vec. Each track shares ownership of
that buffer via Arc. A 16-byte event stores u32 delta, payload offset and
length, status and two inline bytes. Meta and SysEx data remain in the buffer.
File-like input uses one read and one copy into Rust-owned memory. The writer
uses running status and canonical VLQs, returning a byte buffer to Python.
Native parsing, encoding, heap-based merge, transpose, filter, statistics
and batch work run with the GIL released.

Python creates one wrapper per track. Indexing creates and caches individual
mido messages in blocks of 256 references, so repeated indexing preserves
identity. For direct loads, bulk operations need no Python messages. Cached
and Python-created messages are synchronized into a Rust snapshot before
bulk operations or saving, which incurs Python serialization cost. Accessing
every event retains both representations. Mid-track insertion, deletion and
slice edits materialize the track. Merged tracks share the original buffer
when possible and gather variable payloads when combining unrelated buffers.

## Compatibility limits and intentional differences

* The module is named rustmido. Message and MetaMessage are mido's own classes.
  This package depends on mido and its meta registry. It implements the file
  API described above. Ports, live playback, streams of wire protocol bytes,
  debug tracing and clip mode are outside this release.
* MidiTrack is a MutableSequence with indexing, slicing, copying, name and
  ordinary edits. It is not a list subclass and omits list-only conveniences
  such as sort and concatenation. Merges are recomputed to reflect edits.
  skip_checks on merge_tracks is accepted for compatibility. Native checks
  always apply. Use integer deltas on tracks, including when merging.
* A valid file needs at least one track, exactly one for type 0. Accepts
  formats 0–2, conventional PPQN or signed SMPTE divisions. SMPTE playback
  uses the encoded frame rate, including 30000/1001 for -29. Standalone time
  helpers use PPQN, floats and ties-to-even rounding, with signed 64-bit
  second2tick results. Invalid scales or out-of-range results may raise
  different errors from mido.
* Rust reports malformed input as ValueError with track and byte context
  where available. OS errors propagate for single-path reads. Python integer
  conversion can raise TypeError or OverflowError. Text decoding is lazy.
  Files must be smaller than 4 GiB. Unsupported system statuses, invalid
  channel bytes, invalid fixed meta lengths, invalid key signatures, invalid
  SMPTE fields, channel prefixes above 15, overlong VLQs, unrelated chunks
  and trailing bytes are rejected. Empty sequence-number and port payloads
  are accepted. Running status survives meta events and resets on SysEx.
* Unknown meta deltas are retained even where mido 1.3.3 drops them. F0 and
  F7 packet boundaries and raw payloads survive unedited reads and saves.
  An escaped F7 event can expose bytes above 127, which mido normally rejects.
  Reconstructing or editing a SysEx message uses ordinary F0 encoding.
  Existing end markers are retained on save. A missing final marker gets a
  zero-delta end marker. Header extensions and original running-status or
  VLQ encoding choices are discarded. Round trips preserve events and ticks
  for valid files, without guaranteeing byte identity.
* Track charset controls text. Use a common charset when combining tracks.
  Supply binary file objects with read or write, or use filesystem paths.
  Tests and benchmarks cover the Windows x64 build. Other targets are unverified.

## Verification

The Python tests compare full message dictionaries and ticks against mido,
reopen output with both implementations and exercise mutations and bulk
results. Set MIDI_DIR to a directory of locally available .mid files for
real-file tests. The default is C:/Windows/Media. The real-file parameter is
skipped if empty. No third-party MIDI files are distributed.

The fuzz target compiles the same Rust codec source without Python. It parses
arbitrary bytes and checks canonical write/read/write stability on success.
For a seed, create fuzz/corpus/parse and place a generated file there.
On supported Unix hosts with nightly Rust and cargo-fuzz, run

```sh
cargo +nightly fuzz run parse -- -runs=1000000
```

On x86_64-pc-windows-gnu use `./fuzz/mingw.ps1` from PowerShell with MinGW on
PATH. The local linker script supplies COFF counter boundaries and optional
libFuzzer callback aliases. This configuration uses coverage instrumentation
without AddressSanitizer. The verified run reached 1,000,000 inputs with
230 coverage points and 530 features. This bounded run cannot rule out bugs.

See [measurements](BENCHMARKS.md).



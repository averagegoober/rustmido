"""Lazy Standard MIDI Files backed by Rust."""
from collections.abc import MutableSequence
from operator import index
from pathlib import Path

from mido import Message, MetaMessage
from mido.midifiles.meta import build_meta_message, encode_variable_int, _META_SPECS, MetaSpec_text
from . import _native as _n
from ._native import tick2second, second2tick


# Channel bytes have already passed all range and length checks in Rust.
_fields = (("note", "velocity"), ("note", "velocity"), ("note", "value"),
           ("control", "value"), ("program",), ("value",), ("pitch",))
_names = ("note_off", "note_on", "polytouch", "control_change", "program_change",
          "aftertouch", "pitchwheel", "sysex")


def _channel(status, data, dt):
    group = (status >> 4) - 8
    fields = _fields[group]
    msg = object.__new__(Message)
    attrs = vars(msg)
    attrs["type"] = _names[group]
    attrs["time"] = dt
    attrs["channel"] = status & 15
    attrs[fields[0]] = data[1] if group != 6 else data[1] + (data[2] << 7) - 8192
    if len(fields) == 2:
        attrs[fields[1]] = data[2]
    return msg


def _wire(msg, charset):
    if msg.type in _text_types:
        spec = _text_types[msg.type]
        payload = getattr(msg, spec.attributes[0]).encode(charset)
        return bytes([255, spec.type_byte, *encode_variable_int(len(payload))]) + payload
    return bytes(msg.bytes())


class _Cache(dict):
    """Allocate blocks of references only in regions the user touches."""

    def store(self, i, msg):
        key = i >> 8
        block = self.get(key)
        if block is None:
            block = self[key] = [None] * 256
        block[i & 255] = msg

    def messages(self):
        for key, block in self.items():
            for offset, msg in enumerate(block):
                if msg is not None:
                    yield (key << 8) + offset, msg


class MidiTrack(MutableSequence):
    def __init__(self, iterable=(), *, _raw=None, charset="latin1"):
        self._raw = _raw if _raw is not None else _n.Track()
        self.charset = charset
        self._cache = _Cache()
        self._original = {}
        self._size = len(self._raw)
        self.extend(iterable)

    def __len__(self):
        return self._size

    def _index(self, i):
        i = index(i)
        if i < 0:
            i += len(self)
        if not 0 <= i < len(self):
            raise IndexError("track index out of range")
        return i

    def __iter__(self):
        for i in range(len(self)):
            yield self[i]

    def __getitem__(self, i):
        if isinstance(i, slice):
            return MidiTrack((self[j] for j in range(*i.indices(len(self)))), charset=self.charset)
        i = self._index(i)
        block = self._cache.get(i >> 8)
        if block is not None and (msg := block[i & 255]) is not None:
            return msg
        return self._decode(i)

    def _decode(self, i):
        dt, status, kind, data = self._raw.get(i)
        if status == 255:
            spec = _META_SPECS.get(kind)
            if isinstance(spec, MetaSpec_text):
                msg = MetaMessage(spec.type, time=dt, **{spec.attributes[0]: data.decode(self.charset)})
            else:
                msg = build_meta_message(kind, list(data), dt)
                msg.time = dt
        elif status >= 240:
            payload = data.removeprefix(b"\xf0").removesuffix(b"\xf7")
            msg = Message("sysex", data=payload, time=dt, skip_checks=True)
        else:
            msg = _channel(status, data, dt)
        if status >= 240:
            self._original[i] = msg.copy()
        self._cache.store(i, msg)
        return msg

    def __setitem__(self, i, value):
        if isinstance(i, slice):
            items = list(self)
            items[i] = value
            self.__init__(items, charset=self.charset)
        else:
            if not isinstance(value, (Message, MetaMessage)):
                raise TypeError("expected a MIDI message")
            self._cache.store(self._index(i), value)

    def __delitem__(self, i):
        items = list(self)
        del items[i]
        self.__init__(items, charset=self.charset)

    def insert(self, i, value):
        if not isinstance(value, (Message, MetaMessage)):
            raise TypeError("expected a MIDI message")
        if i >= len(self):
            self._cache.store(len(self), value)
            self._size += 1
        else:
            items = list(self)
            items.insert(i, value)
            self.__init__(items, charset=self.charset)

    def _snapshot(self):
        if not self._cache:
            return self._raw
        changes = [(i, index(msg.time), _wire(msg, self.charset))
                       for i, msg in self._cache.messages()
                       if i not in self._original or msg != self._original[i]]
        return self._raw.patched(changes) if changes else self._raw

    @property
    def name(self):
        return next((m.name for m in self if m.type == "track_name"), "")

    @name.setter
    def name(self, value):
        for msg in self:
            if msg.type == "track_name":
                msg.name = value
                return
        self.insert(0, MetaMessage("track_name", name=value))

    def copy(self):
        return self[:]

    def __eq__(self, other):
        return isinstance(other, (list, MidiTrack)) and list(self) == list(other)


class MidiFile:
    def __init__(self, filename=None, file=None, type=1, ticks_per_beat=480,
                 charset="latin1", debug=False, clip=False, tracks=None):
        if debug or clip:
            raise NotImplementedError("debug and clip are unsupported")
        self.filename, self.charset = filename, charset
        self.type, self.ticks_per_beat = type, ticks_per_beat
        self.tracks = list(tracks) if tracks is not None else []
        if file is not None or filename is not None:
            self.type, self.ticks_per_beat, raw = _n.read(
                None if file is not None else filename, file.read() if file is not None else None)
            self.tracks = [MidiTrack(_raw=t, charset=charset) for t in raw]
        if self.type not in (0, 1, 2):
            raise ValueError("invalid file type")

    def add_track(self, name=None):
        track = MidiTrack(charset=self.charset)
        if name is not None:
            track.name = name
        self.tracks.append(track)
        return track

    def save(self, filename=None, file=None):
        data = _n.write(self.type, self.ticks_per_beat, _snapshots(self.tracks))
        if file is not None:
            file.write(data)
        elif filename is not None or self.filename is not None:
            Path(filename if filename is not None else self.filename).write_bytes(data)
        else:
            raise ValueError("missing output file")


    @property
    def merged_track(self):
        if self.type == 2:
            raise TypeError("can't merge tracks in type 2 file")
        return merge_tracks(self.tracks)

    def __iter__(self):
        tempo = 500000
        for msg in self.merged_track:
            d = self.ticks_per_beat
            if d < 0:
                fps = -(d >> 8)
                seconds = msg.time / ((30000/1001 if fps == 29 else fps) * (d & 255))
            else:
                seconds = tick2second(msg.time, d, tempo)
            timed = msg.copy()
            timed.time = seconds
            yield timed
            if msg.type == "set_tempo":
                tempo = msg.tempo

    @property
    def length(self):
        if self.type == 2:
            raise ValueError("asynchronous file has no single length")
        return sum(m.time for m in self)

    def _edit(self, shift, keep):
        tracks = _n.edit(_snapshots(self.tracks), shift, keep)
        return MidiFile(type=self.type, ticks_per_beat=self.ticks_per_beat,
                        charset=self.charset, tracks=[
                            MidiTrack(_raw=t, charset=self.charset) for t in tracks])

    def transpose(self, semitones):
        return self._edit(semitones, None)

    def filter(self, types):
        if isinstance(types, str):
            types = [types]
        try:
            keys = [key for name in types for key in (_unknown if name == "unknown_meta" else [_keys[name]])]
        except KeyError as exc:
            raise ValueError(f"unknown event type {exc}") from None
        return self._edit(0, keys)

    def note_statistics(self):
        return _summary(_n.stats(_snapshots(self.tracks)))


def merge_tracks(tracks, skip_checks=False):
    tracks = list(tracks)
    return MidiTrack(_raw=_n.merge(_snapshots(tracks)),
                     charset=getattr(tracks[0], "charset", "latin1") if tracks else "latin1")


def _summary(values):
    n, low, high, mean = values
    return dict(count=n, lowest=low, highest=high, mean_velocity=mean)


def process_files(paths):
    return [_summary(row) for row in _n.batch(list(paths))]


_keys = {name: 128 + 16*i for i, name in enumerate(_names)}

_keys.update({spec.type: 256+k for k, spec in _META_SPECS.items() if isinstance(k, int)})
_text_types = {s.type: s for s in _META_SPECS.values() if isinstance(s, MetaSpec_text)}
_unknown = [256+i for i in range(128) if i not in _META_SPECS]

def _snapshots(tracks):
    return [(t if isinstance(t, MidiTrack) else MidiTrack(t))._snapshot() for t in tracks]



from io import BytesIO
import os
from pathlib import Path
import random

import mido
import pytest
import rustmido as r


def save(f):
    buf = BytesIO()
    f.save(file=buf)
    return buf.getvalue()


def events(f):
    return (f.type, f.ticks_per_beat, [[m.dict() for m in t] for t in f.tracks])


def compare(raw):
    ref = mido.MidiFile(file=BytesIO(raw))
    f = r.MidiFile(file=BytesIO(raw))
    assert all(not t._cache for t in f.tracks)
    out = save(f)
    assert events(f) == events(ref)
    assert save(f) == out
    for engine in (mido, r):
        assert events(engine.MidiFile(file=BytesIO(out))) == events(ref)


@pytest.mark.parametrize("path", sorted(Path(os.getenv("MIDI_DIR", "C:/Windows/Media")).glob("*.mid")))
def test_real(path):
    compare(path.read_bytes())


def sample(kind, seed):
    rng = random.Random(seed)
    f = mido.MidiFile(type=kind)
    for i in range(1 if kind == 0 else 3):
        t = f.add_track("tést")
        for name in ("sequence_number text copyright instrument_name lyrics marker "
                     "cue_marker device_name channel_prefix midi_port set_tempo "
                     "smpte_offset time_signature key_signature sequencer_specific").split():
            t.append(mido.MetaMessage(name))
        t.append(mido.MetaMessage("text", text="x" * 200))
        t.append(mido.Message("sysex", data=[10] * 130))
        for _ in range(100):
            s = rng.randrange(8, 15)
            data = [s * 16 + rng.randrange(16), rng.randrange(128)]
            if s not in (12, 13):
                data.append(rng.randrange(128))
            t.append(mido.Message.from_bytes(data, time=rng.choice([0, 1, 127, 128, 16384])))
        t.append(mido.MetaMessage("end_of_track", time=i+10))
    return f


@pytest.mark.parametrize("seed", range(15))
def test_generated(seed):
    compare(save(sample(seed % 3, seed)))


def test_create():
    f = r.MidiFile(type=0)
    t = f.add_track("test")
    t.append(r.Message("note_on"))
    t[-1].note = 72
    t.append(r.MetaMessage("end_of_track", time=128))
    reopened = r.MidiFile(file=BytesIO(save(f)))
    assert reopened.tracks[0].name == "test"
    assert reopened.tracks[0][1].note == 72
    reopened.tracks[0][1].note = 12
    assert mido.MidiFile(file=BytesIO(save(reopened))).tracks[0][1].note == 12
    for tick in range(200):
        sec = r.tick2second(tick, 480, 500000)
        assert sec == mido.tick2second(tick, 480, 500000)
        assert r.second2tick(sec, 480, 500000) == tick


def smf(body):
    return bytes.fromhex("4d546864000000060000000101e04d54726b") + len(body).to_bytes(4, "big") + body


def test_unusual():
    raw = smf(bytes.fromhex("09ff7002010200f70203f700ff2f00"))
    f = r.MidiFile(file=BytesIO(raw))
    assert f.tracks[0][0].time == 9
    assert f.tracks[0][1].data == (3,)
    assert save(f) == raw


def test_invalid():
    for data in ("0090", "00ff5101ff", "00f081", "0001", "00ff2f80ffffff00"):
        with pytest.raises(ValueError, match="track 0"):
            r.MidiFile(file=BytesIO(smf(bytes.fromhex(data))))


def test_running_status_and_tempo():
    raw = smf(bytes.fromhex("00903c7f013d0000ff510307a12081303e0200ff2f00"))
    compare(raw)
    assert list(r.MidiFile(file=BytesIO(raw))) == list(mido.MidiFile(file=BytesIO(raw)))


def test_utf8_empty_and_long_track():
    f = r.MidiFile(type=0, charset="utf8")
    t = f.add_track("東京")
    t.extend(r.Message("note_on", note=i % 128) for i in range(1000))
    t.append(r.MetaMessage("end_of_track"))
    g = r.MidiFile(file=BytesIO(save(f)), charset="utf8")
    assert g.tracks[0].name == "東京"
    g.tracks[0][800].note = 28
    assert g.tracks[0][256] is g.tracks[0][256]
    g.tracks[0].name = "Málaga"
    h = r.MidiFile(file=BytesIO(save(g)), charset="utf8")
    assert events(g) == events(h)
    assert r.merge_tracks([r.MidiTrack([r.MetaMessage("end_of_track")])])[0].time == 0


def test_smpte_and_escape():
    raw = smf(bytes.fromhex("00f703ff80f764ff2f00")).replace(bytes.fromhex("01e0"), bytes.fromhex("e704"))
    f = r.MidiFile(file=BytesIO(raw))
    assert f.length == 1
    assert save(f) == raw

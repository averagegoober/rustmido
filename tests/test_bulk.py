from io import BytesIO
import mido
import pytest
import rustmido as r
from test_files import sample, save


def test_merge():
    for kind in (0, 1):
        raw = save(sample(kind, 42))
        ref = mido.MidiFile(file=BytesIO(raw))
        f = r.MidiFile(file=BytesIO(raw))
        assert list(f.merged_track) == list(ref.merged_track)
        assert list(f) == list(ref)
        assert f.length == ref.length
        assert not any(t._cache for t in f.tracks)
    assert list(r.merge_tracks([])) == list(mido.merge_tracks([]))
    with pytest.raises(TypeError):
        list(r.MidiFile(type=2))


def test_edit(tmp_path):
    f = r.MidiFile(type=0)
    t = f.add_track()
    for pitch, vel in [(40, 30), (50, 0), (55, 90)]:
        t.append(r.Message("note_on", note=pitch, velocity=vel, time=10))
        t.append(r.Message("note_off", note=pitch, time=4))
    path = tmp_path / "a.mid"
    f.save(path)
    f = r.MidiFile(path)
    g = f.transpose(5).filter("note_on")
    assert not f.tracks[0]._cache
    assert g.note_statistics() == dict(count=2, lowest=45, highest=60, mean_velocity=60)
    assert [m.time for m in g.tracks[0]] == [10, 14, 14, 4]
    with pytest.raises(ValueError):
        f.transpose(100)
    path2 = tmp_path / "b.mid"
    g.save(path2)
    assert r.process_files([path, path2]) == [f.note_statistics(), g.note_statistics()]
    with pytest.raises(ValueError, match="missing"):
        r.process_files([tmp_path / "missing.mid"])
    assert f.filter([]).note_statistics()["count"] == 0


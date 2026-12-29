use super::*;
use rayon::prelude::*;
use std::{cmp::Reverse, collections::BinaryHeap, path::PathBuf};

fn delta(t: u64) -> Res<u32> {
    if t > MAX as u64 {
        Err("resulting delta exceeds SMF limit".into())
    } else {
        Ok(t as u32)
    }
}
fn end(dt: u32) -> Event {
    Event {
        s: 255,
        a: 47,
        dt,
        ..Default::default()
    }
}
pub(super) fn merge(tracks: &[&Track]) -> Res<Track> {
    // Tie breaking by track and event index matches a stable sort by tick.
    let shared = tracks
        .first()
        .filter(|first| tracks.iter().all(|t| Arc::ptr_eq(&t.data, &first.data)));
    let mut queue = BinaryHeap::new();
    for (i, t) in tracks.iter().enumerate() {
        if let Some(e) = t.events.first() {
            queue.push(Reverse((e.dt as u64, i, 0usize)))
        }
    }
    let (mut now, mut prev) = (0, 0);
    let mut events = Vec::with_capacity(tracks.iter().map(|t| t.events.len()).sum());
    let mut data = Vec::new();
    while let Some(Reverse((at, i, j))) = queue.pop() {
        let t = tracks[i];
        let mut e = t.events[j];
        now = at;
        if !e.eot() {
            e.dt = delta(at - prev)?;
            prev = at;
            if shared.is_none() && e.len != 0 {
                let p = e.payload(&t.data);
                if data.len() + p.len() > u32::MAX as usize {
                    return Err("merged payload too large".into());
                }
                e.start = data.len() as u32;
                data.extend(p);
            }
            events.push(e)
        }
        if let Some(next) = t.events.get(j + 1) {
            queue.push(Reverse((at + next.dt as u64, i, j + 1)))
        }
    }
    events.push(end(delta(now - prev)?));
    Ok(Track {
        events,
        data: shared.map_or_else(|| Arc::new(data), |t| t.data.clone()),
    })
}

pub(super) fn edit(t: &Track, shift: i16, keep: Option<&[u16]>) -> Res<Track> {
    let mut events = Vec::new();
    let mut pending = 0u64;
    for mut e in t.events.iter().copied() {
        pending += e.dt as u64;
        let key = match e.s {
            255 => 256 + u16::from(e.a),
            240 | 247 => 240,
            _ => u16::from(e.s & 240),
        };
        if !e.eot() && keep.is_some_and(|keys| !keys.contains(&key)) {
            continue;
        }
        if matches!(e.s >> 4, 8..=10) {
            let pitch = e.a as i32 + shift as i32;
            if !(0..128).contains(&pitch) {
                return Err("transposed note outside 0..127".into());
            }
            e.a = pitch as u8
        }
        e.dt = delta(pending)?;
        pending = 0;
        events.push(e)
    }
    if pending != 0 {
        events.push(end(delta(pending)?))
    }
    Ok(Track {
        events,
        data: t.data.clone(),
    })
}

pub(super) type Stats = (u64, Option<u8>, Option<u8>, Option<f64>);
pub(super) fn stats<'a>(tracks: impl Iterator<Item = &'a Track>) -> Stats {
    let (mut count, mut lo, mut hi, mut total) = (0, 127, 0, 0);
    for e in tracks.flat_map(|t| &t.events) {
        if e.s >> 4 == 9 && e.b != 0 {
            count += 1;
            lo = lo.min(e.a);
            hi = hi.max(e.a);
            total += e.b as u64
        }
    }
    (
        count,
        (count > 0).then_some(lo),
        (count > 0).then_some(hi),
        (count > 0).then(|| total as f64 / count as f64),
    )
}
pub(super) fn batch(paths: Vec<PathBuf>) -> Res<Vec<Stats>> {
    paths
        .par_iter()
        .map(|p| {
            let data = std::fs::read(p).map_err(|e| format!("{}: {e}", p.display()))?;
            let f = parse(data).map_err(|e| format!("{}: {e}", p.display()))?;
            Ok(stats(f.tracks.iter()))
        })
        .collect()
}

use super::*;
use pyo3::{
    exceptions::{PyIndexError, PyValueError},
    prelude::*,
    types::PyBytes,
};
use std::path::PathBuf;
fn err(msg: impl ToString) -> PyErr {
    PyValueError::new_err(msg.to_string())
}

#[pyfunction]
fn read(
    py: Python<'_>,
    path: Option<PathBuf>,
    data: Option<&[u8]>,
) -> PyResult<(u16, i16, Vec<Track>)> {
    let f = py.detach(|| {
        let bytes = match path {
            Some(path) => std::fs::read(path)?,
            None => data.ok_or_else(|| err("missing file"))?.to_vec(),
        };
        parse(bytes).map_err(err)
    })?;
    Ok((f.kind, f.division, f.tracks))
}
#[pyfunction]
fn write<'py>(
    py: Python<'py>,
    kind: u16,
    division: i16,
    tracks: Vec<Py<Track>>,
) -> PyResult<Bound<'py, PyBytes>> {
    let refs: Vec<_> = tracks.iter().map(|t| t.get()).collect();
    let bytes = py
        .detach(|| encode(kind, division, &refs, true))
        .map_err(err)?;
    Ok(PyBytes::new(py, &bytes))
}
#[pymethods]
impl Track {
    #[new]
    fn new() -> Self {
        Self::default()
    }
    fn __len__(&self) -> usize {
        self.events.len()
    }
    fn get<'py>(
        &self,
        py: Python<'py>,
        idx: usize,
    ) -> PyResult<(u32, u8, u8, Bound<'py, PyBytes>)> {
        let &e = self
            .events
            .get(idx)
            .ok_or_else(|| PyIndexError::new_err("track index"))?;
        let channel = [e.s, e.a, e.b];
        let bytes = if e.s < 240 {
            &channel[..if two(e.s) { 3 } else { 2 }]
        } else {
            e.payload(&self.data)
        };
        Ok((e.dt, e.s, e.a, PyBytes::new(py, bytes)))
    }
    fn patched(&self, updates: Vec<(usize, u32, Vec<u8>)>) -> PyResult<Self> {
        let mut t = self.clone();
        for (i, dt, msg) in updates {
            if dt > MAX || i > t.events.len() {
                return Err(err("invalid delta or event index"));
            }
            let mut raw = vec![0];
            if msg.first() == Some(&240) {
                if msg.len() < 2 || msg.last() != Some(&247) || msg.len() - 1 > MAX as usize {
                    return Err(err("bad sysex"));
                }
                raw.push(240);
                put(&mut raw, (msg.len() - 1) as u32);
                raw.extend(&msg[1..])
            } else {
                raw.extend(msg)
            }
            let mut c = Cursor { data: &raw, pos: 0 };
            let mut e = c.event(0, &mut 0).map_err(err)?;
            if c.pos != raw.len() {
                return Err(err("extra message bytes"));
            }
            e.dt = dt;
            if e.len > 0 {
                let p = e.payload(&raw);
                if t.data.len() + p.len() > u32::MAX as usize {
                    return Err(err("payload too large"));
                }
                e.start = t.data.len() as u32;
                Arc::make_mut(&mut t.data).extend(p)
            }
            if i == t.events.len() {
                t.events.push(e)
            } else {
                t.events[i] = e
            }
        }
        Ok(t)
    }
}
#[pyfunction]
fn tick2second(tick: f64, ticks_per_beat: f64, tempo: f64) -> PyResult<f64> {
    if ticks_per_beat == 0. {
        return Err(err("zero division"));
    }
    Ok(tick * (tempo * 1e-6 / ticks_per_beat))
}
#[pyfunction]
fn second2tick(second: f64, ticks_per_beat: f64, tempo: f64) -> PyResult<i64> {
    let v = second / tick2second(1., ticks_per_beat, tempo)?;
    if !v.is_finite() || v.abs() >= i64::MAX as f64 {
        return Err(err("invalid tick count"));
    }
    Ok(v.round_ties_even() as i64)
}
#[pymodule]
fn _native(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<Track>()?;
    m.add_function(wrap_pyfunction!(merge, m)?)?;
    m.add_function(wrap_pyfunction!(edit, m)?)?;
    m.add_function(wrap_pyfunction!(stats, m)?)?;
    m.add_function(wrap_pyfunction!(batch, m)?)?;
    m.add_function(wrap_pyfunction!(read, m)?)?;
    m.add_function(wrap_pyfunction!(write, m)?)?;
    m.add_function(wrap_pyfunction!(tick2second, m)?)?;
    m.add_function(wrap_pyfunction!(second2tick, m)?)?;
    Ok(())
}
use crate::bulk;
#[pyfunction]
fn merge(py: Python<'_>, tracks: Vec<Py<Track>>) -> PyResult<Track> {
    py.detach(|| bulk::merge(&tracks.iter().map(|t| t.get()).collect::<Vec<_>>()))
        .map_err(err)
}
#[pyfunction]
fn edit(
    py: Python<'_>,
    tracks: Vec<Py<Track>>,
    shift: i16,
    keep: Option<Vec<u16>>,
) -> PyResult<Vec<Track>> {
    py.detach(|| {
        tracks
            .iter()
            .map(|t| bulk::edit(t.get(), shift, keep.as_deref()))
            .collect::<Res<_>>()
    })
    .map_err(err)
}
#[pyfunction]
fn stats(py: Python<'_>, tracks: Vec<Py<Track>>) -> bulk::Stats {
    py.detach(|| bulk::stats(tracks.iter().map(|t| t.get())))
}
#[pyfunction]
fn batch(py: Python<'_>, paths: Vec<PathBuf>) -> PyResult<Vec<bulk::Stats>> {
    py.detach(|| bulk::batch(paths)).map_err(err)
}

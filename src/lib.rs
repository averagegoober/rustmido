use std::sync::Arc;
type Res<T> = Result<T, String>;
#[cfg(any(test, feature = "python"))]
const MAX: u32 = 0x0fff_ffff;
#[derive(Clone, Copy, Debug, Default)]
// Channel data is inline. For meta events a is the subtype.
// Nonempty variable payloads always point into the owning track buffer.
struct Event {
    dt: u32,
    start: u32,
    len: u32,
    s: u8,
    a: u8,
    b: u8,
}
impl Event {
    fn eot(self) -> bool {
        self.s == 255 && self.a == 47
    }
    fn payload(self, data: &[u8]) -> &[u8] {
        if self.len == 0 {
            return &[];
        }
        &data[self.start as usize..][..self.len as usize]
    }
}
#[cfg_attr(feature = "python", pyo3::pyclass(frozen))]
#[derive(Clone, Default)]
pub struct Track {
    events: Vec<Event>,
    data: Arc<Vec<u8>>,
}
pub struct File {
    kind: u16,
    division: i16,
    tracks: Vec<Track>,
}
struct Cursor<'a> {
    data: &'a [u8],
    pos: usize,
}
impl<'a> Cursor<'a> {
    fn take(&mut self, n: usize) -> Res<&'a [u8]> {
        let out = self.data[self.pos..]
            .get(..n)
            .ok_or_else(|| format!("truncated at byte {}, expected {n} bytes", self.pos))?;
        self.pos += n;
        Ok(out)
    }
    fn byte(&mut self) -> Res<u8> {
        Ok(self.take(1)?[0])
    }
    fn vlq(&mut self) -> Res<u32> {
        let mut v = 0;
        for _ in 0..4 {
            let b = self.byte()?;
            v = (v << 7) | u32::from(b & 127);
            if b < 128 {
                return Ok(v);
            }
        }
        Err("VLQ exceeds four bytes".into())
    }
    fn chunk(&mut self, name: &[u8; 4]) -> Res<&'a [u8]> {
        if self.take(4)? != name {
            return Err(format!("expected {} chunk", String::from_utf8_lossy(name)));
        }
        let b = self.take(4)?;
        self.take(u32::from_be_bytes([b[0], b[1], b[2], b[3]]) as usize)
    }
    fn event(&mut self, base: usize, last: &mut u8) -> Res<Event> {
        let dt = self.vlq()?;
        let mut s = self.byte()?;
        if s < 128 {
            self.pos -= 1;
            s = *last;
            if s == 0 {
                return Err("running status without channel message".into());
            }
        }
        let mut e = Event {
            dt,
            s,
            ..Default::default()
        };
        match s {
            128..=239 => {
                *last = s;
                e.a = self.byte()?;
                if two(s) {
                    e.b = self.byte()?
                }
                if e.a > 127 || e.b > 127 {
                    return Err("channel data outside 0..127".into());
                }
            }
            240 | 247 | 255 => {
                if s == 255 {
                    e.a = self.byte()?
                } else {
                    *last = 0
                }
                e.len = self.vlq()?;
                e.start = (base + self.pos) as u32;
                let p = self.take(e.len as usize)?;
                if s == 255 {
                    validate_meta(e.a, p)?
                } else if s == 240 {
                    let body = p.strip_prefix(&[240]).unwrap_or(p);
                    if body
                        .strip_suffix(&[247])
                        .unwrap_or(body)
                        .iter()
                        .any(|&x| x > 127)
                    {
                        return Err("invalid sysex data".into());
                    }
                }
            }
            _ => return Err(format!("unsupported SMF status {s:#x}")),
        }
        Ok(e)
    }
}
fn two(s: u8) -> bool {
    !(192..224).contains(&s)
}
fn validate_meta(a: u8, p: &[u8]) -> Res<()> {
    let ok = match a {
        0 => matches!(p.len(), 0 | 2),
        32 => p.len() == 1 && p[0] < 16,
        33 => p.len() <= 1,
        47 => p.is_empty(),
        81 => p.len() == 3,
        84 => p.len() == 5 && p[0] < 128 && p[1] < 60 && p[2] < 60 && p[4] < 100,
        88 => p.len() == 4,
        89 => p.len() == 2 && (-7..=7).contains(&(p[0] as i8)) && p[1] <= 1,
        _ => a < 128,
    };
    if ok {
        Ok(())
    } else {
        Err(format!("invalid meta event {a:#x} (length {})", p.len()))
    }
}
fn header(kind: u16, n: usize, d: i16) -> Res<()> {
    if kind > 2 || n == 0 || n > 65535 || (kind == 0 && n != 1) {
        return Err(format!("invalid format {kind} or track count {n}"));
    }
    if d == 0 || (d < 0 && (!matches!(d >> 8, -24 | -25 | -29 | -30) || d as u8 == 0)) {
        return Err("invalid MIDI division".into());
    }
    Ok(())
}
pub fn parse(bytes: Vec<u8>) -> Res<File> {
    if bytes.len() > u32::MAX as usize {
        return Err("file exceeds 4 GiB".into());
    }
    let data = Arc::new(bytes);
    let mut c = Cursor {
        data: &data,
        pos: 0,
    };
    let h = c.chunk(b"MThd")?;
    if h.len() < 6 {
        return Err("short MThd".into());
    }
    let kind = u16::from_be_bytes([h[0], h[1]]);
    let n = u16::from_be_bytes([h[2], h[3]]) as usize;
    let division = i16::from_be_bytes([h[4], h[5]]);
    header(kind, n, division)?;
    let mut tracks = Vec::new();
    for i in 0..n {
        let raw = c.chunk(b"MTrk").map_err(|x| format!("track {i}: {x}"))?;
        let base = c.pos - raw.len();
        let mut t = Cursor { data: raw, pos: 0 };
        let mut last = 0;
        // Estimate only from verified chunk bytes and cap speculative allocation.
        let mut events = Vec::with_capacity((raw.len() / 4).min(32768));
        while t.pos < raw.len() {
            let offset = base + t.pos;
            let e = t
                .event(base, &mut last)
                .map_err(|x| format!("track {i}, byte {offset}: {x}"))?;
            events.push(e)
        }
        tracks.push(Track {
            events,
            data: data.clone(),
        })
    }
    if c.pos != data.len() {
        return Err("extra bytes after tracks".into());
    }
    Ok(File {
        kind,
        division,
        tracks,
    })
}
fn put(v: &mut Vec<u8>, mut n: u32) {
    let mut buf = [0; 4];
    let mut i = 3;
    buf[i] = (n & 127) as u8;
    while n >= 128 {
        n >>= 7;
        i -= 1;
        buf[i] = (n as u8 & 127) | 128
    }
    v.extend_from_slice(&buf[i..])
}
fn encode(kind: u16, d: i16, tracks: &[&Track], finish: bool) -> Res<Vec<u8>> {
    header(kind, tracks.len(), d)?;
    let mut v = b"MThd\0\0\0\x06".to_vec();
    for field in [kind, tracks.len() as u16, d as u16] {
        v.extend(field.to_be_bytes())
    }
    for t in tracks {
        v.extend(b"MTrk\0\0\0\0");
        let start = v.len();
        let mut last = 0;
        for &e in &t.events {
            put(&mut v, e.dt);
            if e.s < 240 {
                if e.s != last {
                    v.push(e.s);
                    last = e.s
                }
                v.push(e.a);
                if two(e.s) {
                    v.push(e.b)
                }
            } else {
                last = 0;
                v.push(e.s);
                if e.s == 255 {
                    v.push(e.a)
                }
                put(&mut v, e.len);
                v.extend(e.payload(&t.data))
            }
        }
        if finish && !t.events.last().is_some_and(|e| e.eot()) {
            v.extend([0, 255, 47, 0])
        }
        let len = u32::try_from(v.len() - start).map_err(|_| "track too large")?;
        v[start - 4..start].copy_from_slice(&len.to_be_bytes())
    }
    Ok(v)
}
impl File {
    pub fn bytes(&self) -> Res<Vec<u8>> {
        encode(
            self.kind,
            self.division,
            &self.tracks.iter().collect::<Vec<_>>(),
            false,
        )
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn codec() {
        let mut raw = b"MThd\0\0\0\x06\0\0\0\x01\x01\xe0MTrk\0\0\0\0".to_vec();
        raw.extend([
            0, 144, 64, 60, 129, 0, 65, 0, 0, 247, 2, 255, 1, 0, 255, 47, 0,
        ]);
        let n = raw.len() - 22;
        raw[21] = n as u8;
        for i in 0..raw.len() {
            assert!(parse(raw[..i].to_vec()).is_err())
        }
        assert_eq!(parse(raw.clone()).unwrap().bytes().unwrap(), raw);
        for bad in [
            vec![0, 1],
            vec![128; 5],
            vec![0, 255, 81, 0],
            vec![0, 144, 128, 0],
        ] {
            raw.truncate(22);
            raw[21] = bad.len() as u8;
            raw.extend(bad);
            assert!(parse(raw.clone()).is_err())
        }
    }
    #[test]
    fn boundaries() {
        for n in [0, 127, 128, 16383, 16384, 2097151, 2097152, MAX] {
            let mut data = vec![];
            put(&mut data, n);
            assert_eq!(
                Cursor {
                    data: &data,
                    pos: 0
                }
                .vlq(),
                Ok(n)
            )
        }
    }
}
#[cfg(feature = "python")]
mod bulk;
#[cfg(feature = "python")]
mod python;

//! Reading Standard MIDI Files (format 0 and 1): note events with their time in seconds,
//! following the file's tempo map. Only what a chord source needs.

/// One note event. `velocity` 0 = note off.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NoteEvent {
    pub seconds: f64,
    pub note: u8,
    pub velocity: u8,
}

/// A held note, from its note-on to its note-off.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HeldNote {
    pub start: f64,
    pub end: f64,
    pub note: u8,
    pub velocity: u8,
}

fn vlq(b: &[u8], i: &mut usize) -> Result<u32, String> {
    let mut v = 0u32;
    for _ in 0..4 {
        let c = *b.get(*i).ok_or("truncated variable-length number")?;
        *i += 1;
        v = (v << 7) | (c & 0x7F) as u32;
        if c & 0x80 == 0 {
            return Ok(v);
        }
    }
    Err("variable-length number too long".into())
}

/// All note events of a file, sorted by time (offs before ons at the same time).
pub fn read_notes(bytes: &[u8]) -> Result<Vec<NoteEvent>, String> {
    if bytes.len() < 14 || &bytes[0..4] != b"MThd" {
        return Err("not a MIDI file".into());
    }
    let be16 = |i: usize| u16::from_be_bytes([bytes[i], bytes[i + 1]]);
    let be32 = |i: usize| u32::from_be_bytes([bytes[i], bytes[i + 1], bytes[i + 2], bytes[i + 3]]);
    let hlen = be32(4) as usize;
    let ntracks = be16(10) as usize;
    let division = be16(12);
    if division & 0x8000 != 0 {
        return Err("SMPTE time division is not supported".into());
    }
    let ppq = division.max(1) as f64;
    // (tick, kind) where kind = Tempo(us per quarter) or Note(note, vel).
    let mut tempos: Vec<(u64, u32)> = Vec::new();
    let mut notes: Vec<(u64, u8, u8)> = Vec::new();
    let mut pos = 8 + hlen;
    for _ in 0..ntracks {
        if pos + 8 > bytes.len() {
            break;
        }
        if &bytes[pos..pos + 4] != b"MTrk" {
            return Err("expected a track chunk".into());
        }
        let len = be32(pos + 4) as usize;
        let end = (pos + 8 + len).min(bytes.len());
        let mut i = pos + 8;
        let mut tick = 0u64;
        let mut status = 0u8;
        while i < end {
            tick += vlq(bytes, &mut i)? as u64;
            let mut b = *bytes.get(i).ok_or("truncated track")?;
            if b & 0x80 != 0 {
                i += 1;
                if b < 0xF0 {
                    status = b;
                }
            } else {
                b = status;
            }
            match b {
                0xFF => {
                    let kind = *bytes.get(i).ok_or("truncated meta event")?;
                    i += 1;
                    let l = vlq(bytes, &mut i)? as usize;
                    if kind == 0x51 && l == 3 && i + 3 <= end {
                        let us = ((bytes[i] as u32) << 16) | ((bytes[i + 1] as u32) << 8) | bytes[i + 2] as u32;
                        tempos.push((tick, us));
                    }
                    i += l;
                    if kind == 0x2F {
                        break;
                    }
                }
                0xF0 | 0xF7 => {
                    let l = vlq(bytes, &mut i)? as usize;
                    i += l;
                }
                _ => {
                    let kind = b & 0xF0;
                    let need = if kind == 0xC0 || kind == 0xD0 { 1 } else { 2 };
                    if i + need > end {
                        return Err("truncated channel event".into());
                    }
                    let d1 = bytes[i];
                    let d2 = if need == 2 { bytes[i + 1] } else { 0 };
                    i += need;
                    match kind {
                        0x90 => notes.push((tick, d1, d2)),
                        0x80 => notes.push((tick, d1, 0)),
                        _ => {}
                    }
                }
            }
        }
        pos = pos + 8 + len;
    }
    tempos.sort_by_key(|t| t.0);
    let seconds_at = |tick: u64| -> f64 {
        let mut s = 0.0;
        let mut last_tick = 0u64;
        let mut us = 500_000.0f64;
        for &(t, tempo) in &tempos {
            if t >= tick {
                break;
            }
            s += (t - last_tick) as f64 / ppq * us * 1e-6;
            last_tick = t;
            us = tempo as f64;
        }
        s + (tick - last_tick) as f64 / ppq * us * 1e-6
    };
    let mut out: Vec<NoteEvent> = notes
        .into_iter()
        .map(|(t, n, v)| NoteEvent { seconds: seconds_at(t), note: n, velocity: v })
        .collect();
    out.sort_by(|a, b| a.seconds.partial_cmp(&b.seconds).unwrap().then((a.velocity > 0).cmp(&(b.velocity > 0))));
    Ok(out)
}

/// Pair note-ons with note-offs. A note still on at the end is held to `end`.
pub fn held_notes(events: &[NoteEvent], end: f64) -> Vec<HeldNote> {
    let mut open: Vec<(u8, f64, u8)> = Vec::new();
    let mut out = Vec::new();
    for e in events {
        if e.velocity > 0 {
            // A repeated note-on without an off ends the previous one.
            if let Some(k) = open.iter().position(|o| o.0 == e.note) {
                let (n, s, v) = open.remove(k);
                out.push(HeldNote { start: s, end: e.seconds, note: n, velocity: v });
            }
            open.push((e.note, e.seconds, e.velocity));
        } else if let Some(k) = open.iter().position(|o| o.0 == e.note) {
            let (n, s, v) = open.remove(k);
            out.push(HeldNote { start: s, end: e.seconds, note: n, velocity: v });
        }
    }
    for (n, s, v) in open {
        out.push(HeldNote { start: s, end: end.max(s), note: n, velocity: v });
    }
    out.sort_by(|a, b| a.start.partial_cmp(&b.start).unwrap());
    out
}

/// Remove legato overlaps between chords: a note still held when the next chord starts (a
/// note-on more than 80 ms after this note's own) and released less than `max_overlap` seconds
/// after that start is cut at the start. Longer holds are intended (a pedal tone) and stay.
pub fn trim_legato(held: &[HeldNote], max_overlap: f64) -> Vec<HeldNote> {
    let mut starts: Vec<f64> = held.iter().map(|h| h.start).collect();
    starts.sort_by(|a, b| a.partial_cmp(b).unwrap());
    held.iter()
        .map(|h| {
            let mut h = *h;
            if let Some(&c) = starts.iter().find(|&&s| s > h.start + 0.08 && s < h.end) {
                if h.end - c < max_overlap {
                    h.end = c;
                }
            }
            h
        })
        .collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn legato_overlaps_are_cut_and_pedals_kept() {
        let n = |start, end, note| HeldNote { start, end, note, velocity: 64 };
        let held = vec![n(0.0, 2.3, 59), n(0.0, 30.0, 64), n(2.0, 4.0, 61)];
        let t = trim_legato(&held, 0.5);
        assert_eq!(t[0].end, 2.0);
        assert_eq!(t[1].end, 30.0);
        assert_eq!(t[2].end, 4.0);
    }

    use super::*;

    /// A format-0 file: 960 ppq, 120 bpm, C4 for one quarter, then E4+G4 with running status.
    fn file() -> Vec<u8> {
        let mut t = Vec::new();
        t.extend([0x00, 0xFF, 0x51, 0x03, 0x07, 0xA1, 0x20]); // 500000 us
        t.extend([0x00, 0x90, 60, 100]);
        t.extend([0x87, 0x40, 0x80, 60, 0]); // 960 ticks later
        t.extend([0x00, 0x90, 64, 90]);
        t.extend([0x00, 67, 80]); // running status
        t.extend([0x87, 0x40, 64, 0]); // note-on velocity 0 = off
        t.extend([0x00, 67, 0]);
        t.extend([0x00, 0xFF, 0x2F, 0x00]);
        let mut f = b"MThd".to_vec();
        f.extend(6u32.to_be_bytes());
        f.extend([0, 0, 0, 1, 0x03, 0xC0]);
        f.extend(b"MTrk");
        f.extend((t.len() as u32).to_be_bytes());
        f.extend(t);
        f
    }

    #[test]
    fn notes_and_times_are_read() {
        let ev = read_notes(&file()).unwrap();
        let held = held_notes(&ev, 10.0);
        assert_eq!(held.len(), 3);
        assert_eq!(held[0], HeldNote { start: 0.0, end: 0.5, note: 60, velocity: 100 });
        assert!((held[1].start - 0.5).abs() < 1e-9 && (held[1].end - 1.0).abs() < 1e-9);
        assert_eq!(held[2].note, 67);
    }

    #[test]
    fn garbage_is_rejected() {
        assert!(read_notes(b"RIFF....").is_err());
    }
}

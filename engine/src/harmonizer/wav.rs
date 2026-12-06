//! Reading WAV files of any common kind (PCM 16/24/32 bit, float 32/64, RIFF or RF64, any chunk
//! layout) and writing 24-bit ones. The recorder's own reader (`capture::wav::read_wav`) only
//! understands the header the looper writes; a harmonizer input may come from anywhere.

use std::path::Path;

use crate::capture::wav::WavWriter;

/// A decoded file: interleaved samples.
pub struct Audio {
    pub sample_rate: u32,
    pub channels: u16,
    pub samples: Vec<f32>,
}

impl Audio {
    pub fn frames(&self) -> usize {
        self.samples.len() / self.channels.max(1) as usize
    }

    /// Average of all channels.
    pub fn mono(&self) -> Vec<f32> {
        let c = self.channels.max(1) as usize;
        self.samples.chunks_exact(c).map(|f| f.iter().sum::<f32>() / c as f32).collect()
    }
}

pub fn read(path: &Path) -> Result<Audio, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    parse(&bytes).map_err(|e| format!("{}: {e}", path.display()))
}

pub fn parse(b: &[u8]) -> Result<Audio, String> {
    if b.len() < 12 || !(&b[0..4] == b"RIFF" || &b[0..4] == b"RF64") || &b[8..12] != b"WAVE" {
        return Err("not a WAV file".into());
    }
    let u16_at = |i: usize| u16::from_le_bytes([b[i], b[i + 1]]);
    let u32_at = |i: usize| u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]);
    let u64_at = |i: usize| u64::from_le_bytes(b[i..i + 8].try_into().unwrap());
    let mut pos = 12;
    let mut fmt: Option<(u16, u16, u32, u16)> = None;
    let mut ds64_data: Option<u64> = None;
    while pos + 8 <= b.len() {
        let id = &b[pos..pos + 4];
        let size = u32_at(pos + 4) as u64;
        let body = pos + 8;
        match id {
            b"ds64" if body + 16 <= b.len() => ds64_data = Some(u64_at(body + 8)),
            b"fmt " if body + 16 <= b.len() => {
                let mut format = u16_at(body);
                let channels = u16_at(body + 2);
                let rate = u32_at(body + 4);
                let bits = u16_at(body + 14);
                if format == 0xFFFE && size >= 40 {
                    format = u16_at(body + 24); // sub-format GUID starts with the format code
                }
                fmt = Some((format, channels, rate, bits));
            }
            b"data" => {
                let (format, channels, rate, bits) = fmt.ok_or("data chunk before fmt chunk")?;
                let size = if size == 0xFFFF_FFFF { ds64_data.unwrap_or(0) } else { size };
                let end = (body as u64 + size).min(b.len() as u64) as usize;
                let data = &b[body..end];
                let samples: Vec<f32> = match (format, bits) {
                    (1, 16) => data.chunks_exact(2).map(|c| i16::from_le_bytes([c[0], c[1]]) as f32 / 32768.0).collect(),
                    (1, 24) => data
                        .chunks_exact(3)
                        .map(|c| (i32::from_le_bytes([0, c[0], c[1], c[2]]) >> 8) as f32 / 8_388_608.0)
                        .collect(),
                    (1, 32) => data
                        .chunks_exact(4)
                        .map(|c| i32::from_le_bytes([c[0], c[1], c[2], c[3]]) as f32 / 2_147_483_648.0)
                        .collect(),
                    (3, 32) => data.chunks_exact(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect(),
                    (3, 64) => data
                        .chunks_exact(8)
                        .map(|c| f64::from_le_bytes(c.try_into().unwrap()) as f32)
                        .collect(),
                    _ => return Err(format!("unsupported WAV format {format} with {bits} bits")),
                };
                return Ok(Audio { sample_rate: rate, channels: channels.max(1), samples });
            }
            _ => {}
        }
        pos = body + size as usize + (size as usize & 1);
    }
    Err("no data chunk".into())
}

/// Write interleaved samples as 24-bit PCM (through the recorder's writer). Clips at ±1.
pub fn write(path: &Path, channels: u16, sample_rate: u32, samples: &[f32]) -> Result<(), String> {
    let err = |e: std::io::Error| format!("{}: {e}", path.display());
    let mut w = WavWriter::create(path, channels, sample_rate).map_err(err)?;
    for &s in samples {
        w.sample(s.clamp(-1.0, 1.0)).map_err(err)?;
    }
    w.finish().map_err(err)?;
    Ok(())
}

/// Interleave two channels.
pub fn interleave(l: &[f32], r: &[f32]) -> Vec<f32> {
    l.iter().zip(r).flat_map(|(a, b)| [*a, *b]).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_through_the_recorders_writer() {
        let dir = std::env::temp_dir().join(format!("harm-wav-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("t.wav");
        let x: Vec<f32> = (0..200).map(|i| (i as f32 * 0.05).sin() * 0.5).collect();
        write(&p, 2, 44_100, &x).unwrap();
        let a = read(&p).unwrap();
        assert_eq!((a.sample_rate, a.channels, a.samples.len()), (44_100, 2, 200));
        for (u, v) in a.samples.iter().zip(&x) {
            assert!((u - v).abs() < 1e-6);
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn sixteen_bit_with_extra_chunks() {
        let mut f = b"RIFF\0\0\0\0WAVE".to_vec();
        f.extend(b"LIST");
        f.extend(3u32.to_le_bytes());
        f.extend([1, 2, 3, 0]); // odd size + pad byte
        f.extend(b"fmt ");
        f.extend(16u32.to_le_bytes());
        f.extend(1u16.to_le_bytes());
        f.extend(1u16.to_le_bytes());
        f.extend(48_000u32.to_le_bytes());
        f.extend(96_000u32.to_le_bytes());
        f.extend(2u16.to_le_bytes());
        f.extend(16u16.to_le_bytes());
        f.extend(b"data");
        f.extend(4u32.to_le_bytes());
        f.extend(16384i16.to_le_bytes());
        f.extend((-32768i16).to_le_bytes());
        let a = parse(&f).unwrap();
        assert_eq!(a.samples, vec![0.5, -1.0]);
    }
}

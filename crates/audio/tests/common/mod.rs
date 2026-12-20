//! Small writers of sound files, so no fixture is committed for the formats we can write (design note 1 §10): WAVE
//! (integer 8/16/24/32, float 32, IMA ADPCM), AIFF, AIFF-C, AU and FLAC with verbatim subframes.

/// A deterministic test signal: integer samples of `bits` bits, frame-major, `channels` per frame.
pub fn signal(frames: usize, channels: usize, bits: u32) -> Vec<i32> {
    let max = (1_i64 << (bits - 1)) - 1;
    let mut x: u64 = 0x9E37_79B9_7F4A_7C15;
    (0..frames * channels)
        .map(|i| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            // A saw plus noise, inside the range.
            let saw = ((i / channels) % 200) as i64 * (max / 100) - max;
            let noise = (x % 1_000) as i64 - 500;
            (saw / 2 + noise).clamp(-max - 1, max) as i32
        })
        .collect()
}

/// The expected f32 of an integer sample.
pub fn as_f32(s: i32, bits: u32) -> f32 {
    (f64::from(s) / f64::from(1_u32 << (bits - 1))) as f32
}

fn le16(v: u16) -> [u8; 2] {
    v.to_le_bytes()
}
fn le32(v: u32) -> [u8; 4] {
    v.to_le_bytes()
}

/// A RIFF WAVE file of integer PCM (8 bits unsigned, others signed little endian) or float 32 (`float`).
pub fn wav(samples: &[i32], channels: u16, rate: u32, bits: u16) -> Vec<u8> {
    let bytes = usize::from(bits / 8);
    let mut data = Vec::with_capacity(samples.len() * bytes);
    for s in samples {
        match bits {
            8 => data.push((s + 128) as u8),
            16 => data.extend_from_slice(&(*s as i16).to_le_bytes()),
            24 => data.extend_from_slice(&s.to_le_bytes()[..3]),
            _ => data.extend_from_slice(&s.to_le_bytes()),
        }
    }
    riff(1, channels, rate, bits, &data, &[])
}

/// A RIFF WAVE file of f32 samples.
pub fn wav_f32(samples: &[f32], channels: u16, rate: u32) -> Vec<u8> {
    let data: Vec<u8> = samples.iter().flat_map(|s| s.to_le_bytes()).collect();
    riff(3, channels, rate, 32, &data, &[])
}

/// A RIFF WAVE with a format tag, a data chunk and optional extra fmt bytes.
pub fn riff(tag: u16, channels: u16, rate: u32, bits: u16, data: &[u8], fmt_extra: &[u8]) -> Vec<u8> {
    let block = channels * bits.div_ceil(8);
    let mut fmt = Vec::new();
    fmt.extend_from_slice(&le16(tag));
    fmt.extend_from_slice(&le16(channels));
    fmt.extend_from_slice(&le32(rate));
    fmt.extend_from_slice(&le32(rate * u32::from(block)));
    fmt.extend_from_slice(&le16(block));
    fmt.extend_from_slice(&le16(bits));
    fmt.extend_from_slice(fmt_extra);
    riff_chunks(&[(b"fmt ", &fmt), (b"data", data)])
}

/// A RIFF WAVE from chunks.
pub fn riff_chunks(chunks: &[(&[u8; 4], &[u8])]) -> Vec<u8> {
    let mut body = b"WAVE".to_vec();
    for (id, c) in chunks {
        body.extend_from_slice(*id);
        body.extend_from_slice(&le32(c.len() as u32));
        body.extend_from_slice(c);
        if c.len() % 2 == 1 {
            body.push(0);
        }
    }
    let mut out = b"RIFF".to_vec();
    out.extend_from_slice(&le32(body.len() as u32));
    out.extend(body);
    out
}

/// The 80-bit extended float of an AIFF sample rate.
fn extended(rate: u32) -> [u8; 10] {
    let mut out = [0_u8; 10];
    let lz = rate.leading_zeros();
    let exp = 16_383 + 31 - lz;
    out[0..2].copy_from_slice(&(exp as u16).to_be_bytes());
    let mant = u64::from(rate) << (32 + lz);
    out[2..10].copy_from_slice(&mant.to_be_bytes());
    out
}

/// An AIFF (or AIFF-C with `compression`) file of 16-bit big-endian samples (`sowt` writes little endian).
pub fn aiff(samples: &[i32], channels: u16, rate: u32, compression: Option<&[u8; 4]>) -> Vec<u8> {
    let frames = (samples.len() / usize::from(channels)) as u32;
    let mut comm = Vec::new();
    comm.extend_from_slice(&channels.to_be_bytes());
    comm.extend_from_slice(&frames.to_be_bytes());
    comm.extend_from_slice(&16_u16.to_be_bytes());
    comm.extend_from_slice(&extended(rate));
    let little = compression == Some(b"sowt");
    if let Some(c) = compression {
        comm.extend_from_slice(c);
        comm.extend_from_slice(&[0, 0]); // empty pascal string, padded
    }
    let mut ssnd = vec![0_u8; 8];
    for s in samples {
        let v = *s as i16;
        ssnd.extend_from_slice(&if little { v.to_le_bytes() } else { v.to_be_bytes() });
    }
    let mut body = if compression.is_some() { b"AIFC".to_vec() } else { b"AIFF".to_vec() };
    if compression.is_some() {
        body.extend_from_slice(b"FVER");
        body.extend_from_slice(&4_u32.to_be_bytes());
        body.extend_from_slice(&0xA280_5140_u32.to_be_bytes());
    }
    for (id, c) in [(b"COMM", &comm), (b"SSND", &ssnd)] {
        body.extend_from_slice(id);
        body.extend_from_slice(&(c.len() as u32).to_be_bytes());
        body.extend_from_slice(c);
        if c.len() % 2 == 1 {
            body.push(0);
        }
    }
    let mut out = b"FORM".to_vec();
    out.extend_from_slice(&(body.len() as u32).to_be_bytes());
    out.extend(body);
    out
}

/// An AU file: encoding 1 (µ-law bytes given as is) or 3 (16-bit linear).
pub fn au(encoding: u32, payload: &[u8], channels: u32, rate: u32) -> Vec<u8> {
    let mut out = b".snd".to_vec();
    for v in [24_u32, payload.len() as u32, encoding, rate, channels] {
        out.extend_from_slice(&v.to_be_bytes());
    }
    out.extend_from_slice(payload);
    out
}

/// Bits written most significant first.
struct Bits {
    out: Vec<u8>,
    acc: u64,
    n: u32,
}

impl Bits {
    fn new() -> Self {
        Self { out: Vec::new(), acc: 0, n: 0 }
    }
    fn put(&mut self, v: u64, bits: u32) {
        for i in (0..bits).rev() {
            self.acc = (self.acc << 1) | ((v >> i) & 1);
            self.n += 1;
            if self.n == 8 {
                self.out.push(self.acc as u8);
                self.acc = 0;
                self.n = 0;
            }
        }
    }
    fn align(&mut self) {
        while self.n != 0 {
            self.put(0, 1);
        }
    }
}

fn crc8(data: &[u8]) -> u8 {
    let mut crc = 0_u8;
    for b in data {
        crc ^= b;
        for _ in 0..8 {
            crc = if crc & 0x80 != 0 { (crc << 1) ^ 0x07 } else { crc << 1 };
        }
    }
    crc
}

fn crc16(data: &[u8]) -> u16 {
    let mut crc = 0_u16;
    for b in data {
        crc ^= u16::from(*b) << 8;
        for _ in 0..8 {
            crc = if crc & 0x8000 != 0 { (crc << 1) ^ 0x8005 } else { crc << 1 };
        }
    }
    crc
}

/// A FLAC file of 16-bit samples in verbatim subframes, blocks of 1,024 frames.
pub fn flac(samples: &[i32], channels: u16, rate: u32) -> Vec<u8> {
    let c = usize::from(channels);
    let frames = samples.len() / c;
    let block = 1_024_usize;
    let mut out = b"fLaC".to_vec();
    let mut si = Bits::new();
    si.put(block as u64, 16);
    si.put(block as u64, 16);
    si.put(0, 24);
    si.put(0, 24);
    si.put(u64::from(rate), 20);
    si.put(u64::from(channels - 1), 3);
    si.put(15, 5);
    si.put(frames as u64, 36);
    si.put(0, 64);
    si.put(0, 64);
    out.push(0x80); // last metadata block, STREAMINFO
    out.extend_from_slice(&(si.out.len() as u32).to_be_bytes()[1..]);
    out.extend(si.out);
    for (n, start) in (0..frames).step_by(block).enumerate() {
        let len = block.min(frames - start);
        let mut h = Bits::new();
        h.put(0xFFF8, 16);
        h.put(0b0111, 4); // block size: 16 bits at the end of the header
        h.put(0b0000, 4); // rate from STREAMINFO
        h.put(u64::from(channels - 1), 4);
        h.put(0b100, 3); // 16 bits per sample
        h.put(0, 1);
        // Frame number in the UTF-8-like code (all test files stay below 128 frames of blocks or use two bytes).
        if n < 0x80 {
            h.put(n as u64, 8);
        } else {
            h.put(0xC0 | (n as u64 >> 6), 8);
            h.put(0x80 | (n as u64 & 0x3F), 8);
        }
        h.put((len - 1) as u64, 16);
        let crc = crc8(&h.out);
        h.put(u64::from(crc), 8);
        for ch in 0..c {
            h.put(0, 1);
            h.put(0b000001, 6);
            h.put(0, 1);
            for f in start..start + len {
                h.put(u64::from(samples[f * c + ch] as u16), 16);
            }
        }
        h.align();
        let crc = crc16(&h.out);
        h.put(u64::from(crc), 16);
        out.extend(h.out);
    }
    out
}

/// IMA ADPCM step table.
const STEPS: [i32; 89] = [
    7, 8, 9, 10, 11, 12, 13, 14, 16, 17, 19, 21, 23, 25, 28, 31, 34, 37, 41, 45, 50, 55, 60, 66, 73, 80, 88, 97, 107,
    118, 130, 143, 157, 173, 190, 209, 230, 253, 279, 307, 337, 371, 408, 449, 494, 544, 598, 658, 724, 796, 876, 963,
    1060, 1166, 1282, 1411, 1552, 1707, 1878, 2066, 2272, 2499, 2749, 3024, 3327, 3660, 4026, 4428, 4871, 5358, 5894,
    6484, 7132, 7845, 8630, 9493, 10442, 11487, 12635, 13899, 15289, 16818, 18500, 20350, 22385, 24623, 27086, 29794,
    32767,
];
const INDEX: [i32; 8] = [-1, -1, -1, -1, 2, 4, 6, 8];

/// A mono IMA ADPCM WAVE (blocks of 1,017 samples, 512 bytes); answers the file and the samples a decoder yields.
pub fn wav_ima_adpcm(samples: &[i32], rate: u32) -> (Vec<u8>, Vec<i32>) {
    let per_block = 1_017_usize;
    let mut data = Vec::new();
    let mut decoded = Vec::new();
    for chunk in samples.chunks(per_block) {
        let (mut pred, mut index) = (chunk[0], 0_i32);
        data.extend_from_slice(&(pred as i16).to_le_bytes());
        data.push(0);
        data.push(0);
        decoded.push(pred);
        let mut nibbles = Vec::new();
        for s in &chunk[1..] {
            let step = STEPS[index as usize];
            let diff = s - pred;
            let mut code = if diff < 0 { 8 } else { 0 };
            // The magnitude d (0-7) whose reconstruction ((2d + 1)·step) >> 3 is nearest below |diff|.
            let mag = ((diff.abs() * 4) / step).min(7);
            code |= mag;
            let delta = ((2 * mag + 1) * step) >> 3;
            pred = if code & 8 != 0 { pred - delta } else { pred + delta }.clamp(-32_768, 32_767);
            index = (index + INDEX[(code & 7) as usize]).clamp(0, 88);
            decoded.push(pred);
            nibbles.push(code as u8);
        }
        nibbles.resize(per_block - 1, 0);
        for pair in nibbles.chunks(2) {
            data.push(pair[0] | (pair.get(1).copied().unwrap_or(0) << 4));
        }
    }
    let extra = [2_u8, 0, (per_block & 0xFF) as u8, (per_block >> 8) as u8];
    let block = 512_u16;
    let mut fmt = Vec::new();
    fmt.extend_from_slice(&le16(0x11));
    fmt.extend_from_slice(&le16(1));
    fmt.extend_from_slice(&le32(rate));
    fmt.extend_from_slice(&le32(rate * 256 / 505));
    fmt.extend_from_slice(&le16(block));
    fmt.extend_from_slice(&le16(4));
    fmt.extend_from_slice(&extra);
    let mut fact = Vec::new();
    fact.extend_from_slice(&le32(samples.len() as u32));
    (riff_chunks(&[(b"fmt ", &fmt), (b"fact", &fact), (b"data", &data)]), decoded)
}

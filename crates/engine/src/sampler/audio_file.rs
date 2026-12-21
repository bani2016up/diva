//! sfizz may keep a region even when its sample decodes only partially.
//! Verify SFZ samples and prepare standalone recordings off the audio thread.
mod flac;

use super::Layout;
use std::fs::File;
use std::io::{self, BufReader, Read, Seek, SeekFrom};
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RecordingInfo {
    pub sample_rate: u32,
    pub frames: u64,
    pub layout: Layout,
}

const CHUNK: usize = 4096;
type Sink<'a> = &'a mut dyn FnMut(&[[f32; 2]]);

/// Validate a complete recording on a worker, with memory use independent of duration.
pub fn inspect_recording(path: &Path) -> io::Result<RecordingInfo> {
    read_recording(path, File::open(path)?, None)
}

/// Read native-rate frames in chunks of at most 4,096. Mono is duplicated to stereo.
/// Discard the candidate if decoding fails, including after any successfully read chunks.
pub fn decode_recording(
    path: &Path,
    mut output: impl FnMut(&[[f32; 2]]),
) -> io::Result<RecordingInfo> {
    read_recording(path, File::open(path)?, Some(&mut output))
}

/// Decode the exact file verified against its project manifest. As with
/// `decode_recording`, discard the output if any part of preparation fails.
pub fn decode_verified_recording(
    asset: &diva_domain::Asset,
    path: &Path,
    mut output: impl FnMut(&[[f32; 2]]),
) -> io::Result<RecordingInfo> {
    crate::with_verified_asset(asset, path, |file| {
        read_recording(path, file.try_clone()?, Some(&mut output))
    })
}

pub(crate) fn read_recording(
    path: &Path,
    file: File,
    output: Option<Sink<'_>>,
) -> io::Result<RecordingInfo> {
    let ext = path.extension().ok_or_else(invalid)?;
    if ext.eq_ignore_ascii_case("wav") {
        wave(file, WaveUse::Recording)?.read(output)
    } else if ext.eq_ignore_ascii_case("flac") {
        flac(file, output)
    } else {
        Err(invalid())
    }
}

pub(super) fn channels(path: &Path) -> io::Result<u16> {
    let file = File::open(path)?;
    if path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("flac"))
    {
        flac::sfz_channels(file)
    } else {
        Ok(wave(file, WaveUse::Sfz)?.format.channels)
    }
}

fn invalid() -> io::Error {
    io::ErrorKind::InvalidData.into()
}

fn flac(file: File, mut output: Option<Sink<'_>>) -> io::Result<RecordingInfo> {
    let mut decoder = claxon::FlacReader::new(file).map_err(|_| invalid())?;
    let info = decoder.streaminfo();
    if !(1..=2).contains(&info.channels) || !(4..=32).contains(&info.bits_per_sample) {
        return Err(invalid());
    }
    let scale = 1. / (1_u32 << (info.bits_per_sample - 1)) as f32;
    let mut frames = flac::Frames::new(&mut decoder);
    let mut buffer = [[0.; 2]; CHUNK];
    let mut data = Vec::new();
    while let Some(block) = frames.next(data)? {
        if let Some(emit) = &mut output {
            let left = block.channel(0);
            let right = block.channel(info.channels - 1);
            for (l, r) in left.chunks(CHUNK).zip(right.chunks(CHUNK)) {
                for (frame, (&a, &b)) in buffer.iter_mut().zip(l.iter().zip(r)) {
                    *frame = [a as f32 * scale, b as f32 * scale];
                }
                emit(&buffer[..l.len()]);
            }
        }
        data = block.into_buffer();
    }
    Ok(RecordingInfo {
        sample_rate: info.sample_rate,
        frames: frames.samples,
        layout: if info.channels == 1 {
            Layout::Mono
        } else {
            Layout::Stereo
        },
    })
}

struct WaveFormat {
    channels: u16,
    rate: u32,
    block: u16,
    encoding: u16,
    bits: u16,
}

struct Wave {
    reader: BufReader<File>,
    format: WaveFormat,
    data_start: u64,
    frames: u64,
}

impl Wave {
    fn read(mut self, mut output: Option<Sink<'_>>) -> io::Result<RecordingInfo> {
        let fmt = &self.format;
        // SFZ playback also supports A-law and μ-law through sfizz.
        if !matches!(fmt.encoding, 1 | 3) {
            return Err(invalid());
        }
        let info = RecordingInfo {
            sample_rate: fmt.rate,
            frames: self.frames,
            layout: if fmt.channels == 1 {
                Layout::Mono
            } else {
                Layout::Stereo
            },
        };
        // Any aligned PCM bit pattern is finite. Float recordings need a complete scan.
        if output.is_none() && fmt.encoding == 1 {
            return Ok(info);
        }
        let stride = usize::from(fmt.block);
        let width = usize::from(fmt.bits / 8);
        let mut bytes = vec![0; CHUNK * stride];
        let mut buffer = [[0.; 2]; CHUNK];
        self.reader.seek(SeekFrom::Start(self.data_start))?;
        let mut remaining = self.frames;
        while remaining != 0 {
            let count = remaining.min(CHUNK as u64) as usize;
            let data = &mut bytes[..count * stride];
            self.reader.read_exact(data)?;
            for (frame, raw) in buffer.iter_mut().zip(data.chunks_exact(stride)) {
                let left = fmt.sample(&raw[..width])?;
                let right = if fmt.channels == 1 {
                    left
                } else {
                    fmt.sample(&raw[width..])?
                };
                *frame = [left, right];
            }
            if let Some(emit) = &mut output {
                emit(&buffer[..count]);
            }
            remaining -= count as u64;
        }
        Ok(info)
    }
}

impl WaveFormat {
    fn sample(&self, bytes: &[u8]) -> io::Result<f32> {
        let sample = match (self.encoding, bytes.len()) {
            (1, 1) => (f32::from(bytes[0]) - 128.) / 128.,
            (1, 2) => f32::from(i16::from_le_bytes(bytes.try_into().unwrap())) / 32768.,
            (1, 3) => i32::from_le_bytes([0, bytes[0], bytes[1], bytes[2]]) as f32 / 2147483648.,
            (1, 4) => i32::from_le_bytes(bytes.try_into().unwrap()) as f32 / 2147483648.,
            (3, 4) => f32::from_le_bytes(bytes.try_into().unwrap()),
            (3, 8) => f64::from_le_bytes(bytes.try_into().unwrap()) as f32,
            _ => return Err(invalid()),
        };
        sample.is_finite().then_some(sample).ok_or_else(invalid)
    }
}

enum WaveUse {
    Sfz,
    Recording,
}

fn wave(file: File, usage: WaveUse) -> io::Result<Wave> {
    let file_len = file.metadata()?.len();
    let mut reader = BufReader::new(file);
    let mut header = [0; 12];
    reader.read_exact(&mut header)?;
    let end = 8 + u64::from(u32::from_le_bytes(header[4..8].try_into().unwrap()));
    if &header[..4] != b"RIFF" || &header[8..] != b"WAVE" || end > file_len {
        return Err(invalid());
    }
    let mut format = None;
    let mut data_start = 0;
    let mut data_len = 0;
    while reader.stream_position()? + 8 <= end {
        let mut chunk = [0; 8];
        reader.read_exact(&mut chunk)?;
        let len = u64::from(u32::from_le_bytes(chunk[4..].try_into().unwrap()));
        let next = reader.stream_position()? + len;
        if next > end {
            return Err(invalid());
        }
        match &chunk[..4] {
            b"fmt " if format.is_none() && len >= 16 => {
                format = Some(wave_format(&mut reader, len)?)
            }
            b"data" if format.is_some() && data_len == 0 && len > 0 => {
                data_start = next - len;
                data_len = len;
            }
            b"fmt " | b"data" => return Err(invalid()),
            _ => (),
        }
        reader.seek(SeekFrom::Start(next + len % 2))?;
    }
    // SFZ preflight historically ignores a tail shorter than a chunk header.
    if matches!(usage, WaveUse::Recording) && reader.stream_position()? < end {
        return Err(invalid());
    }
    let format = format.ok_or_else(invalid)?;
    let stride = u64::from(format.block);
    if stride == 0 || data_len == 0 || !data_len.is_multiple_of(stride) {
        return Err(invalid());
    }
    Ok(Wave {
        reader,
        format,
        data_start,
        frames: data_len / stride,
    })
}

fn wave_format(reader: &mut impl Read, len: u64) -> io::Result<WaveFormat> {
    let mut fmt = [0; 16];
    reader.read_exact(&mut fmt)?;
    let word = |i: usize| u16::from_le_bytes([fmt[i], fmt[i + 1]]);
    let mut encoding = word(0);
    let channels = word(2);
    let rate = u32::from_le_bytes(fmt[4..8].try_into().unwrap());
    let bytes_per_second = u32::from_le_bytes(fmt[8..12].try_into().unwrap());
    let block = word(12);
    let bits = word(14);
    if encoding == 0xfffe {
        // WAVEFORMATEXTENSIBLE encodes the PCM or float subtype in a GUID.
        if len < 40 {
            return Err(invalid());
        }
        let mut extension = [0; 24];
        reader.read_exact(&mut extension)?;
        let used = u16::from_le_bytes([extension[2], extension[3]]);
        if extension[..2] != [22, 0]
            || used > bits
            || extension[10..] != [0, 0, 0, 0, 16, 0, 128, 0, 0, 170, 0, 56, 155, 113]
        {
            return Err(invalid());
        }
        encoding = u16::from_le_bytes([extension[8], extension[9]]);
    }
    let supported = matches!(
        (encoding, bits),
        (1, 8 | 16 | 24 | 32) | (3, 32 | 64) | (6 | 7, 8)
    );
    if !supported
        || !(1..=2).contains(&channels)
        || rate == 0
        || block != channels * (bits / 8)
        || rate.checked_mul(u32::from(block)) != Some(bytes_per_second)
    {
        return Err(invalid());
    }
    Ok(WaveFormat {
        channels,
        rate,
        block,
        encoding,
        bits,
    })
}

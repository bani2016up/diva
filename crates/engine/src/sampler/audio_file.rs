//! sfizz may keep a region even when its sample decodes only partially.
//! Verify the samples off the audio thread before a patch switch is allowed.
use std::fs::File;
use std::io::{self, BufReader, Read, Seek, SeekFrom};
use std::path::Path;

pub(super) fn channels(path: &Path) -> io::Result<u16> {
    let file = File::open(path)?;
    if path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("flac"))
    {
        flac(file)
    } else {
        wave(file)
    }
}

fn invalid() -> io::Error {
    io::ErrorKind::InvalidData.into()
}

fn flac(file: File) -> io::Result<u16> {
    let mut decoder = claxon::FlacReader::new(file).map_err(|_| invalid())?;
    let info = decoder.streaminfo();
    let mut frames = decoder.blocks();
    let mut data = Vec::new();
    let mut decoded = 0u64;
    while let Some(block) = frames.read_next_or_eof(data).map_err(|_| invalid())? {
        decoded += u64::from(block.duration());
        data = block.into_buffer();
    }
    if decoded == 0 || info.samples.is_some_and(|n| n != decoded) {
        return Err(invalid());
    }
    Ok(info.channels as u16)
}

fn wave(file: File) -> io::Result<u16> {
    let file_len = file.metadata()?.len();
    let mut reader = BufReader::new(file);
    let mut header = [0; 12];
    reader.read_exact(&mut header)?;
    let end = 8 + u64::from(u32::from_le_bytes(header[4..8].try_into().unwrap()));
    if &header[..4] != b"RIFF" || &header[8..] != b"WAVE" || end > file_len {
        return Err(invalid());
    }
    let mut format = None;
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
            b"data" if format.is_some() && data_len == 0 && len > 0 => data_len = len,
            b"fmt " | b"data" => return Err(invalid()),
            _ => (),
        }
        reader.seek(SeekFrom::Start(next + len % 2))?;
    }
    let (channels, block) = format.ok_or_else(invalid)?;
    if block == 0 || data_len == 0 || !data_len.is_multiple_of(u64::from(block)) {
        return Err(invalid());
    }
    Ok(channels)
}

fn wave_format(reader: &mut impl Read, len: u64) -> io::Result<(u16, u16)> {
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
    Ok((channels, block))
}

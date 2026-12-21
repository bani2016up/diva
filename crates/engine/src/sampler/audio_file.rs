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
            b"fmt " if len >= 16 => {
                let mut fmt = [0; 16];
                reader.read_exact(&mut fmt)?;
                let channels = u16::from_le_bytes([fmt[2], fmt[3]]);
                let block = u16::from_le_bytes([fmt[12], fmt[13]]);
                format = Some((channels, block));
            }
            b"data" => data_len = len,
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

//! Claxon checks the frame CRCs but drops the rate, bit depth and blocking
//! strategy from the decoded Block. Retain the header during that same read.
use super::{File, invalid, io};
use claxon::{
    FlacReader,
    frame::{Block, FrameReader},
    input::{BufferedReader, ReadBytes},
    metadata::StreamInfo,
};
use md5::{Digest, Md5};

// Keep the SFZ preflight contract. sfizz plays the sample independently and
// accepts some streams that cannot satisfy the standalone recording checks.
pub(super) fn sfz_channels(file: File) -> io::Result<u16> {
    let mut decoder = FlacReader::new(file).map_err(|_| invalid())?;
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

pub(super) struct Frames<'a> {
    input: &'a mut BufferedReader<File>,
    info: StreamInfo,
    pcm_digest: Option<Md5>,
    index: u64,
    pub samples: u64,
    short: bool,
}

impl<'a> Frames<'a> {
    pub fn new(decoder: &'a mut FlacReader<File>) -> Self {
        let info = decoder.streaminfo();
        Self {
            pcm_digest: (info.md5sum != [0; 16]).then(Md5::new),
            info,
            input: decoder.blocks().into_inner(),
            index: 0,
            samples: 0,
            short: false,
        }
    }

    pub fn next(&mut self, data: Vec<i32>) -> io::Result<Option<Block>> {
        let mut frame = Frame {
            input: self.input,
            header: [0; 16],
            bytes: 0,
        };
        let block = FrameReader::new(&mut frame)
            .read_next_or_eof(data)
            .map_err(|_| invalid())?;
        let Some(block) = block else {
            if frame.bytes != 0
                || self.samples == 0
                || self.info.samples.is_some_and(|n| n != self.samples)
                || self
                    .pcm_digest
                    .take()
                    .is_some_and(|md5| md5.finalize()[..] != self.info.md5sum)
            {
                return Err(invalid());
            }
            return Ok(None);
        };

        let variable = frame.header[1] & 1 != 0;
        // A variable stream encodes the first sample. For fixed blocks Claxon
        // multiplies the frame number by this block's duration, even on a short tail.
        let expected = if variable {
            self.samples
        } else {
            self.index * u64::from(block.duration())
        };
        let info = &self.info;
        if self.short
            || variable != (info.min_block_size != info.max_block_size)
            || block.time() != expected
            || block.channels() != info.channels
            || block.duration() > u32::from(info.max_block_size)
            || info
                .min_frame_size
                .is_some_and(|n| frame.bytes < n as usize)
            || info
                .max_frame_size
                .is_some_and(|n| frame.bytes > n as usize)
            || frame.sample_rate(info.sample_rate)? != info.sample_rate
            || frame.bit_depth() != info.bits_per_sample
        {
            return Err(invalid());
        }
        // Stereo reconstruction can exceed the encoded bit depth even with
        // valid CRCs. Check before narrowing samples for the optional digest.
        let shift = i32::BITS - info.bits_per_sample;
        let range = (i32::MIN >> shift)..=(i32::MAX >> shift);
        for channel in 0..block.channels() {
            if !block
                .channel(channel)
                .iter()
                .all(|value| range.contains(value))
            {
                return Err(invalid());
            }
        }
        if let Some(md5) = &mut self.pcm_digest {
            update_pcm_digest(md5, &block, info.bits_per_sample);
        }
        self.short = block.duration() < u32::from(info.min_block_size);
        self.index += 1;
        self.samples += u64::from(block.duration());
        Ok(Some(block))
    }
}

// RFC 9639 §8.2 hashes the original signed samples before scaling or mono
// duplication. Interleave channels and sign-extend to the next whole byte.
fn update_pcm_digest(digest: &mut Md5, block: &Block, bits: u32) {
    let width = bits.div_ceil(8) as usize;
    let mut bytes = [0; 4096];
    let mut used = 0;
    for frame in 0..block.duration() {
        for channel in 0..block.channels() {
            if used + width > bytes.len() {
                digest.update(&bytes[..used]);
                used = 0;
            }
            let sample = block.sample(channel, frame).to_le_bytes();
            bytes[used..used + width].copy_from_slice(&sample[..width]);
            used += width;
        }
    }
    digest.update(&bytes[..used]);
}

struct Frame<'a> {
    input: &'a mut BufferedReader<File>,
    header: [u8; 16],
    bytes: usize,
}

impl Frame<'_> {
    // RFC 9639 §§9.1.2–9.1.7. Claxon has already parsed and checked the full header.
    fn bit_depth(&self) -> u32 {
        [0, 8, 12, 0, 16, 20, 24, 32][usize::from((self.header[3] >> 1) & 7)]
    }

    fn sample_rate(&self, stream_rate: u32) -> io::Result<u32> {
        let code = self.header[2] & 15;
        let rates = [
            stream_rate,
            88_200,
            176_400,
            192_000,
            8_000,
            16_000,
            22_050,
            24_000,
            32_000,
            44_100,
            48_000,
            96_000,
        ];
        if let Some(&rate) = rates.get(usize::from(code)) {
            return Ok(rate);
        }
        // An explicit rate follows the coded number and any extra block size bytes.
        let number = self.header[4].leading_ones().max(1) as usize;
        let block_size = match self.header[2] >> 4 {
            6 => 1,
            7 => 2,
            _ => 0,
        };
        let offset = 4 + number + block_size;
        let value = u16::from_be_bytes([self.header[offset], self.header[offset + 1]]);
        match code {
            12 => Ok(u32::from(self.header[offset]) * 1000),
            13 => Ok(u32::from(value)),
            14 => Ok(u32::from(value) * 10),
            _ => Err(invalid()),
        }
    }

    fn record(&mut self, byte: u8) -> u8 {
        if let Some(slot) = self.header.get_mut(self.bytes) {
            *slot = byte;
        }
        self.bytes += 1;
        byte
    }
}

impl ReadBytes for Frame<'_> {
    fn read_u8(&mut self) -> io::Result<u8> {
        let byte = self.input.read_u8()?;
        Ok(self.record(byte))
    }

    fn read_u8_or_eof(&mut self) -> io::Result<Option<u8>> {
        Ok(self.input.read_u8_or_eof()?.map(|byte| self.record(byte)))
    }

    fn read_into(&mut self, data: &mut [u8]) -> io::Result<()> {
        for byte in data {
            *byte = self.read_u8()?;
        }
        Ok(())
    }

    fn skip(&mut self, amount: u32) -> io::Result<()> {
        for _ in 0..amount {
            self.read_u8()?;
        }
        Ok(())
    }
}

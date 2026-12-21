use crate::{Result, StorageError};
use std::io::Write;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WaveFormat {
    Pcm16,
    Pcm24,
    Float32,
}

impl WaveFormat {
    pub fn bits(self) -> u16 {
        match self {
            Self::Pcm16 => 16,
            Self::Pcm24 => 24,
            Self::Float32 => 32,
        }
    }

    fn frame_bytes(self) -> u16 {
        2 * self.bits() / 8
    }

    /// Validate RIFF chunk capacity before creating a file or preparing a sampler.
    pub(crate) fn header(self, frames: u64, rate: u32) -> Result<Vec<u8>> {
        let float = self == Self::Float32;
        let frame_bytes = self.frame_bytes();
        let data = frames
            .checked_mul(u64::from(frame_bytes))
            .and_then(|n| u32::try_from(n).ok())
            .ok_or(StorageError::TooLarge)?;
        let riff = data
            .checked_add(if float { 50 } else { 36 })
            .ok_or(StorageError::TooLarge)?;
        let mut bytes = Vec::with_capacity(58);
        bytes.extend(b"RIFF");
        bytes.extend(riff.to_le_bytes());
        bytes.extend(b"WAVEfmt ");
        bytes.extend(if float { 18u32 } else { 16u32 }.to_le_bytes());
        bytes.extend(if float { 3u16 } else { 1u16 }.to_le_bytes());
        bytes.extend(2u16.to_le_bytes());
        bytes.extend(rate.to_le_bytes());
        bytes.extend((rate * u32::from(frame_bytes)).to_le_bytes());
        bytes.extend(frame_bytes.to_le_bytes());
        bytes.extend(self.bits().to_le_bytes());
        if float {
            bytes.extend(0u16.to_le_bytes());
            bytes.extend(b"fact");
            bytes.extend(4u32.to_le_bytes());
            bytes.extend((frames as u32).to_le_bytes());
        }
        bytes.extend(b"data");
        bytes.extend(data.to_le_bytes());
        Ok(bytes)
    }

    pub(crate) fn write(
        self,
        file: &mut impl Write,
        bytes: &mut Vec<u8>,
        values: impl Iterator<Item = f32>,
    ) -> Result<()> {
        bytes.clear();
        for value in values {
            if !value.is_finite() {
                return Err(StorageError::Invalid(
                    "The renderer produced a nonfinite sample",
                ));
            }
            match self {
                Self::Float32 => bytes.extend(value.to_le_bytes()),
                Self::Pcm16 => bytes.extend(((value * 32768.).round() as i16).to_le_bytes()),
                Self::Pcm24 => {
                    let pcm = (value * 8_388_608.).round().clamp(-8_388_608., 8_388_607.) as i32;
                    bytes.extend(&pcm.to_le_bytes()[..3]);
                }
            }
        }
        file.write_all(bytes)?;
        Ok(())
    }
}

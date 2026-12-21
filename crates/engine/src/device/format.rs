use crate::{DeviceInfo, DeviceSettings, EngineError};
use cpal::SampleFormat;
use std::ops::RangeInclusive;

#[derive(Clone)]
pub(super) struct Format {
    pub channels: u16,
    pub rates: RangeInclusive<u32>,
    pub buffers: Option<RangeInclusive<u32>>,
    pub format: SampleFormat,
}

#[derive(Clone)]
pub(super) struct Endpoint {
    pub id: String,
    pub name: String,
    pub rate: u32,
    pub formats: Vec<Format>,
}

pub(super) struct Selection {
    pub info: DeviceInfo,
    pub format: SampleFormat,
}

impl Endpoint {
    pub fn select(&self, settings: &DeviceSettings) -> Result<Selection, EngineError> {
        let rate = if settings.rate == 0 {
            self.rate
        } else {
            settings.rate
        };
        let pair_end = u32::from(settings.first_channel) + 2;
        let mut rates = Vec::new();
        for candidate in &self.formats {
            if !matches!(candidate.format, SampleFormat::F32 | SampleFormat::I16)
                || u32::from(candidate.channels) < pair_end
            {
                continue;
            }
            rates.extend(
                [
                    *candidate.rates.start(),
                    44_100,
                    48_000,
                    88_200,
                    96_000,
                    176_400,
                    192_000,
                    self.rate,
                    *candidate.rates.end(),
                ]
                .into_iter()
                .filter(|r| (8_000..=384_000).contains(r) && candidate.rates.contains(r)),
            );
        }
        rates.sort_unstable();
        rates.dedup();
        let best = self
            .formats
            .iter()
            .filter(|f| {
                (8_000..=384_000).contains(&rate)
                    && f.rates.contains(&rate)
                    && u32::from(f.channels) >= pair_end
                    && matches!(f.format, SampleFormat::F32 | SampleFormat::I16)
                    && (settings.buffer == 0
                        || f.buffers
                            .as_ref()
                            .is_none_or(|r| r.contains(&settings.buffer)))
            })
            .max_by_key(|f| (f.channels, f.format == SampleFormat::F32));
        let Some(format) = best else {
            let channels = self.formats.iter().map(|f| f.channels).max().unwrap_or(0);
            let unit = if channels == 1 { "channel" } else { "channels" };
            let buffers = self
                .formats
                .iter()
                .find_map(|f| f.buffers.as_ref())
                .map_or_else(
                    || "host default".to_string(),
                    |r| format!("{}–{} frames", r.start(), r.end()),
                );
            return Err(EngineError::Device(format!(
                "{} supports {channels} output {unit}. Available rates for this pair in Hz {rates:?}. Buffer {buffers}.",
                self.name
            )));
        };
        Ok(Selection {
            info: DeviceInfo {
                id: self.id.clone(),
                name: self.name.clone(),
                channels: format.channels,
                first_channel: settings.first_channel,
                rate,
                rates,
                buffer: settings.buffer,
                format: format.format.to_string(),
            },
            format: format.format,
        })
    }
}

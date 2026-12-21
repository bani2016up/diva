//! CPAL 0.18.2 exposes Core Audio output as interleaved F32 or I16.
//! Only the System Default mode uses a device handle that can follow reroutes.
use super::{Backend, Endpoint, Format, Output, Selection, missing};
use crate::{DeviceInfo, DeviceSettings, EngineError};
use cpal::{
    BufferSize, Device, FromSample, SampleFormat, SizedSample, Stream, StreamConfig,
    SupportedBufferSize,
    traits::{DeviceTrait, HostTrait, StreamTrait},
};
use std::ops::RangeInclusive;
use std::sync::Arc;
use std::time::Duration;

pub(super) struct CoreAudio;

fn failed(error: cpal::Error) -> EngineError {
    EngineError::Device(error.to_string())
}

fn find(choice: Option<&str>) -> Result<Device, EngineError> {
    let host = cpal::default_host();
    let found = match choice {
        Some(id) => host
            .output_devices()
            .map_err(failed)?
            .find(|device| device.id().is_ok_and(|value| value.to_string() == id)),
        None => host.default_output_device(),
    };
    found.ok_or_else(|| missing(choice))
}

fn buffers(size: &SupportedBufferSize) -> Option<RangeInclusive<u32>> {
    match *size {
        SupportedBufferSize::Range { min, max } => Some(min..=max),
        SupportedBufferSize::Unknown => None,
    }
}

fn describe(device: Device) -> Result<Endpoint, EngineError> {
    let id = device.id().map_err(failed)?.to_string();
    let name = device.description().map_err(failed)?.name().to_owned();
    let native = device.default_output_config().map_err(failed)?;
    let rate = native.sample_rate();
    let mut formats = vec![Format {
        channels: native.channels(),
        rates: rate..=rate,
        buffers: buffers(native.buffer_size()),
        format: native.sample_format(),
    }];
    if let Ok(available) = device.supported_output_configs() {
        formats.extend(available.map(|format| Format {
            channels: format.channels(),
            rates: format.min_sample_rate()..=format.max_sample_rate(),
            buffers: buffers(format.buffer_size()),
            format: format.sample_format(),
        }));
    }
    Ok(Endpoint {
        id,
        name,
        rate,
        formats,
    })
}

pub fn list_devices() -> Result<Vec<DeviceInfo>, EngineError> {
    let host = cpal::default_host();
    let devices = host.output_devices().map_err(failed)?;
    // A disconnected or mono-only endpoint must not hide another usable device.
    Ok(devices
        .filter_map(|device| describe(device).ok())
        .filter_map(|endpoint| {
            endpoint
                .select(&DeviceSettings::default())
                .ok()
                .map(|s| s.info)
        })
        .collect())
}

fn build<T: SizedSample + FromSample<f32>>(
    device: Device,
    config: StreamConfig,
    mut output: Output,
) -> Result<Stream, EngineError> {
    let events = Arc::clone(&output.events);
    device
        .build_output_stream::<T, _, _>(
            config,
            move |data, _| output.render(data),
            move |error| events.notify(error.kind()),
            Some(Duration::from_secs(2)),
        )
        .map_err(failed)
}

impl Backend for CoreAudio {
    type Stream = Stream;

    fn resolve(&mut self, choice: Option<&str>) -> Result<Endpoint, EngineError> {
        describe(find(choice)?)
    }

    fn open(
        &mut self,
        settings: &DeviceSettings,
        chosen: &Selection,
        output: Output,
    ) -> Result<Stream, EngineError> {
        let device = find(settings.id.as_deref())?;
        if device.id().map_err(failed)?.to_string() != chosen.info.id {
            return Err(missing(settings.id.as_deref()));
        }
        let config = StreamConfig {
            sample_rate: chosen.info.rate,
            channels: chosen.info.channels,
            buffer_size: if settings.buffer == 0 {
                BufferSize::Default
            } else {
                BufferSize::Fixed(settings.buffer)
            },
        };
        match chosen.format {
            SampleFormat::F32 => build::<f32>(device, config, output),
            SampleFormat::I16 => build::<i16>(device, config, output),
            _ => Err(EngineError::Device("Choose a PCM stereo output.".into())),
        }
    }

    fn start(&mut self, stream: &mut Stream) -> Result<(), EngineError> {
        stream.play().map_err(failed)
    }
}

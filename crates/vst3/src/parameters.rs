//! Translate controller metadata and exact ParamIDs into host-owned input queues.
use crate::{Fault, module::check};
use diva_domain::VstParameter;
use std::{
    collections::BTreeMap,
    ptr,
    sync::{
        Arc,
        atomic::{AtomicU32, AtomicU64, AtomicUsize, Ordering::Relaxed},
    },
};
use vst3::{ComWrapper, Steinberg::Vst::*, Steinberg::*};

pub(crate) const MAX_PARAMETERS: usize = 4096;

/// Normalized value for one exact VST3 parameter at a block-relative frame.
#[derive(Clone, Copy, Debug)]
pub struct ParameterPoint {
    pub id: u32,
    pub offset: usize,
    pub value: f64,
}

fn wide(chars: &String128) -> String {
    String::from_utf16_lossy(&chars[..chars.iter().position(|&ch| ch == 0).unwrap_or(chars.len())])
}

pub(super) fn inventory(
    controller: &vst3::ComPtr<IEditController>,
) -> Result<BTreeMap<u32, VstParameter>, String> {
    use ParameterInfo_::ParameterFlags_::*;
    let count = unsafe { controller.getParameterCount() };
    if !(0..=MAX_PARAMETERS as i32).contains(&count) {
        return Err(format!("Unsupported VST3 parameter count {count}"));
    }
    let mut result = BTreeMap::new();
    for index in 0..count {
        let mut info: ParameterInfo = unsafe { std::mem::zeroed() };
        check(
            unsafe { controller.getParameterInfo(index, &mut info) },
            "controller.getParameterInfo",
        )?;
        if info.flags & (kIsHidden | kIsReadOnly) != 0 {
            continue;
        }
        let value = unsafe { controller.getParamNormalized(info.id) };
        if !(0. ..=1.).contains(&value)
            || !(0. ..=1.).contains(&info.defaultNormalizedValue)
            || info.stepCount < 0
        {
            return Err(format!("Invalid VST3 parameter {}", info.id));
        }
        let title = wide(&info.title);
        let steps = info.stepCount as u32;
        let binding = VstParameter {
            name: if title.trim().is_empty() {
                format!("Parameter {}", info.id)
            } else {
                title
            },
            units: wide(&info.units),
            steps,
            automatable: info.flags & kCanAutomate != 0,
            default: VstParameter::snap(info.defaultNormalizedValue, steps),
            value: VstParameter::snap(value, steps),
        };
        if result.insert(info.id, binding).is_some() {
            return Err(format!("Duplicate VST3 parameter ID {}", info.id));
        }
    }
    Ok(result)
}

pub(super) fn text(
    controller: &vst3::ComPtr<IEditController>,
    id: u32,
    value: f64,
) -> Option<String> {
    let mut label = [0; 128];
    (unsafe { controller.getParamStringByValue(id, value, &mut label) } == kResultOk)
        .then(|| wide(&label))
        .filter(|text| !text.is_empty())
}

#[derive(Default)]
struct Point {
    offset: AtomicU32,
    value: AtomicU64,
}

struct Queue {
    id: u32,
    steps: u32,
    points: Arc<[Point]>,
    start: AtomicUsize,
    len: AtomicUsize,
}

impl vst3::Class for Queue {
    type Interfaces = (IParamValueQueue,);
}

impl IParamValueQueueTrait for Queue {
    unsafe fn getParameterId(&self) -> ParamID {
        self.id
    }

    unsafe fn getPointCount(&self) -> i32 {
        self.len.load(Relaxed) as i32
    }

    unsafe fn getPoint(&self, index: i32, sample_offset: *mut i32, value: *mut f64) -> tresult {
        if index < 0
            || index as usize >= self.len.load(Relaxed)
            || sample_offset.is_null()
            || value.is_null()
        {
            return kInvalidArgument;
        }
        let Some(point) = self.points.get(self.start.load(Relaxed) + index as usize) else {
            return kInvalidArgument;
        };
        unsafe {
            sample_offset.write(point.offset.load(Relaxed) as i32);
            value.write(f64::from_bits(point.value.load(Relaxed)));
        }
        kResultOk
    }

    unsafe fn addPoint(&self, _: i32, _: f64, _: *mut i32) -> tresult {
        kNotImplemented
    }
}

pub(super) struct Changes {
    queues: Box<[ComWrapper<Queue>]>,
    points: Arc<[Point]>,
    active: Box<[AtomicUsize]>,
    count: AtomicUsize,
}

impl Changes {
    pub fn new(inventory: &BTreeMap<u32, VstParameter>, frames: usize) -> ComWrapper<Self> {
        // Diva blocks use 128 frames. Bound storage for standalone clients
        // using larger blocks, even when the controller advertises thousands of IDs.
        let points: Arc<[Point]> = (0..inventory.len() * frames.min(128))
            .map(|_| Point::default())
            .collect();
        let queues = inventory
            .iter()
            .map(|(&id, parameter)| {
                ComWrapper::new(Queue {
                    id,
                    steps: parameter.steps,
                    points: points.clone(),
                    start: 0.into(),
                    len: 0.into(),
                })
            })
            .collect();
        let active = (0..inventory.len()).map(|_| 0.into()).collect();
        ComWrapper::new(Self {
            queues,
            points,
            active,
            count: 0.into(),
        })
    }

    pub fn fill(&self, points: &[ParameterPoint], frames: usize) -> Result<(), Fault> {
        self.count.store(0, Relaxed);
        let mut last = None;
        for point in points {
            let at = (point.id, point.offset);
            if point.offset >= frames
                || !(0. ..=1.).contains(&point.value)
                || last.is_some_and(|last| at <= last)
            {
                return Err(Fault::Parameter);
            }
            last = Some(at);
        }
        let mut count = 0;
        let mut written = 0;
        for batch in points.chunk_by(|a, b| a.id == b.id) {
            let id = batch[0].id;
            // A missing ID can never accidentally address another queue.
            let Ok(index) = self.queues.binary_search_by_key(&id, |queue| queue.id) else {
                continue;
            };
            let queue = &self.queues[index];
            let end = written + batch.len();
            let storage = self.points.get(written..end).ok_or(Fault::Parameter)?;
            for (dst, src) in storage.iter().zip(batch) {
                dst.offset.store(src.offset as u32, Relaxed);
                dst.value.store(
                    VstParameter::snap(src.value, queue.steps).to_bits(),
                    Relaxed,
                );
            }
            queue.start.store(written, Relaxed);
            queue.len.store(batch.len(), Relaxed);
            self.active[count].store(index, Relaxed);
            written = end;
            count += 1;
        }
        self.count.store(count, Relaxed);
        Ok(())
    }

    pub fn is_empty(&self) -> bool {
        self.count.load(Relaxed) == 0
    }
}

impl vst3::Class for Changes {
    type Interfaces = (IParameterChanges,);
}

impl IParameterChangesTrait for Changes {
    unsafe fn getParameterCount(&self) -> i32 {
        self.count.load(Relaxed) as i32
    }

    unsafe fn getParameterData(&self, index: i32) -> *mut IParamValueQueue {
        if index < 0 || index as usize >= self.count.load(Relaxed) {
            return ptr::null_mut();
        }
        self.queues[self.active[index as usize].load(Relaxed)]
            .as_com_ref::<IParamValueQueue>()
            .unwrap()
            .as_ptr()
    }

    unsafe fn addParameterData(&self, _: *const ParamID, _: *mut i32) -> *mut IParamValueQueue {
        ptr::null_mut()
    }
}

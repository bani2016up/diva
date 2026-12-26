//! Test-only native VST3 module. No SDK installation, device or license required.
//! All pointers passed to these ABI methods belong to the calling VST3 host.
#![allow(non_snake_case)]

mod controller;
mod editor;
mod processor;

use controller::Controller;
use processor::Processor;
use std::ffi::c_void;
use std::sync::atomic::{AtomicU32, Ordering};
use vst3::{Class, ComWrapper, Steinberg::Vst::*, Steinberg::*, uid};

const PULSE: usize = 0;
const DRUMS: usize = 1;
const ECHO: usize = 2;
const HYBRID: usize = 3;
const SURROUND: usize = 4;
const CONTROLLER: usize = 5;
const CV_MAIN: usize = 6;
const CV_AUX: usize = 7;
const CV_INPUT: usize = 8;
const SCORE: usize = 9;
const BATCH: usize = 10;
const STREAM: usize = 11;
const MONITOR: usize = 12;
const NAMES: &[&str] = &[
    "Pulse",
    "Drums",
    "Echo",
    "Hybrid",
    "Surround",
    "Editor",
    "CV Main",
    "CV Auxiliary",
    "CV Input",
    "Score",
    "Batch",
    "Stream",
    "Monitor",
];
static PROCESSES: AtomicU32 = AtomicU32::new(0);
static SETUPS: AtomicU32 = AtomicU32::new(0);
static INITIALIZED: AtomicU32 = AtomicU32::new(0);
static HANDLERS: AtomicU32 = AtomicU32::new(0);
static ECHO_LATENCY: AtomicU32 = AtomicU32::new(3);

#[cfg(feature = "effect-latency")]
thread_local! {
    static RESTARTS: std::cell::RefCell<Vec<vst3::ComPtr<IComponentHandler>>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

/// Exercise the notification from the native UI thread, before a plugin is
/// reactivated. Existing active processors keep their original delay.
#[cfg(feature = "effect-latency")]
#[unsafe(no_mangle)]
extern "system" fn DivaFixtureChangeLatency(frames: u32) -> u32 {
    assert!((1..=3).contains(&frames));
    ECHO_LATENCY.store(frames, Ordering::Relaxed);
    RESTARTS.with_borrow(|handlers| {
        handlers
            .iter()
            .filter(|handler| {
                (unsafe { handler.restartComponent(RestartFlags_::kLatencyChanged) }) == kResultOk
            })
            .count() as u32
    })
}

fn id(index: usize) -> TUID {
    // Exercise the same invalid identity through each factory revision.
    if cfg!(feature = "invalid-class-ids") && matches!(index, PULSE | HYBRID | SURROUND) {
        return [0; 16];
    }
    uid(0x44495641, 0x56535433, 0x54455354, index as u32 + 1)
}

fn ascii(dest: &mut [char8], value: &str) {
    dest.fill(0);
    for (out, byte) in dest.iter_mut().zip(value.bytes()) {
        *out = byte as char8;
    }
}

fn wide(dest: &mut [TChar], value: &str) {
    dest.fill(0);
    for (out, unit) in dest.iter_mut().zip(value.encode_utf16()) {
        *out = unit;
    }
}

struct Factory;
impl Class for Factory {
    type Interfaces = (IPluginFactory3,);
}

impl IPluginFactoryTrait for Factory {
    unsafe fn getFactoryInfo(&self, out: *mut PFactoryInfo) -> tresult {
        let vendor = if cfg!(feature = "malformed-factory") {
            " 	 "
        } else {
            " Diva Tests "
        };
        unsafe { ascii(&mut (*out).vendor, vendor) };
        kResultOk
    }

    unsafe fn countClasses(&self) -> i32 {
        NAMES.len() as i32
    }

    unsafe fn getClassInfo(&self, index: i32, out: *mut PClassInfo) -> tresult {
        let index = index as usize;
        if cfg!(feature = "malformed-factory") && index == SURROUND {
            return kResultFalse;
        }
        if matches!(index, HYBRID | SCORE) {
            return kNotImplemented;
        }
        let Some(name) = NAMES.get(index) else {
            return kInvalidArgument;
        };
        let out = unsafe { &mut *out };
        out.cid = id(index);
        out.cardinality = i32::MAX;
        ascii(
            &mut out.category,
            if index == CONTROLLER {
                "Component Controller Class"
            } else {
                "Audio Module Class"
            },
        );
        ascii(&mut out.name, name);
        kResultOk
    }

    unsafe fn createInstance(
        &self,
        cid: FIDString,
        iid: FIDString,
        out: *mut *mut c_void,
    ) -> tresult {
        let Some(index) = (0..NAMES.len()).find(|&n| id(n) == unsafe { *cid.cast::<TUID>() })
        else {
            return kNoInterface;
        };
        let object = if index == CONTROLLER {
            ComWrapper::new(Controller::default()).to_com_ptr::<FUnknown>()
        } else if matches!(index, HYBRID | SCORE | BATCH | STREAM | MONITOR) {
            // Identical processors isolate restrictions in the factory metadata.
            ComWrapper::new(Processor::<true>::new(HYBRID)).to_com_ptr::<FUnknown>()
        } else {
            ComWrapper::new(Processor::<false>::new(index)).to_com_ptr::<FUnknown>()
        }
        .unwrap();
        let ptr = object.as_ptr();
        unsafe { ((*(*ptr).vtbl).queryInterface)(ptr, iid.cast(), out) }
    }
}

impl IPluginFactory2Trait for Factory {
    unsafe fn getClassInfo2(&self, index: i32, out: *mut PClassInfo2) -> tresult {
        if index as usize == SURROUND {
            return kNotImplemented;
        }
        let mut info = unsafe { std::mem::zeroed() };
        if unsafe { self.getClassInfo(index, &mut info) } != kResultOk {
            return kInvalidArgument;
        }
        let out = unsafe { &mut *out };
        out.cid = info.cid;
        out.category = info.category;
        out.cardinality = info.cardinality;
        out.name = info.name;
        ascii(
            &mut out.subCategories,
            match index as usize {
                ECHO if cfg!(feature = "analyzers") => "Analyzer",
                BATCH => "Fx|OnlyOfflineProcess|Instrument",
                STREAM => "NoOfflineProcess|Fx|Instrument",
                MONITOR => "Fx|Instrument|OnlyRT",
                _ => "",
            },
        );
        ascii(&mut out.vendor, "Diva Tests");
        ascii(&mut out.version, env!("CARGO_PKG_VERSION"));
        if cfg!(feature = "malformed-factory") {
            match index as usize {
                PULSE => {
                    ascii(&mut out.name, "  Pulse  ");
                    ascii(&mut out.vendor, " Diva Tests ");
                    ascii(&mut out.version, " 0.1.0 ");
                }
                DRUMS => ascii(&mut out.vendor, ""),
                ECHO => ascii(&mut out.name, ""),
                CV_MAIN => ascii(&mut out.vendor, " 	 "),
                CV_AUX => ascii(&mut out.name, " 	 "),
                CV_INPUT => ascii(&mut out.version, ""),
                _ => {}
            }
        } else if index as usize == DRUMS {
            ascii(&mut out.vendor, "   "); // Fall back to the factory vendor.
        }
        kResultOk
    }
}

impl IPluginFactory3Trait for Factory {
    unsafe fn getClassInfoUnicode(&self, index: i32, out: *mut PClassInfoW) -> tresult {
        let index = index as usize;
        if !matches!(index, HYBRID | SCORE) {
            return kNotImplemented;
        }
        let out = unsafe { &mut *out };
        out.cid = id(index);
        out.cardinality = i32::MAX;
        ascii(&mut out.category, "Audio Module Class");
        ascii(
            &mut out.subCategories,
            if index == SCORE {
                "Fx|OnlyARA|Instrument"
            } else if cfg!(feature = "instrument-only") {
                "Instrument|Synth"
            } else if cfg!(feature = "analyzers") {
                "Fx|Analyzer"
            } else {
                "Fx|Instrument|OnlyRTPreview"
            },
        );
        wide(&mut out.name, NAMES[index]);
        wide(&mut out.vendor, "Diva Tests 音");
        if cfg!(feature = "malformed-factory") && index == HYBRID {
            wide(&mut out.version, "\u{2003}");
        } else {
            wide(&mut out.version, env!("CARGO_PKG_VERSION"));
        }
        kResultOk
    }

    unsafe fn setHostContext(&self, _: *mut FUnknown) -> tresult {
        kResultOk
    }
}

#[unsafe(no_mangle)]
extern "system" fn bundleEntry(_: *mut c_void) -> bool {
    // Fault injection is limited to the probe subprocess.
    let mut args = std::env::args_os().skip(1);
    if args.next().is_some_and(|s| s == "--diva-vst3-probe")
        && let Some(path) = args.next()
    {
        match std::path::Path::new(&path)
            .file_stem()
            .and_then(|s| s.to_str())
        {
            Some("Crash") => std::process::exit(42),
            Some("Hang") => std::thread::sleep(std::time::Duration::from_secs(30)),
            _ => {}
        }
    }
    true
}

#[unsafe(no_mangle)]
extern "system" fn bundleExit() -> bool {
    true
}

#[unsafe(no_mangle)]
extern "system" fn GetPluginFactory() -> *mut IPluginFactory {
    ComWrapper::new(Factory)
        .to_com_ptr::<IPluginFactory>()
        .unwrap()
        .into_raw()
}

#[unsafe(no_mangle)]
extern "system" fn DivaFixtureActive() -> u32 {
    INITIALIZED.load(Ordering::Relaxed)
}

#[unsafe(no_mangle)]
extern "system" fn DivaFixtureHandlers() -> u32 {
    HANDLERS.load(Ordering::Relaxed)
}

#[unsafe(no_mangle)]
extern "system" fn DivaFixtureSetups() -> u32 {
    SETUPS.load(Ordering::Relaxed)
}

#[unsafe(no_mangle)]
extern "system" fn DivaFixtureProcesses() -> u32 {
    PROCESSES.load(Ordering::Relaxed)
}

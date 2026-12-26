//! The only boundary to the sfizz 1.2.3 C API. One synth has one owner throughout its life.
use crate::{BLOCK, EngineError};
use diva_domain::ExpressionLane as Lane;
use libloading::Library;
use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::path::{Path, PathBuf};
use std::ptr::NonNull;
use std::sync::{Mutex, OnceLock};

// sfizz 1.2.3's WavetableMulti::getSilenceWavetable uses an unsynchronized
// process-global initialization flag. Only control threads create, prepare and
// retire synths. Audio threads never enter this critical section.
static LIFECYCLE: Mutex<()> = Mutex::new(());

type Handle = *mut c_void;
type Note = unsafe extern "C" fn(Handle, c_int, c_int, c_int);
type Query = unsafe extern "C" fn(Handle) -> c_int;

struct Api {
    create: unsafe extern "C" fn() -> Handle,
    free: unsafe extern "C" fn(Handle),
    set_block: unsafe extern "C" fn(Handle, c_int),
    set_rate: unsafe extern "C" fn(Handle, f32),
    load: unsafe extern "C" fn(Handle, *const c_char, *const c_char) -> bool,
    unsupported: unsafe extern "C" fn(Handle) -> *mut c_char,
    release_string: unsafe extern "C" fn(Handle),
    regions: Query,
    voices: Query,
    cc: unsafe extern "C" fn(Handle, c_int, c_int, f32),
    bend: unsafe extern "C" fn(Handle, c_int, f32),
    channel_pressure: unsafe extern "C" fn(Handle, c_int, c_int),
    note_pressure: Note,
    on: Note,
    off: Note,
    render: unsafe extern "C" fn(Handle, *mut *mut f32, c_int, c_int),
    reset: unsafe extern "C" fn(Handle),
    _library: Library,
}

fn library_path() -> PathBuf {
    const LIB: &str = "libsfizz.1.dylib";
    if let Ok(exe) = std::env::current_exe()
        && let Some(bin) = exe.parent()
        && bin.ends_with("Contents/MacOS")
    {
        return bin.join("../Frameworks").join(LIB);
    }
    let arch = if cfg!(target_arch = "aarch64") {
        "arm64"
    } else {
        "x86_64"
    };
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/sfizz")
        .join(arch)
        .join("lib")
        .join(LIB)
}

impl Api {
    fn get() -> Result<&'static Self, EngineError> {
        static API: OnceLock<Result<Api, String>> = OnceLock::new();
        API.get_or_init(|| Self::load().map_err(|error| error.to_string()))
            .as_ref()
            .map_err(|reason| EngineError::Sampler(reason.clone()))
    }
    fn load() -> Result<Self, libloading::Error> {
        // SAFETY: Only our bundled library or the pinned build in the workspace.
        // Signatures match sfizz.h. API retains the library for the process lifetime.
        unsafe {
            let lib = Library::new(library_path())?;
            // A stock sfizz 1.2.3 dylib races on every concurrent note-on.
            // This symbol exists only in the build with per-synth generators.
            lib.get::<unsafe extern "C" fn()>(c"sfizz_diva_isolated_random_v1")?;
            Ok(Self {
                create: *lib.get(c"sfizz_create_synth")?,
                free: *lib.get(c"sfizz_free")?,
                set_block: *lib.get(c"sfizz_set_samples_per_block")?,
                set_rate: *lib.get(c"sfizz_set_sample_rate")?,
                load: *lib.get(c"sfizz_load_string")?,
                unsupported: *lib.get(c"sfizz_get_unknown_opcodes")?,
                release_string: *lib.get(c"sfizz_free_memory")?,
                regions: *lib.get(c"sfizz_get_num_regions")?,
                voices: *lib.get(c"sfizz_get_num_active_voices")?,
                cc: *lib.get(c"sfizz_automate_hdcc")?,
                bend: *lib.get(c"sfizz_send_hd_pitch_wheel")?,
                channel_pressure: *lib.get(c"sfizz_send_channel_aftertouch")?,
                note_pressure: *lib.get(c"sfizz_send_poly_aftertouch")?,
                on: *lib.get(c"sfizz_send_note_on")?,
                off: *lib.get(c"sfizz_send_note_off")?,
                render: *lib.get(c"sfizz_render_block")?,
                reset: *lib.get(c"sfizz_all_sound_off")?,
                _library: lib,
            })
        }
    }
}

pub(crate) struct Synth {
    api: &'static Api,
    handle: NonNull<c_void>,
}

// SAFETY: A prepared synth moves between control and render threads by ownership.
// No two calls on the same instance can run concurrently. Drop occurs on control.
unsafe impl Send for Synth {}

impl Drop for Synth {
    fn drop(&mut self) {
        let _lifecycle = LIFECYCLE.lock().unwrap_or_else(|e| e.into_inner());
        // SAFETY: This is the unique owner of the handle created by create_synth.
        unsafe { (self.api.free)(self.handle.as_ptr()) }
    }
}

impl Synth {
    pub fn load(path: &Path, text: &str, rate: u32, regions: usize) -> Result<Self, EngineError> {
        let api = Api::get()?;
        let reject = |reason: &str| EngineError::Patch {
            path: path.into(),
            reason: reason.into(),
        };
        let filename = CString::new(path.as_os_str().as_encoded_bytes())
            .map_err(|_| reject("invalid filename"))?;
        let text = CString::new(text).map_err(|_| reject("invalid SFZ text"))?;
        // Declare the new owner first. On rejection Rust drops the guard before
        // this synth, so the destructor can acquire the same lifecycle lock.
        let result;
        let _lifecycle = LIFECYCLE.lock().unwrap_or_else(|e| e.into_inner());
        // SAFETY: No other thread can reach this new synth. Strings remain valid
        // through synchronous preparation. sfizz owns the resulting sample data.
        unsafe {
            let handle =
                NonNull::new((api.create)()).ok_or_else(|| reject("sfizz failed to start"))?;
            result = Self { api, handle };
            let ptr = handle.as_ptr();
            (api.set_block)(ptr, BLOCK as i32);
            (api.set_rate)(ptr, rate as f32);
            if !(api.load)(ptr, filename.as_ptr(), text.as_ptr()) {
                return Err(reject("sfizz rejected this patch or its audio files"));
            }
            let unsupported = (api.unsupported)(ptr);
            if !unsupported.is_null() {
                let reason = format!(
                    "unsupported opcodes {}",
                    CStr::from_ptr(unsupported).to_string_lossy()
                );
                (api.release_string)(unsupported.cast());
                return Err(reject(&reason));
            }
            let loaded = (api.regions)(ptr) as usize;
            if loaded != regions {
                return Err(reject(&format!(
                    "sfizz accepted {loaded} of {regions} regions"
                )));
            }
            Ok(result)
        }
    }

    pub fn active_voices(&self) -> u32 {
        // SAFETY: The handle stays exclusive and live for all operations.
        unsafe { (self.api.voices)(self.handle.as_ptr()) as u32 }
    }

    pub fn note_on(&mut self, pitch: u8, velocity: u8, envelope: [(u8, f32); 2]) {
        let ptr = self.handle.as_ptr();
        // SAFETY: Events have valid MIDI ranges and zero offsets in the next sub-block.
        unsafe {
            for (cc, value) in envelope {
                (self.api.cc)(ptr, 0, cc.into(), value);
            }
            (self.api.on)(ptr, 0, pitch.into(), velocity.into());
        }
    }

    pub fn cc(&mut self, offset: usize, cc: u8, value: f32) {
        debug_assert!(offset < BLOCK);
        // SAFETY: A normalized value in the next sub-block and exclusive handle ownership.
        unsafe { (self.api.cc)(self.handle.as_ptr(), offset as c_int, cc.into(), value) }
    }

    pub fn note_off(&mut self, pitch: u8) {
        // SAFETY: A valid MIDI pitch is released on the exclusive render thread.
        unsafe { (self.api.off)(self.handle.as_ptr(), 0, pitch.into(), 0) }
    }

    pub fn expression(&mut self, lane: Lane, value: u16) {
        let ptr = self.handle.as_ptr();
        // SAFETY: Model validation bounds MIDI data; the engine splits the
        // render at event frames, so every native event has zero offset here.
        unsafe {
            match lane {
                Lane::Sustain => (self.api.cc)(ptr, 0, 64, f32::from(value) / 127.),
                Lane::Modulation => (self.api.cc)(ptr, 0, 1, f32::from(value) / 127.),
                Lane::PitchBend => (self.api.bend)(ptr, 0, Lane::bend(value) as f32),
                Lane::ChannelPressure => (self.api.channel_pressure)(ptr, 0, value.into()),
                Lane::NotePressure(pitch) => {
                    (self.api.note_pressure)(ptr, 0, pitch.into(), value.into())
                }
            }
        }
    }

    pub fn reset(&mut self) {
        // SAFETY: sfizz_all_sound_off is a real-time operation on the current owner.
        unsafe { (self.api.reset)(self.handle.as_ptr()) }
    }

    pub fn render(&mut self, out: &mut [[f32; 2]]) {
        let mut left = [0.; BLOCK];
        let mut right = [0.; BLOCK];
        let mut channels = [left.as_mut_ptr(), right.as_mut_ptr()];
        for block in out.chunks_mut(BLOCK) {
            // SAFETY: Two distinct writable buffers have space for BLOCK samples.
            // sfizz uses both pointers only during this call.
            unsafe {
                (self.api.render)(
                    self.handle.as_ptr(),
                    channels.as_mut_ptr(),
                    2,
                    block.len() as i32,
                )
            }
            for (i, sample) in block.iter_mut().enumerate() {
                *sample = [left[i], right[i]];
            }
        }
    }
}

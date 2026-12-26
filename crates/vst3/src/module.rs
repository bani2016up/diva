//! COM object ownership and capability discovery on the macOS main thread.
use crate::host::Host;
use crate::{Bus, Class, Direction, Media, Mode, Role, bundle::Bundle};
use objc2::MainThreadMarker;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::ptr;
use std::rc::{Rc, Weak};
use vst3::{ComPtr, ComWrapper, Interface, Steinberg::Vst::*, Steinberg::*};

pub(super) fn check(result: tresult, operation: &str) -> Result<(), String> {
    if result == kResultOk {
        Ok(())
    } else {
        Err(format!("VST3 {operation} failed ({result})"))
    }
}

fn ascii(value: &[char8]) -> String {
    let bytes = value
        .iter()
        .take_while(|&&ch| ch != 0)
        .map(|&ch| ch as u8)
        .collect::<Vec<_>>();
    String::from_utf8_lossy(&bytes).into_owned()
}

fn subcategories(value: &[char8]) -> Vec<String> {
    ascii(value)
        .split('|')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .collect()
}

fn wide(value: &[u16]) -> String {
    String::from_utf16_lossy(&value[..value.iter().position(|&ch| ch == 0).unwrap_or(value.len())])
}

thread_local! {
    static MODULES: RefCell<BTreeMap<PathBuf, Weak<Module>>> = const { RefCell::new(BTreeMap::new()) };
}

// Field order ensures bundleExit follows every COM release.
pub(super) struct Module {
    factory: ComPtr<IPluginFactory>,
    host: ComPtr<FUnknown>,
    _bundle: Bundle,
}

/// A factory can contain usable products alongside unreadable entries.
#[derive(Default)]
pub(super) struct Products {
    pub classes: Vec<Product>,
    pub failures: Vec<String>,
}

pub(super) struct Product {
    pub cid: TUID,
    pub name: String,
    vendor: String,
    version: String,
    subcategories: Vec<String>,
}

impl Product {
    // Every prepared instance can become a project requirement. Reject missing
    // identity fields here, before creating any native component for this class.
    fn normalize(&mut self, factory_vendor: &str) -> Result<(), String> {
        if self.cid == [0; 16] {
            return Err("Invalid VST3 class ID (zero CID)".into());
        }
        self.name = self.name.trim().to_owned();
        self.vendor = self.vendor.trim().to_owned();
        self.version = self.version.trim().to_owned();
        if self.vendor.is_empty() {
            self.vendor = factory_vendor.trim().to_owned();
        }
        for (field, value) in [
            ("name", &self.name),
            ("vendor", &self.vendor),
            ("version", &self.version),
        ] {
            if value.is_empty() {
                return Err(format!("Missing VST3 class {field}"));
            }
        }
        Ok(())
    }

    pub fn id(&self) -> String {
        self.cid
            .iter()
            .map(|&ch| format!("{:02X}", ch as u8))
            .collect()
    }
}

impl Module {
    pub fn open(path: &Path, _: MainThreadMarker) -> Result<Rc<Self>, String> {
        let path = path.canonicalize().map_err(|e| e.to_string())?;
        if let Some(module) =
            MODULES.with(|cache| cache.borrow().get(&path).and_then(Weak::upgrade))
        {
            return Ok(module);
        }
        let (bundle, factory) = Bundle::load(&path)?;
        let host = ComWrapper::new(Host).to_com_ptr::<FUnknown>().unwrap();
        if let Some(factory) = factory.cast::<IPluginFactory3>() {
            unsafe {
                factory.setHostContext(host.as_ptr());
            }
        }
        let module = Rc::new(Self {
            factory,
            host,
            _bundle: bundle,
        });
        MODULES.with(|cache| {
            let mut cache = cache.borrow_mut();
            cache.retain(|_, entry| entry.strong_count() > 0);
            cache.insert(path, Rc::downgrade(&module));
        });
        Ok(module)
    }

    pub fn products(&self) -> Result<Products, String> {
        let mut vendor: PFactoryInfo = unsafe { std::mem::zeroed() };
        check(
            unsafe { self.factory.getFactoryInfo(&mut vendor) },
            "getFactoryInfo",
        )?;
        let factory_vendor = ascii(&vendor.vendor);
        let count = unsafe { self.factory.countClasses() };
        if !(0..=4096).contains(&count) {
            return Err(format!("Invalid VST3 class count {count}"));
        }
        let mut products = Products::default();
        let unicode = self.factory.cast::<IPluginFactory3>();
        let detailed = self.factory.cast::<IPluginFactory2>();
        for index in 0..count {
            // Each class can use a different factory revision. A Unicode-only
            // plugin need not return anything through either older method.
            let mut modern: PClassInfoW = unsafe { std::mem::zeroed() };
            let mut extra: PClassInfo2 = unsafe { std::mem::zeroed() };
            let (category, mut product) = if let Some(factory) = &unicode
                && unsafe { factory.getClassInfoUnicode(index, &mut modern) } == kResultOk
            {
                (
                    modern.category,
                    Product {
                        cid: modern.cid,
                        name: wide(&modern.name),
                        vendor: wide(&modern.vendor),
                        version: wide(&modern.version),
                        subcategories: subcategories(&modern.subCategories),
                    },
                )
            } else if let Some(factory) = &detailed
                && unsafe { factory.getClassInfo2(index, &mut extra) } == kResultOk
            {
                (
                    extra.category,
                    Product {
                        cid: extra.cid,
                        name: ascii(&extra.name),
                        vendor: ascii(&extra.vendor),
                        version: ascii(&extra.version),
                        subcategories: subcategories(&extra.subCategories),
                    },
                )
            } else {
                let mut info: PClassInfo = unsafe { std::mem::zeroed() };
                if let Err(error) = check(
                    unsafe { self.factory.getClassInfo(index, &mut info) },
                    "getClassInfo",
                ) {
                    products
                        .failures
                        .push(format!("Class index {index} · {error}"));
                    continue;
                }
                (
                    info.category,
                    Product {
                        cid: info.cid,
                        name: ascii(&info.name),
                        vendor: String::new(),
                        // Basic PClassInfo has no version field.
                        version: "unknown".into(),
                        subcategories: Vec::new(),
                    },
                )
            };
            if ascii(&category) != "Audio Module Class" {
                continue;
            }
            if let Err(error) = product.normalize(&factory_vendor) {
                products
                    .failures
                    .push(format!("Class index {index} · {error}"));
                continue;
            }
            products.classes.push(product);
        }
        if products.classes.is_empty() && products.failures.is_empty() {
            return Err("No VST3 audio classes in this bundle".into());
        }
        Ok(products)
    }

    fn create<I: Interface>(&self, cid: &TUID) -> Result<ComPtr<I>, String> {
        let mut ptr = ptr::null_mut();
        // createInstance returns an owned reference to the requested interface.
        unsafe {
            check(
                self.factory
                    .createInstance(cid.as_ptr(), I::IID.as_ptr().cast(), &mut ptr),
                "createInstance",
            )?;
            ComPtr::from_raw(ptr.cast()).ok_or_else(|| "VST3 createInstance returned null".into())
        }
    }
}

pub(super) struct Component {
    pub audio: ComPtr<IAudioProcessor>,
    pub component: ComPtr<IComponent>,
    controller_id: (tresult, TUID),
    pub latency_change: crate::LatencyChange,
    editor: Option<Controller>,
    module: Rc<Module>,
}

impl Component {
    pub fn open(module: Rc<Module>, product: &Product) -> Result<Self, String> {
        let component = module.create::<IComponent>(&product.cid)?;
        // IComponent specifies this query before initialize. Combined
        // components expose the actual controller directly after initialization.
        let mut cid = [0; 16];
        let result = unsafe { component.getControllerClassId(&mut cid) };
        check(
            unsafe { component.initialize(module.host.as_ptr()) },
            "initialize",
        )?;
        let Some(audio) = component.cast::<IAudioProcessor>() else {
            unsafe {
                component.terminate();
            }
            return Err("Missing VST3 IAudioProcessor".into());
        };
        Ok(Self {
            audio,
            component,
            controller_id: (result, cid),
            latency_change: crate::LatencyChange::default(),
            editor: None,
            module,
        })
    }

    pub fn attach_controller(&mut self) -> Result<(), String> {
        let (editor, separate) = if let Some(editor) = self.component.cast::<IEditController>() {
            // A combined component has already been initialized.
            (editor, false)
        } else {
            let (result, cid) = self.controller_id;
            if result == kResultFalse || result == kNotImplemented || result == kNoInterface {
                return Ok(());
            }
            check(result, "getControllerClassId")?;
            if cid == [0; 16] {
                return Ok(());
            }
            let editor = self.module.create::<IEditController>(&cid)?;
            check(
                unsafe { editor.initialize(self.module.host.as_ptr()) },
                "controller.initialize",
            )?;
            (editor, true)
        };
        let mut controller = Controller {
            editor,
            separate,
            links: None,
            handler: ComWrapper::new(Handler(self.latency_change.clone()))
                .to_com_ptr::<IComponentHandler>()
                .unwrap(),
        };
        check(
            unsafe {
                controller
                    .editor
                    .setComponentHandler(controller.handler.as_ptr())
            },
            "controller.setComponentHandler",
        )?;
        if separate
            && let (Some(a), Some(b)) = (
                self.component.cast::<IConnectionPoint>(),
                controller.editor.cast::<IConnectionPoint>(),
            )
        {
            check(unsafe { a.connect(b.as_ptr()) }, "component.connect")?;
            if let Err(error) = check(unsafe { b.connect(a.as_ptr()) }, "controller.connect") {
                unsafe {
                    a.disconnect(b.as_ptr());
                }
                return Err(error);
            }
            controller.links = Some((a, b));
        }
        self.editor = Some(controller);
        Ok(())
    }

    pub fn controller(&self) -> Option<&ComPtr<IEditController>> {
        self.editor.as_ref().map(|controller| &controller.editor)
    }

    pub fn inspect(&self, product: &Product) -> Result<Class, String> {
        let mut buses = Vec::new();
        for media in [Media::Audio, Media::Event] {
            for direction in [Direction::Input, Direction::Output] {
                let count = unsafe { self.component.getBusCount(media as i32, direction as i32) };
                if !(0..=128).contains(&count) {
                    return Err(format!(
                        "Unsupported {direction:?} {media:?} bus count {count}"
                    ));
                }
                for index in 0..count {
                    let mut info: BusInfo = unsafe { std::mem::zeroed() };
                    check(
                        unsafe {
                            self.component.getBusInfo(
                                media as i32,
                                direction as i32,
                                index,
                                &mut info,
                            )
                        },
                        "getBusInfo",
                    )?;
                    if info.direction != direction as i32
                        || info.mediaType != media as i32
                        || info.channelCount <= 0
                        || ![BusTypes_::kMain as i32, BusTypes_::kAux as i32]
                            .contains(&info.busType)
                    {
                        return Err(format!("Invalid {direction:?} {media:?} bus {index}"));
                    }
                    let arrangement = if media == Media::Audio {
                        let mut mask = 0;
                        check(
                            unsafe {
                                self.audio
                                    .getBusArrangement(direction as i32, index, &mut mask)
                            },
                            "getBusArrangement",
                        )?;
                        Some(mask)
                    } else {
                        None
                    };
                    buses.push(Bus {
                        media,
                        direction,
                        index: index as u32,
                        name: wide(&info.name),
                        channels: info.channelCount as u32,
                        auxiliary: info.busType == BusTypes_::kAux as i32,
                        default_active: info.flags & BusInfo_::BusFlags_::kDefaultActive != 0,
                        control_voltage: info.flags & BusInfo_::BusFlags_::kIsControlVoltage != 0,
                        arrangement,
                    });
                }
            }
        }
        Ok(Class {
            id: product.id(),
            name: product.name.clone(),
            vendor: product.vendor.clone(),
            version: product.version.clone(),
            subcategories: product.subcategories.clone(),
            sample32: unsafe {
                self.audio
                    .canProcessSampleSize(SymbolicSampleSizes_::kSample32 as i32)
            } == kResultOk,
            buses,
        })
    }
}

// Controllers require a handler even when no editor is open. Signal a
// timing change without querying latency or mutating a live graph here.
struct Handler(crate::LatencyChange);

impl vst3::Class for Handler {
    type Interfaces = (IComponentHandler,);
}

impl IComponentHandlerTrait for Handler {
    unsafe fn beginEdit(&self, _: ParamID) -> tresult {
        kNotImplemented
    }
    unsafe fn performEdit(&self, _: ParamID, _: ParamValue) -> tresult {
        kNotImplemented
    }
    unsafe fn endEdit(&self, _: ParamID) -> tresult {
        kNotImplemented
    }
    unsafe fn restartComponent(&self, flags: i32) -> tresult {
        let latency = RestartFlags_::kLatencyChanged;
        if flags & latency != 0 {
            self.0.invalidate();
        }
        if flags == latency {
            kResultOk
        } else {
            kNotImplemented
        }
    }
}

struct Controller {
    editor: ComPtr<IEditController>,
    handler: ComPtr<IComponentHandler>,
    separate: bool,
    links: Option<(ComPtr<IConnectionPoint>, ComPtr<IConnectionPoint>)>,
}

impl Drop for Controller {
    fn drop(&mut self) {
        unsafe {
            if let Some((a, b)) = self.links.take() {
                a.disconnect(b.as_ptr());
                b.disconnect(a.as_ptr());
            }
            self.editor.setComponentHandler(ptr::null_mut());
            if self.separate {
                self.editor.terminate();
            }
        }
    }
}

impl Drop for Component {
    fn drop(&mut self) {
        drop(self.editor.take());
        unsafe {
            self.component.terminate();
        }
    }
}

impl Class {
    /// Check whether this class can run in a live graph.
    pub fn supports(&self, role: Role) -> Result<(), String> {
        self.supports_mode(role, Mode::Live)
    }

    /// Check advertised restrictions before attempting native setup.
    pub fn supports_mode(&self, role: Role, mode: Mode) -> Result<(), String> {
        // A MIDI-capable effect and a synth with audio inputs may expose
        // identical buses. Honor explicit roles before testing the layout.
        // Legacy classes and classes with only mode or layout hints use buses.
        let required = match role {
            Role::Instrument => "Instrument",
            Role::Effect => "Fx",
        };
        if !self.subcategories.iter().any(|tag| tag == required)
            && let Some(category) = self.subcategories.iter().find(|tag| {
                matches!(
                    tag.as_str(),
                    "Instrument" | "Fx" | "Analyzer" | "Spatial" | "Up-Downmix" | "Ambisonics"
                )
            })
        {
            return Err(format!(
                "VST3 category {category} does not advertise the {role:?} role"
            ));
        }
        for tag in &self.subcategories {
            match (tag.as_str(), mode) {
                ("OnlyARA", _) => return Err("VST3 OnlyARA requires an ARA host".into()),
                ("OnlyOfflineProcess", Mode::Live) => {
                    return Err("VST3 OnlyOfflineProcess excludes live processing".into());
                }
                ("NoOfflineProcess" | "OnlyRT", Mode::Offline) => {
                    return Err(format!("VST3 {tag} excludes offline processing"));
                }
                _ => {}
            }
        }
        // A control signal can have the same speaker mask as audible audio.
        // Reject the whole class, including CV on normally inactive auxiliaries.
        if let Some(bus) = self.buses.iter().find(|bus| bus.control_voltage) {
            return Err(format!(
                "Unsupported VST3 control voltage bus {} ({:?} {})",
                bus.name, bus.direction, bus.index
            ));
        }
        if !self.sample32 {
            return Err("This VST3 class does not support 32-bit floating-point audio".into());
        }
        for bus in self.buses.iter().filter(|b| b.media == Media::Audio) {
            if !matches!(
                (bus.channels, bus.arrangement),
                (1, Some(SpeakerArr::kMono)) | (2, Some(SpeakerArr::kStereo))
            ) {
                let mask = bus
                    .arrangement
                    .map_or_else(|| "unknown".into(), |value| format!("0x{value:X}"));
                return Err(format!(
                    "Unsupported VST3 bus {} with {} channels (speaker mask {mask})",
                    bus.name, bus.channels
                ));
            }
        }
        let mains = |media, direction| {
            self.buses
                .iter()
                .filter(move |b| b.media == media && b.direction == direction && !b.auxiliary)
        };
        if mains(Media::Audio, Direction::Output).next().is_none() {
            return Err("A VST3 processor needs a main audio output".into());
        }
        if role == Role::Instrument && mains(Media::Event, Direction::Input).next().is_none() {
            return Err("A VST3 Instrument needs a main event input".into());
        }
        if role == Role::Effect && mains(Media::Audio, Direction::Input).count() != 1 {
            return Err("A VST3 Effect needs exactly one main audio input".into());
        }
        if role == Role::Effect && mains(Media::Audio, Direction::Output).count() != 1 {
            return Err("A VST3 Effect needs exactly one main audio output".into());
        }
        Ok(())
    }
}

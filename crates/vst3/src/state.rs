//! Project data contains no bundle location. Match a local installation before
//! instantiation and bind each opaque state stream to one class and one node.
use crate::{Bus, Class, Installed, Role, Scan, module::Component, stream};
use base64::{Engine, engine::general_purpose::STANDARD};
use diva_domain::{Id, Requirement};
use serde::{Deserialize, Serialize};
use vst3::Steinberg::{Vst::*, kNotImplemented, kResultOk};

#[derive(Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct State {
    version: u32,
    class_id: String,
    node: Id,
    role: Role,
    buses: Vec<Bus>,
    component: String,
    controller: Option<String>,
    /// Runtime queue compatibility, independent of title, enumeration order and value.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    parameter_layout: Option<Vec<ParameterLayout>>,
}

#[derive(Deserialize, Serialize, PartialEq)]
struct ParameterLayout {
    id: u32,
    steps: u32,
    automatable: bool,
}

/// UI-only state updates do not replace the live processor or its routing.
/// A different component stream still requires normal dependency verification.
pub fn same_processing_state(before: &[Requirement], after: &[Requirement]) -> bool {
    before.len() == after.len()
        && before.iter().zip(after).all(|(a, b)| {
            if a == b {
                return true;
            }
            if a.kind != "VST3"
                || a.kind != b.kind
                || a.nodes != b.nodes
                || a.product_id != b.product_id
                || a.vendor != b.vendor
                || a.version != b.version
            {
                return false;
            }
            let parse = |r: &Requirement| {
                let payload = r.state.as_deref()?;
                if payload.len() > stream::LIMIT * 3 {
                    return None;
                }
                let mut state: State = serde_json::from_str(payload).ok()?;
                state.controller = None;
                Some(state)
            };
            let (Some(mut before), Some(mut after)) = (parse(a), parse(b)) else {
                return false;
            };
            // Older state envelopes omitted the layout. Their component and
            // controller streams remain valid, and the next capture adds it.
            if before.parameter_layout.is_none() || after.parameter_layout.is_none() {
                before.parameter_layout = None;
                after.parameter_layout = None;
            }
            before == after
        })
}

pub(super) struct Decoded {
    component: Vec<u8>,
    controller: Option<Vec<u8>>,
}

impl Scan {
    /// Resolve by class ID. Never select by product name, filename or list order.
    pub fn resolve(&self, requirement: &Requirement) -> Result<&Installed, String> {
        let installed = self.unique(&requirement.product_id)?;
        installed.class.matches(requirement)?;
        Ok(installed)
    }

    pub(super) fn unique(&self, product: &str) -> Result<&Installed, String> {
        let mut matches = self.classes.iter().filter(|item| item.class.id == product);
        let installed = matches.next().ok_or("VST3 class is not installed")?;
        if matches.next().is_some() {
            return Err("Multiple installed bundles supply this VST3 class".into());
        }
        Ok(installed)
    }
}

impl Class {
    fn matches(&self, requirement: &Requirement) -> Result<(), String> {
        if requirement.kind != "VST3"
            || requirement.product_id != self.id
            || requirement.vendor != self.vendor
        {
            return Err("Mismatched VST3 product or vendor".into());
        }
        if requirement.version != self.version {
            return Err(format!(
                "VST3 version {} required, {} installed",
                requirement.version, self.version
            ));
        }
        Ok(())
    }

    pub(super) fn decode(
        &self,
        node: Id,
        role: Role,
        requirement: &Requirement,
    ) -> Result<Decoded, String> {
        self.matches(requirement)?;
        let payload = requirement
            .state
            .as_deref()
            .ok_or("Missing VST3 instance state")?;
        if payload.len() > stream::LIMIT * 3 {
            return Err("Oversized VST3 instance state".into());
        }
        let state: State = serde_json::from_str(payload)
            .map_err(|e| format!("Invalid VST3 instance state ({e})"))?;
        if state.version != 1
            || state.class_id != self.id
            || requirement.nodes != [node]
            || state.node != node
            || state.role != role
        {
            return Err("VST3 state version, class, role or node does not match".into());
        }
        if state.buses != self.buses {
            return Err("Saved VST3 bus layout differs from the installation".into());
        }
        let decode = |encoded: String| -> Result<Vec<u8>, String> {
            if encoded.len() > stream::LIMIT.div_ceil(3) * 4 {
                return Err("Oversized VST3 stream".into());
            }
            let bytes = STANDARD
                .decode(encoded)
                .map_err(|e| format!("Invalid VST3 stream ({e})"))?;
            if bytes.len() > stream::LIMIT {
                return Err("Oversized VST3 stream".into());
            }
            Ok(bytes)
        };
        Ok(Decoded {
            component: decode(state.component)?,
            controller: state.controller.map(decode).transpose()?,
        })
    }
}

impl Component {
    pub fn snapshot(&self, class: &Class, node: Id, role: Role) -> Result<Requirement, String> {
        let component = stream::capture("component.getState", |out| unsafe {
            self.component.getState(out)
        })?
        .ok_or("VST3 component does not support saving state")?;
        let controller = if let Some(editor) = self.controller() {
            stream::capture("controller.getState", |out| unsafe { editor.getState(out) })?
        } else {
            None
        };
        let parameter_layout = self
            .controller()
            .and_then(|controller| crate::parameters::inventory(controller).ok())
            .map(|inventory| {
                inventory
                    .into_iter()
                    .map(|(id, info)| ParameterLayout {
                        id,
                        steps: info.steps,
                        automatable: info.automatable,
                    })
                    .collect()
            });
        let state = State {
            version: 1,
            class_id: class.id.clone(),
            node,
            role,
            buses: class.buses.clone(),
            component: STANDARD.encode(component),
            controller: controller.map(|bytes| STANDARD.encode(bytes)),
            parameter_layout,
        };
        Ok(Requirement {
            kind: "VST3".into(),
            product_id: class.id.clone(),
            name: class.name.clone(),
            vendor: class.vendor.clone(),
            version: class.version.clone(),
            nodes: vec![node],
            state: Some(serde_json::to_string(&state).map_err(|e| e.to_string())?),
        })
    }

    pub fn restore(&self, state: Decoded) -> Result<(), String> {
        // Both readers start at byte zero. The component must be restored first.
        stream::restore(
            "component.setState",
            state.component.clone(),
            |src| unsafe { self.component.setState(src) },
        )?;
        if let Some(controller) = self.controller() {
            stream::restore("controller.setComponentState", state.component, |src| {
                let result = unsafe { controller.setComponentState(src) };
                // A controller may have no use for the processor's state.
                // Restoring either stream of its own still requires success.
                if result == kNotImplemented {
                    kResultOk
                } else {
                    result
                }
            })?;
            if let Some(bytes) = state.controller {
                stream::restore("controller.setState", bytes, |src| unsafe {
                    controller.setState(src)
                })?;
            }
        } else if state.controller.is_some() {
            return Err("Missing controller for saved VST3 state".into());
        }
        Ok(())
    }
}

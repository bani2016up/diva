use crate::{Curve, Division, Error, Id, Point, Project, Target, Time, VstParameter};

impl Project {
    pub(super) fn upgrade_arpeggiator(&mut self, id: Id) -> Result<(), Error> {
        use crate::Param;
        let node = self.node_mut(id)?;
        if !node.legacy_arpeggiator() {
            return Err(Error::Invalid("Choose a legacy Arpeggiator"));
        }
        let mut controls = node.kind.controls();
        controls.insert(Param::Bypass, node.controls[&Param::Bypass]);
        controls.insert(Param::ArpStyle, node.controls[&Param::Direction]);
        node.sync = crate::timing::default_sync(&controls);
        node.controls = controls;
        // Up and Down deliberately occupy slots 0 and 1 in both selectors.
        for curve in &mut self.curves {
            if curve.target == Target::Node(id, Param::Direction) {
                curve.target = Target::Node(id, Param::ArpStyle);
            }
        }
        Ok(())
    }

    pub(super) fn curve_mut(&mut self, target: Target) -> Result<&mut Curve, Error> {
        self.curves
            .iter_mut()
            .find(|curve| curve.target == target)
            .ok_or(Error::Invalid("The parameter has no curve"))
    }

    pub(super) fn set_value(
        &mut self,
        target: Target,
        value: f64,
        division: Option<Division>,
    ) -> Result<(), Error> {
        let key = target.param();
        if let Some(division) = division
            && !key.sync_divisions().contains(&division)
        {
            return Err(Error::Invalid(if key.timing().is_some() {
                "This note division is unavailable for the control"
            } else {
                "This control cannot follow tempo"
            }));
        }
        let value = if matches!(target, Target::Vst3(..)) {
            let parameter = self
                .vst_parameter(target)
                .ok_or(Error::Invalid("This VST3 parameter is unavailable"))?;
            snap_vst(value, parameter.steps)?
        } else {
            value
        };
        if let Some(curve) = self.curves.iter_mut().find(|curve| curve.target == target) {
            curve.override_value = Some(value);
            curve.override_synced = division.is_some();
            return Ok(());
        }
        let (controls, sync) = match target {
            Target::Node(id, _) => {
                let node = self.node_mut(id)?;
                (&mut node.controls, Some(&mut node.sync))
            }
            Target::Layer(id, layer, _) => {
                let layer = self.sample_layer_mut(id, layer)?;
                (&mut layer.controls, Some(&mut layer.sync))
            }
            Target::Vst3(id, parameter) => {
                self.node_mut(id)?
                    .vst_parameters
                    .get_mut(&parameter)
                    .ok_or(Error::Invalid("This VST3 parameter is unavailable"))?
                    .value = value;
                return Ok(());
            }
            Target::Connection(id, _) => (&mut self.connection_mut(id)?.controls, None),
            Target::Band(id, band, _) => {
                let band = self
                    .node_mut(id)?
                    .bands
                    .iter_mut()
                    .find(|b| b.id == band)
                    .ok_or(Error::Missing("band", band))?;
                (&mut band.controls, None)
            }
        };
        let control = controls
            .get_mut(&key)
            .ok_or(Error::Invalid("This control is unavailable"))?;
        if let Some(division) = division {
            sync.ok_or(Error::Invalid("This control cannot follow tempo"))?
                .insert(key, division);
        } else {
            if let Some(sync) = sync {
                sync.remove(&key);
            }
            *control = value;
        }
        Ok(())
    }

    pub(super) fn add_curve(&mut self, target: Target) -> Result<(), Error> {
        let base = self
            .base(target)
            .ok_or(Error::Invalid("This control is unavailable"))?;
        if let Some(curve) = self.curves.iter_mut().find(|curve| curve.target == target) {
            curve.visible = true;
        } else {
            let mut curve = Curve::new(target, base);
            if let Some(parameter) = self.vst_parameter(target) {
                if !parameter.automatable {
                    return Err(Error::Invalid("This VST3 parameter cannot be automated"));
                }
                curve.vst_steps = parameter.steps;
            }
            curve.synced = self.base_division(target).is_some();
            self.curves.push(curve);
        }
        Ok(())
    }
}

fn snap_vst(value: f64, steps: u32) -> Result<f64, Error> {
    if !(0. ..=1.).contains(&value) {
        return Err(Error::Invalid(
            "VST3 parameter values must be between zero and one",
        ));
    }
    Ok(VstParameter::snap(value, steps))
}

impl Curve {
    pub(super) fn point_value(&self, value: f64) -> Result<f64, Error> {
        if matches!(self.target, Target::Vst3(..)) {
            snap_vst(value, self.vst_steps)
        } else {
            Ok(value)
        }
    }

    pub(super) fn resume(&mut self) {
        self.override_value = None;
        self.override_synced = false;
    }

    pub(super) fn set_point(&mut self, time: Time, value: f64) {
        let end = self.points.partition_point(|p| p.time <= time);
        if end > 0 && self.points[end - 1].time == time {
            self.points[end - 1].value = value;
        } else {
            self.points.insert(end, Point::new(time, value));
        }
    }

    pub(super) fn insert_point(&mut self, time: Time, value: f64) {
        if self.stepped() {
            self.set_point(time, value);
        } else {
            let end = self.points.partition_point(|p| p.time <= time);
            let mut point = Point::new(time, value);
            if let Some(previous) = self.points[..end].last_mut().filter(|p| p.time == time) {
                point.bend = std::mem::take(&mut previous.bend);
            }
            self.points.insert(end, point);
        }
    }

    pub(super) fn bend_segment(&mut self, id: Id, bend: f64) -> Result<(), Error> {
        let index = self.point_index(id)?;
        if self.stepped()
            || self
                .points
                .get(index + 1)
                .is_none_or(|next| next.time <= self.points[index].time)
        {
            return Err(Error::Invalid(
                "Choose a continuous segment between two different times",
            ));
        }
        self.points[index].bend = bend;
        Ok(())
    }

    pub(super) fn move_point(&mut self, id: Id, time: Time, value: f64) -> Result<(), Error> {
        let index = self.point_index(id)?;
        self.points[index].value = value;
        if self.points[index].time == time {
            return Ok(());
        }
        let mut point = self.points.remove(index);
        // Keep the order of the two handles as they meet. An arrival from
        // earlier in the song becomes the incoming value.
        let from_left = point.time < time;
        point.time = time;
        let stepped = self.stepped();
        let slot = self
            .points
            .partition_point(|p| p.time < time || (!stepped && !from_left && p.time == time));
        if stepped && self.points.get(slot).is_some_and(|p| p.time == time) {
            self.points[slot] = point;
        } else {
            self.points.insert(slot, point);
        }
        // The arriving point owns its outgoing span. A collapsed span
        // or a point moved to the end no longer owns a curve.
        if slot > 0 && self.points[slot - 1].time == time {
            self.points[slot - 1].bend = 0.;
        }
        if self
            .points
            .get(slot + 1)
            .is_none_or(|next| next.time == time)
        {
            self.points[slot].bend = 0.;
        }
        // Moving the last handle left can strand the old penultimate bend.
        self.points.last_mut().expect("point inserted").bend = 0.;
        Ok(())
    }

    fn point_index(&self, id: Id) -> Result<usize, Error> {
        self.points
            .iter()
            .position(|point| point.id == id)
            .ok_or(Error::Missing("point", id))
    }

    pub(super) fn delete_point(&mut self, id: Id) -> Result<(), Error> {
        let index = self.point_index(id)?;
        let removed = self.points.remove(index);
        if index > 0 {
            if index == self.points.len() {
                self.points[index - 1].bend = 0.;
            } else if self.points[index - 1].time == removed.time {
                self.points[index - 1].bend = removed.bend;
            }
        }
        Ok(())
    }
}

use crate::{Curve, Division, Error, Id, Point, Project, Target, Time};

impl Project {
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
        if division.is_some()
            && (!matches!(target, Target::Node(..)) || target.param().timing().is_none())
        {
            return Err(Error::Invalid("This control cannot follow tempo"));
        }
        if let Some(curve) = self.curves.iter_mut().find(|curve| curve.target == target) {
            curve.override_value = Some(value);
            curve.override_synced = division.is_some();
        } else {
            let controls = match target {
                Target::Node(id, key) => {
                    let node = self.node_mut(id)?;
                    if let Some(division) = division {
                        node.sync.insert(key, division);
                        return Ok(());
                    }
                    node.sync.remove(&key);
                    &mut node.controls
                }
                Target::Connection(id, _) => &mut self.connection_mut(id)?.controls,
                Target::Band(id, band, _) => {
                    &mut self
                        .node_mut(id)?
                        .bands
                        .iter_mut()
                        .find(|b| b.id == band)
                        .ok_or(Error::Missing("band", band))?
                        .controls
                }
            };
            *controls
                .get_mut(&target.param())
                .ok_or(Error::Invalid("This control is unavailable"))? = value;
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
            curve.synced = self.base_division(target).is_some();
            self.curves.push(curve);
        }
        Ok(())
    }
}

impl Curve {
    pub(super) fn resume(&mut self) {
        self.override_value = None;
        self.override_synced = false;
    }

    pub(super) fn set_point(&mut self, time: Time, value: f64) {
        match self.points.binary_search_by_key(&time, |point| point.time) {
            Ok(index) => self.points[index].value = value,
            Err(index) => self.points.insert(index, Point::new(time, value)),
        }
    }

    pub(super) fn move_point(&mut self, id: Id, time: Time, value: f64) -> Result<(), Error> {
        self.delete_point(id)?;
        let point = Point { id, time, value };
        match self.points.binary_search_by_key(&time, |p| p.time) {
            Ok(index) => self.points[index] = point,
            Err(index) => self.points.insert(index, point),
        }
        Ok(())
    }

    pub(super) fn delete_point(&mut self, id: Id) -> Result<(), Error> {
        let index = self
            .points
            .iter()
            .position(|point| point.id == id)
            .ok_or(Error::Missing("point", id))?;
        self.points.remove(index);
        Ok(())
    }
}

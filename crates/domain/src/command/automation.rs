use crate::{Curve, Error, Id, Point, Project, Target, Time};

impl Project {
    pub(super) fn curve_mut(&mut self, target: Target) -> Result<&mut Curve, Error> {
        self.curves
            .iter_mut()
            .find(|curve| curve.target == target)
            .ok_or(Error::Invalid("The parameter has no curve"))
    }

    pub(super) fn set_value(&mut self, target: Target, value: f64) -> Result<(), Error> {
        if let Some(curve) = self.curves.iter_mut().find(|curve| curve.target == target) {
            curve.override_value = Some(value);
        } else {
            let controls = match target {
                Target::Node(id, _) => &mut self.node_mut(id)?.controls,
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
            self.curves.push(Curve::new(target, base));
        }
        Ok(())
    }
}

impl Curve {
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

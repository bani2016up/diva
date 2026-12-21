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
        let end = self.points.partition_point(|p| p.time <= time);
        if end > 0 && self.points[end - 1].time == time {
            self.points[end - 1].value = value;
        } else {
            self.points.insert(end, Point::new(time, value));
        }
    }

    pub(super) fn insert_point(&mut self, time: Time, value: f64) {
        if self.target.param().stepped() {
            self.set_point(time, value);
        } else {
            let end = self.points.partition_point(|p| p.time <= time);
            self.points.insert(end, Point::new(time, value));
        }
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
        let stepped = self.target.param().stepped();
        let slot = self
            .points
            .partition_point(|p| p.time < time || (!stepped && !from_left && p.time == time));
        if stepped && self.points.get(slot).is_some_and(|p| p.time == time) {
            self.points[slot] = point;
        } else {
            self.points.insert(slot, point);
        }
        Ok(())
    }

    fn point_index(&self, id: Id) -> Result<usize, Error> {
        self.points
            .iter()
            .position(|point| point.id == id)
            .ok_or(Error::Missing("point", id))
    }

    pub(super) fn delete_point(&mut self, id: Id) -> Result<(), Error> {
        self.points.remove(self.point_index(id)?);
        Ok(())
    }
}

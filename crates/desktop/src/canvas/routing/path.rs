//! One sampled curve drives both drawing and full-length pointer selection.

use super::{Camera, Geometry};
use diva_domain::Signal;
use rune::{Color, LineCap, Shape};

pub type Point = [f32; 2];

fn cubic(out: &mut Vec<Point>, [ax, ay]: Point, [bx, by]: Point, [cx, cy]: Point, [dx, dy]: Point) {
    for i in 1..=28 {
        let t = i as f32 / 28.;
        let u = 1. - t;
        let [a, b, c, d] = [u * u * u, 3. * u * u * t, 3. * u * t * t, t * t * t];
        out.push([
            a * ax + b * bx + c * cx + d * dx,
            a * ay + b * by + c * cy + d * dy,
        ]);
    }
}

pub struct Wire {
    pub points: Vec<Point>,
    pub middle: Point,
    pub can_display: bool,
}

impl Wire {
    /// Backward connections turn outside their nodes. Offset parallel return lanes
    /// so both Splitter ports have distinct targets in the gap between stacked editors.
    pub fn return_wire(
        start: Point,
        end: Point,
        from: crate::canvas::Rect,
        to: crate::canvas::Rect,
        camera: Camera,
    ) -> Self {
        let [x, y] = start;
        let [u, v] = end;
        let from_bottom = from.y + from.h;
        let to_bottom = to.y + to.h;
        let side = if y < from.y + from.h / 2. { -1. } else { 1. };
        let gap = (to.y - from_bottom).max(from.y - to_bottom);
        let lane = if gap >= 12. {
            let center = if from_bottom <= to.y {
                (to.y + from_bottom) / 2.
            } else {
                (to_bottom + from.y) / 2.
            };
            center + side * (gap * 0.16).min(7.)
        } else if side < 0. {
            from.y.min(to.y) - 25.
        } else {
            from_bottom.max(to_bottom) + 25.
        };
        let right = x + 44. - side * 6.;
        let left = u - 44. - side * 6.;
        let spine = [
            start,
            [right, y],
            [right, lane],
            [left, lane],
            [left, v],
            end,
        ];
        let mut points = vec![start];
        for corner in spine.windows(3) {
            let [a, b, c] = [corner[0], corner[1], corner[2]];
            let toward = |p: Point| {
                let dx = p[0] - b[0];
                let dy = p[1] - b[1];
                let ratio = (10. / dx.hypot(dy).max(0.01)).min(0.5);
                [b[0] + dx * ratio, b[1] + dy * ratio]
            };
            let first = toward(a);
            points.push(first);
            cubic(&mut points, first, b, b, toward(c));
        }
        points.push(end);
        let middle = [(x + u) / 2. + side * (x - u).min(200.) * 0.18, lane];
        Self {
            points: points.into_iter().map(|p| camera.screen(p)).collect(),
            middle: camera.screen(middle),
            can_display: false,
        }
    }

    pub fn route(
        start: Point,
        end: Point,
        geometry: &Geometry,
        camera: Camera,
        fan_out: bool,
    ) -> Self {
        let [x, y] = start;
        let [u, v] = end;
        let dx = u - x;
        let dy = v - y;
        let lane = geometry
            .nodes
            .values()
            .filter(|r| {
                r.x > x + 15.
                    && r.x + r.w < u - 15.
                    && dy.abs() < 36.
                    && r.y - 12. <= y
                    && r.y + r.h + 12. >= y
            })
            .map(|r| r.y + r.h + 24.)
            .reduce(f32::max);
        let mut points = vec![start];
        let (middle, can_display) = if let Some(lane) = lane {
            let turn = 82_f32.min(dx * 0.24);
            cubic(
                &mut points,
                start,
                [x + turn * 0.6, y],
                [x + turn * 0.4, lane],
                [x + turn, lane],
            );
            points.push([u - turn, lane]);
            cubic(
                &mut points,
                [u - turn, lane],
                [u - turn * 0.4, lane],
                [u - turn * 0.6, v],
                end,
            );
            ([x + dx / 2., lane], dx - 2. * turn >= 64.)
        } else if fan_out && dx > 190. && dy.abs() > 80. {
            let turn = 100_f32.min(dx * 0.32);
            cubic(
                &mut points,
                start,
                [x + turn * 0.6, y],
                [x + turn * 0.4, v],
                [x + turn, v],
            );
            points.push(end);
            ([x + (dx + turn) / 2., v], true)
        } else {
            // A 54-point plot needs a level lead-in. Leave short bends free for the inspector.
            let pad = if fan_out {
                0.
            } else if dx > 180. {
                85.
            } else if dx >= 104. && dy.abs() > 0.5 {
                68.
            } else {
                0.
            };
            let bend = if pad > 0. {
                (dx - pad - 12.) * 0.48
            } else {
                32_f32.max(dx * 0.48)
            };
            points.push([x + pad, y]);
            cubic(
                &mut points,
                [x + pad, y],
                [x + pad + bend, y],
                [u - bend - 12., v],
                [u - 12., v],
            );
            points.push(end);
            if pad > 0. {
                ([x + (pad - 30.).min(48.), y], true)
            } else {
                (points[15], dx >= 82. && dy.abs() <= 0.5)
            }
        };
        Self {
            points: points.into_iter().map(|p| camera.screen(p)).collect(),
            middle: camera.screen(middle),
            can_display,
        }
    }

    pub fn distance(&self, [x, y]: Point) -> f32 {
        self.points
            .windows(2)
            .map(|p| {
                let [u, v] = p[0];
                let dx = p[1][0] - u;
                let dy = p[1][1] - v;
                let amount =
                    (((x - u) * dx + (y - v) * dy) / (dx * dx + dy * dy).max(0.001)).clamp(0., 1.);
                (x - u - amount * dx).hypot(y - v - amount * dy)
            })
            .fold(f32::INFINITY, f32::min)
    }

    pub fn draw(
        &self,
        mut shape: Shape,
        color: Color,
        signal: Signal,
        selected: bool,
        zoom: f32,
    ) -> Shape {
        let thickness = (if selected { 3. } else { 1.8 } * zoom).max(0.9);
        if signal != Signal::Audio {
            let scale = zoom.clamp(0.6, 3.);
            let (dash, gap) = if signal == Signal::Midi {
                (6. * scale, 6. * scale)
            } else {
                (1. * scale, 4. * scale)
            };
            let period = dash + gap;
            let mut phase = 0.;
            for pair in self.points.windows(2) {
                let [x, y] = pair[0];
                let dx = pair[1][0] - x;
                let dy = pair[1][1] - y;
                let length = dx.hypot(dy);
                if length < 0.001 {
                    continue;
                }
                let at = |d: f32| [x + dx * d / length, y + dy * d / length];
                // Bound the loop even when an imported scene spans implausibly large coordinates.
                let mut offset = 0.;
                for _ in 0..1024 {
                    if offset >= length {
                        break;
                    }
                    let visible = phase < dash;
                    let limit = if visible { dash } else { period };
                    let next = (offset + limit - phase).min(length);
                    if visible {
                        shape = shape.line(at(offset), at(next), thickness, LineCap::Round, color);
                    }
                    phase = if next == length {
                        (phase + next - offset) % period
                    } else {
                        limit % period
                    };
                    offset = next;
                }
            }
        } else {
            shape = shape.stroke(self.points.clone(), thickness, color);
        }
        let [x, y] = *self.points.last().expect("a wire has both endpoints");
        shape.fill(
            vec![
                [x - 7. * zoom, y],
                [x - 15. * zoom, y - 4. * zoom],
                [x - 15. * zoom, y + 4. * zoom],
            ],
            color,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn both_splitter_outputs_have_a_flat_span_for_telemetry() {
        let project = diva_domain::Project::new("Pair");
        let geometry = Geometry::new(&project);
        let camera = Camera {
            x: 0.,
            y: 0.,
            zoom: 1.,
        };
        for (start, end) in [(485., 514.), (583., 554.)] {
            let path = Wire::route([1346., start], [1490., end], &geometry, camera, false);
            let [x, y] = path.middle;
            for step in -27..=27 {
                assert!(
                    path.distance([x + step as f32, y]) < 0.5,
                    "meter crosses sloped wire at {x},{y}"
                );
            }
        }
    }
}

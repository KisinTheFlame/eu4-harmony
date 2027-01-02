use super::*;

#[derive(Default)]
pub(super) struct Tracker {
    pub entity: usize,
    cursor: Cursor,
}
struct Cursor {
    index: i32,
    direction: i32,
    t: f32,
    pos: [f32; 3],
    yaw: f32,
}
// The route owns the entity slot used by bind and native teardown.
// Only the GUI advances motion, including turns at the ends of the path.
pub(super) struct Caravan {
    cursor: Cursor,
    turn: Option<Turn>,
}
struct Turn {
    from: f32,
    to: f32,
}
impl Caravan {
    #[cfg(test)]
    pub(super) fn progress(&self) -> f32 {
        self.cursor.t
    }

    fn initial(m: &Memory, at: usize) -> Result<Self> {
        Ok(Self {
            cursor: Cursor {
                index: m.i32(at + 0x80)?,
                direction: if m.i32(at + 0x84)? > 0 { 1 } else { -1 },
                pos: position(m, at + 0x14)?,
                t: float(m, at + 0x58)?,
                yaw: native_caravan_yaw(float(m, at + 0x48)?),
            },
            turn: if m.u8(at + 0x88)? != 0 {
                Some(Turn { from: native_caravan_yaw(float(m, at + 0x4c)?), to: native_caravan_yaw(float(m, at + 0x54)?) })
            } else {
                None
            },
        })
    }
}

pub(super) fn heading_yaw(dx: f32, dz: f32) -> f32 {
    dx.atan2(-dz)
}

pub(super) fn native_caravan_yaw(angle: f32) -> f32 {
    angle - std::f32::consts::FRAC_PI_2
}
impl Default for Cursor {
    fn default() -> Self {
        Self { index: 1, direction: 1, t: 0., pos: [0.; 3], yaw: 0. }
    }
}
impl Cursor {
    fn advance(&mut self, frame: &Frame, points: &[[f32; 3]]) -> Result<bool> {
        let m = frame.m;
        let speed = float(m, m.at(points::TRAVEL_SPEED))?;
        let mut controls = [0usize; 4];
        for (slot, k) in controls.iter_mut().zip(-1..=2) {
            let Some(p) = points.get((self.index + self.direction * k) as usize) else { return Err("invalid spline segment".into()) };
            *slot = p.as_ptr() as usize;
        }
        let sample = |t: f32| -> Result<[f32; 3]> {
            let mut pos = [0f32; 3];
            GameFunction::at(points::SPLINE).call(m, [pos.as_mut_ptr() as usize, controls[0], controls[1], controls[2], controls[3], t.to_bits() as usize])?;
            Ok(pos)
        };
        let step = frame.dt * speed;
        let mut t = (self.t + step).clamp(0., 1.);
        let mut next = sample(t)?;
        let distance = (0..3).map(|i| (self.pos[i] - next[i]).powi(2)).sum::<f32>();
        let limit = (400. * speed).powi(2);
        if distance > limit {
            t = (self.t + step * (limit / distance).sqrt()).clamp(0., 1.);
            next = sample(t)?;
        }
        let dx = next[0] - self.pos[0];
        let dz = next[2] - self.pos[2];
        if dx != 0. || dz != 0. {
            self.yaw = heading_yaw(dx, dz);
        }
        next[1] = height(m, frame.data, next[0], next[2]).max(19.);
        self.pos = next;
        self.t = t;
        Ok(t >= 1.)
    }
}
impl Frame<'_> {
    fn province(&self, pos: [f32; 3]) -> Result<Option<&PublishedProvinceScene>> {
        Ok(pixel(self.m, self.data, pos[0] as i32, pos[2] as i32)?.and_then(|id| self.scene.provinces.get(id.get() as usize)))
    }
    pub(super) fn envoys(&self, trackers: &mut HashMap<EnvoyTripKey, Tracker>, active: &[bool]) -> Result<()> {
        let m = self.m;
        let keys: HashSet<_> = self.scene.envoys.iter().map(|e| e.key).collect();
        for (_, old) in trackers.extract_if(|key, _| !keys.contains(key)) {
            destroy(m, old.entity)?;
        }
        for envoy in &self.scene.envoys {
            let points = &envoy.spline.points;
            if points.len() < 4 {
                continue;
            }
            let tracker = trackers.entry(envoy.key).or_insert_with(|| Tracker { entity: 0, cursor: Cursor { pos: points[1], ..Default::default() } });
            let cursor = &mut tracker.cursor;
            if cursor.advance(self, points)?
                && cursor.index < points.len() as i32 - 3
                && cursor.index as f32 / (points.len() as f32) < (envoy.progress as f32 / 1000.)
            {
                cursor.index += 1;
                cursor.t = 0.;
            }
            let current = self.province(cursor.pos)?;
            let desc = current.and_then(|p| if p.land { envoy.models.land } else { envoy.models.naval });
            let entity = &mut tracker.entity;
            if *entity != 0 && Some(m.ptr(*entity)?) != desc.map(Address::get) {
                destroy(m, std::mem::take(entity))?;
            }
            if let Some(desc) = desc {
                let created = *entity == 0;
                if created {
                    *entity = create(m, desc)?;
                    play(m, *entity, UnitAnimState::Move, 0.)?;
                    refresh_pose(m, *entity)?;
                }
                if created || self.flags.changed(self.previous, envoy.owner) {
                    self.material(envoy.owner, *entity)?;
                }
                visible(m, *entity, active[envoy.capital.get() as usize] && current.is_some_and(seen))?;
                transform(m, *entity, cursor.pos, cursor.yaw)?;
            }
        }
        Ok(())
    }
    pub(super) fn caravans(
        &self,
        trackers: &mut HashMap<usize, Caravan>,
        prior: &HashMap<usize, Tag>,
        owners: &mut HashMap<usize, Tag>,
        route_views: &mut Vec<bool>,
    ) -> Result<routes::Snapshot> {
        let m = self.m;
        let routes = containers::pointers(m, self.map + 0x4b8, containers::MOST)?;
        if !routes.is_empty() && routes.len() != self.scene.routes.len() {
            return Err("trade routes changed".into());
        }
        route_views.clear();
        route_views.reserve(routes.len());
        let mut live = HashSet::new();
        for (&route, value) in routes.iter().zip(&self.scene.routes) {
            if route == 0 {
                route_views.push(false);
                continue;
            }
            let bounds = routes::Bounds::read(m, route)?;
            let advance = value.visible && value.mode != 0 && self.views.iter().flatten().any(|v| bounds.intersects(v));
            route_views.push(advance);
            let points = if advance { span(m, route + 0x88, 12)?.map(|at| position(m, at)).collect::<Result<Vec<_>>>()? } else { vec![] };
            for at in span(m, route + 0xa0, 0x90)? {
                use std::collections::hash_map::Entry;
                live.insert(at);
                let caravan = match trackers.entry(at) {
                    Entry::Occupied(entry) => entry.into_mut(),
                    Entry::Vacant(entry) => entry.insert(Caravan::initial(m, at)?),
                };
                if points.len() < 4 {
                    visible(m, m.ptr(at + 0x78)?, false)?;
                    continue;
                }
                let cursor = &mut caravan.cursor;
                if let Some(turn) = &caravan.turn {
                    cursor.t = (cursor.t + self.dt * float(m, m.at(points::TURN_SPEED))?).clamp(0., 1.);
                    cursor.yaw = (1. - cursor.t) * turn.from + cursor.t * turn.to;
                    if cursor.t >= 1. {
                        cursor.t = 0.;
                        caravan.turn = None;
                    }
                } else if cursor.advance(self, &points)? {
                    cursor.t = 0.;
                    cursor.index += cursor.direction;
                    if cursor.direction < 0 && cursor.index < 2 || cursor.direction > 0 && cursor.index > points.len() as i32 - 3 {
                        cursor.direction = -cursor.direction;
                        cursor.index = if cursor.direction == 1 { 1 } else { points.len() as i32 - 2 };
                        caravan.turn = Some(Turn { from: cursor.yaw, to: cursor.yaw + std::f32::consts::PI });
                    }
                }
                let origin = self.scene.provinces.get(m.u32(at + 0x68)? as usize);
                let current = self.province(cursor.pos)?;
                let tag = origin.and_then(|p| p.owner).unwrap_or(Tag(m.u64(at + 0x6c)?));
                let desc = current.and_then(|p| if p.land { p.caravan.land } else { p.caravan.naval });
                let model = self.bind(at + 0x78, desc, Some(tag), prior, owners)?;
                if model.entity != 0 {
                    if model.created {
                        play(m, model.entity, UnitAnimState::Move, 0.)?;
                        refresh_pose(m, model.entity)?;
                    }
                    visible(m, model.entity, current.is_some_and(seen) && origin.is_some_and(seen))?;
                    let mut pos = cursor.pos;
                    pos[1] += float(m, at + 0x44)? * 0.5;
                    transform(m, model.entity, pos, cursor.yaw)?;
                }
            }
        }
        trackers.retain(|slot, _| live.contains(slot));
        routes::capture_reconciled(m, self.map, routes.into_iter().zip(&self.scene.routes))
    }
}
fn seen(p: &PublishedProvinceScene) -> bool {
    p.discovered && !p.under_fog
}

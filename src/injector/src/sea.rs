use std::{
    cmp::Reverse,
    collections::{BinaryHeap, HashMap, HashSet, VecDeque},
    f32::consts::{PI, TAU},
};

use decode::world::Hull;
use serde::Serialize;

use crate::pathfinding::{DIRECTIONS, Tile};

pub const ROOM: u8 = 4;
pub const HARBOUR: i32 = 12;
pub const MARGIN: i32 = 48;
pub const MAX_SPAN: i32 = 2048;
pub const ROOM_MAX: i32 = 16;
pub const START_SNAP: i32 = 2;
pub const GOAL_SNAP: i32 = 16;
pub const APPROACH: i32 = 24;
const WIDER: i32 = 4;
const STRAIGHT: u32 = 10;
const DIAGONAL: u32 = 14;
const CRAMPED: u32 = 12;
const SAMPLE: f32 = 0.5;
const TURN_STEP: f32 = TAU / 16.0;
const FINE: f32 = 128.0;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub enum SeaError {
    NotAtSea(Tile),
    NoWater(Tile),
    TooFar,
    NoRoute,
}

impl std::fmt::Display for SeaError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotAtSea((x, y)) => write!(f, "{x}, {y} isn't open sea"),
            Self::NoWater((x, y)) => write!(f, "no open sea within {GOAL_SNAP} tiles of {x}, {y}"),
            Self::TooFar => write!(f, "the two ends are more than {MAX_SPAN} tiles apart"),
            Self::NoRoute => write!(f, "no sea route joins the two ends"),
        }
    }
}

struct Shape {
    ahead: f32,
    side: f32,
    half_length: f32,
    need: u8,
}

impl Shape {
    fn of(hull: &Hull) -> Self {
        let half_width = hull.width.max(0) as f32 / FINE / 2.0;
        Self {
            ahead: -hull.y as f32 / FINE,
            side: hull.x as f32 / FINE,
            half_length: hull.length.max(0) as f32 / FINE / 2.0,
            need: (half_width + 1.0).ceil() as u8,
        }
    }

    fn cells(&self, angle: f32) -> Vec<(f32, f32)> {
        let (sin, cos) = angle.sin_cos();
        let (forward, across) = ((-sin, -cos), (cos, -sin));
        let centre = (
            forward.0 * self.ahead + across.0 * self.side,
            forward.1 * self.ahead + across.1 * self.side,
        );
        let steps = (self.half_length * 2.0 / SAMPLE).ceil() as i32;
        (0..=steps)
            .map(|i| {
                let t = -self.half_length + i as f32 * SAMPLE;
                (centre.0 + forward.0 * t, centre.1 + forward.1 * t)
            })
            .collect()
    }
}

fn angle_of(dx: f32, dy: f32) -> f32 {
    (-dx).atan2(-dy)
}

struct Chart {
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    comfort: u8,
    clearance: Vec<u8>,
    slow: Vec<u32>,
}

impl Chart {
    fn new(
        open: &impl Fn(i32, i32) -> bool,
        from: Tile,
        to: Tile,
        comfort: u8,
        margin: i32,
    ) -> Self {
        let x = from.0.min(to.0) - margin;
        let y = from.1.min(to.1) - margin;
        let width = (from.0 - to.0).abs() + 2 * margin + 1;
        let height = (from.1 - to.1).abs() + 2 * margin + 1;
        let mut clearance = vec![comfort; (width * height) as usize];
        let mut queue = VecDeque::new();
        for cy in 0..height {
            for cx in 0..width {
                if !open(x + cx, y + cy) {
                    let i = (cy * width + cx) as usize;
                    clearance[i] = 0;
                    queue.push_back(i);
                }
            }
        }
        while let Some(i) = queue.pop_front() {
            let (cx, cy) = (i as i32 % width, i as i32 / width);
            let next = clearance[i] + 1;
            if next >= comfort {
                continue;
            }
            for (dx, dy) in DIRECTIONS {
                let (nx, ny) = (cx + dx, cy + dy);
                if nx < 0 || ny < 0 || nx >= width || ny >= height {
                    continue;
                }
                let n = (ny * width + nx) as usize;
                if clearance[n] > next {
                    clearance[n] = next;
                    queue.push_back(n);
                }
            }
        }
        Self {
            x,
            y,
            width,
            height,
            comfort,
            slow: vec![1; clearance.len()],
            clearance,
        }
    }

    fn slow_down(&mut self, slowed: &HashMap<Tile, u32>) {
        for (&tile, &slow) in slowed {
            if let Some(i) = self.index(tile) {
                self.slow[i] = slow;
            }
        }
    }

    fn slow(&self, t: Tile) -> u32 {
        self.index(t).map_or(1, |i| self.slow[i])
    }

    fn index(&self, (x, y): Tile) -> Option<usize> {
        let (cx, cy) = (x - self.x, y - self.y);
        (cx >= 0 && cy >= 0 && cx < self.width && cy < self.height)
            .then(|| (cy * self.width + cx) as usize)
    }

    fn tile(&self, i: usize) -> Tile {
        (
            self.x + i as i32 % self.width,
            self.y + i as i32 / self.width,
        )
    }

    fn clearance(&self, t: Tile) -> u8 {
        self.index(t).map_or(0, |i| self.clearance[i])
    }

    fn nearest(&self, at: Tile, radius: i32, least: u8) -> Option<Tile> {
        (-radius..=radius)
            .flat_map(|dx| (-radius..=radius).map(move |dy| (at.0 + dx, at.1 + dy)))
            .filter(|&t| self.clearance(t) >= least)
            .min_by_key(|&(x, y)| (x - at.0).pow(2) + (y - at.1).pow(2))
    }

    fn fits(&self, shape: &Shape, cells: &[(f32, f32)], (x, y): (f32, f32)) -> bool {
        cells.iter().all(|&(cx, cy)| {
            self.clearance(((x + cx).floor() as i32, (y + cy).floor() as i32)) >= shape.need
        })
    }
}

struct Plan<'a> {
    chart: Chart,
    shape: &'a Shape,
    berths: Vec<Tile>,
}

impl<'a> Plan<'a> {
    fn new(chart: Chart, shape: &'a Shape, ends: [Tile; 2]) -> Self {
        let berthed = |(x, y): Tile| {
            !(0..16).any(|i| {
                chart.fits(
                    shape,
                    &shape.cells(i as f32 * TURN_STEP),
                    (x as f32 + 0.5, y as f32 + 0.5),
                )
            })
        };
        let berths = ends.into_iter().filter(|&end| berthed(end)).collect();
        Self {
            chart,
            shape,
            berths,
        }
    }

    fn harbour(&self, (x, y): (f32, f32)) -> bool {
        self.berths.iter().any(|&(ex, ey)| {
            (x - ex as f32 - 0.5).abs().max((y - ey as f32 - 0.5).abs()) <= HARBOUR as f32
        })
    }

    fn fits(&self, cells: &[(f32, f32)], at: (f32, f32)) -> bool {
        if self.harbour(at) {
            self.chart
                .clearance((at.0.floor() as i32, at.1.floor() as i32))
                >= 1
        } else {
            self.chart.fits(self.shape, cells, at)
        }
    }

    fn leg_fits(&self, a: Tile, b: Tile, room: u8) -> bool {
        let (ax, ay) = (a.0 as f32 + 0.5, a.1 as f32 + 0.5);
        let (dx, dy) = ((b.0 - a.0) as f32, (b.1 - a.1) as f32);
        let length = dx.hypot(dy);
        let cells = self.shape.cells(angle_of(dx, dy));
        let steps = (length / SAMPLE).ceil() as i32;
        (0..=steps).all(|i| {
            let t = if steps == 0 {
                0.0
            } else {
                i as f32 / steps as f32
            };
            let at = (ax + dx * t, ay + dy * t);
            self.fits(&cells, at)
                && self
                    .chart
                    .clearance((at.0.floor() as i32, at.1.floor() as i32))
                    >= room
        })
    }

    fn slowed_on(&self, a: Tile, b: Tile) -> usize {
        let (dx, dy) = ((b.0 - a.0) as f32, (b.1 - a.1) as f32);
        let steps = (dx.hypot(dy) / SAMPLE).ceil().max(1.0) as i32;
        let mut tiles: Vec<Tile> = (0..=steps)
            .map(|i| {
                let t = i as f32 / steps as f32;
                (
                    (a.0 as f32 + 0.5 + dx * t).floor() as i32,
                    (a.1 as f32 + 0.5 + dy * t).floor() as i32,
                )
            })
            .filter(|&t| self.chart.slow(t) > 1)
            .collect();
        tiles.dedup();
        tiles.len()
    }

    fn turn_fits(&self, at: Tile, from: f32, to: f32) -> bool {
        let point = (at.0 as f32 + 0.5, at.1 as f32 + 0.5);
        let delta = (to - from + PI).rem_euclid(TAU) - PI;
        let steps = (delta.abs() / TURN_STEP).ceil() as i32;
        (0..=steps).all(|i| {
            let angle = if steps == 0 {
                to
            } else {
                from + delta * i as f32 / steps as f32
            };
            self.fits(&self.shape.cells(angle), point)
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Danger {
    pub at: Tile,
    pub radius: i32,
    pub slow: u32,
}

impl Danger {
    fn covers(&self, (x, y): Tile) -> bool {
        let (dx, dy) = (x - self.at.0, y - self.at.1);
        dx * dx + dy * dy <= self.radius * self.radius
    }

    fn tiles(&self) -> impl Iterator<Item = Tile> + '_ {
        let r = self.radius;
        (-r..=r)
            .flat_map(move |dx| (-r..=r).map(move |dy| (self.at.0 + dx, self.at.1 + dy)))
            .filter(|&t| self.covers(t))
    }
}

pub fn sea_room(open: impl Fn(i32, i32) -> bool, at: Tile) -> i32 {
    (0..=ROOM_MAX)
        .find(|&r| {
            (-r..=r).any(|d| {
                !open(at.0 + d, at.1 - r)
                    || !open(at.0 + d, at.1 + r)
                    || !open(at.0 - r, at.1 + d)
                    || !open(at.0 + r, at.1 + d)
            })
        })
        .unwrap_or(ROOM_MAX)
}

pub fn sea_route(
    open: impl Fn(i32, i32) -> bool,
    from: Tile,
    to: Tile,
    hull: &Hull,
    dangers: &[Danger],
) -> Result<Vec<Tile>, SeaError> {
    let blocked: HashSet<Tile> = dangers
        .iter()
        .filter(|d| d.slow == 0 && !d.covers(from) && !d.covers(to))
        .flat_map(Danger::tiles)
        .collect();
    let mut slowed: HashMap<Tile, u32> = HashMap::new();
    for danger in dangers.iter().filter(|d| d.slow > 0) {
        for tile in danger.tiles() {
            let slow = slowed.entry(tile).or_insert(1);
            *slow = slow.saturating_add(danger.slow - 1);
        }
    }
    let open = |x, y| open(x, y) && !blocked.contains(&(x, y));
    let shape = Shape::of(hull);
    let margins = margins(from, to)?;
    let widest = margins.len() - 1;
    for (i, &margin) in margins.iter().enumerate() {
        let approach = if i == widest { APPROACH } else { 0 };
        match route_within(&open, &slowed, from, to, &shape, margin, approach) {
            Err(SeaError::NoRoute) => continue,
            result => return result,
        }
    }
    Err(SeaError::NoRoute)
}

fn margins(from: Tile, to: Tile) -> Result<Vec<i32>, SeaError> {
    let span = (from.0 - to.0).abs().max((from.1 - to.1).abs());
    if span + 2 * MARGIN >= MAX_SPAN {
        return Err(SeaError::TooFar);
    }
    let widest = (MAX_SPAN - 1 - span) / 2;
    let first = (MARGIN + span / 2).min(widest);
    let mut margins = vec![first];
    if first * WIDER < widest {
        margins.push(first * WIDER);
    }
    if first < widest {
        margins.push(widest);
    }
    Ok(margins)
}

fn route_within(
    open: &impl Fn(i32, i32) -> bool,
    slowed: &HashMap<Tile, u32>,
    from: Tile,
    to: Tile,
    shape: &Shape,
    margin: i32,
    approach: i32,
) -> Result<Vec<Tile>, SeaError> {
    let mut chart = Chart::new(open, from, to, shape.need + ROOM, margin);
    chart.slow_down(slowed);
    let start = chart
        .nearest(from, START_SNAP, 1)
        .ok_or(SeaError::NotAtSea(from))?;
    let goal = if chart.clearance(to) >= shape.need {
        to
    } else {
        chart
            .nearest(to, GOAL_SNAP, shape.need)
            .or_else(|| chart.nearest(to, GOAL_SNAP, 1))
            .ok_or(SeaError::NoWater(to))?
    };
    let plan = Plan::new(chart, shape, [start, goal]);
    let path = search(&plan, start, goal, approach)?;
    Ok(straighten(&plan, &path))
}

fn trace(chart: &Chart, came: &[u32], end: usize) -> Vec<Tile> {
    let mut path = vec![chart.tile(end)];
    let mut at = end;
    while came[at] != u32::MAX {
        at = came[at] as usize;
        path.push(chart.tile(at));
    }
    path.reverse();
    path
}

fn search(plan: &Plan, start: Tile, goal: Tile, approach: i32) -> Result<Vec<Tile>, SeaError> {
    let chart = &plan.chart;
    let steps: Vec<(Tile, Vec<(f32, f32)>)> = DIRECTIONS
        .iter()
        .map(|&(dx, dy)| ((dx, dy), plan.shape.cells(angle_of(dx as f32, dy as f32))))
        .collect();
    let estimate = |(x, y): Tile| {
        let (dx, dy) = ((x - goal.0).unsigned_abs(), (y - goal.1).unsigned_abs());
        STRAIGHT * dx.max(dy) + (DIAGONAL - STRAIGHT) * dx.min(dy)
    };
    let cells = chart.clearance.len();
    let mut cost = vec![u32::MAX; cells];
    let mut came = vec![u32::MAX; cells];
    let mut open = BinaryHeap::new();
    let start_i = chart.index(start).ok_or(SeaError::NotAtSea(start))?;
    let goal_i = chart.index(goal).ok_or(SeaError::NoRoute)?;
    let away = |(x, y): Tile| (x - goal.0).abs().max((y - goal.1).abs());
    let mut closest = (away(start), start_i);
    cost[start_i] = 0;
    open.push(Reverse((estimate(start), start_i)));
    while let Some(Reverse((_, i))) = open.pop() {
        if i == goal_i {
            return Ok(trace(chart, &came, i));
        }
        let here = chart.tile(i);
        closest = closest.min((away(here), i));
        for ((dx, dy), hull) in &steps {
            let next = (here.0 + dx, here.1 + dy);
            let Some(n) = chart.index(next) else {
                continue;
            };
            let room = chart.clearance[n];
            if room == 0
                || !plan.fits(hull, (next.0 as f32 + 0.5, next.1 as f32 + 0.5))
                || (*dx != 0
                    && *dy != 0
                    && (chart.clearance((here.0 + dx, here.1)) == 0
                        || chart.clearance((here.0, here.1 + dy)) == 0))
            {
                continue;
            }
            let step = if *dx != 0 && *dy != 0 {
                DIAGONAL
            } else {
                STRAIGHT
            } + u32::from(chart.comfort - room) * CRAMPED;
            let step = step * chart.slow[n];
            let total = cost[i] + step;
            if total < cost[n] {
                cost[n] = total;
                came[n] = i as u32;
                open.push(Reverse((total + estimate(next), n)));
            }
        }
    }
    if closest.0 <= approach {
        return Ok(trace(chart, &came, closest.1));
    }
    Err(SeaError::NoRoute)
}

fn straighten(plan: &Plan, path: &[Tile]) -> Vec<Tile> {
    let heading = |a: Tile, b: Tile| angle_of((b.0 - a.0) as f32, (b.1 - a.1) as f32);
    let mut slowed = vec![0; path.len() + 1];
    for (i, &tile) in path.iter().enumerate() {
        slowed[i + 1] = slowed[i] + usize::from(plan.chart.slow(tile) > 1);
    }
    let mut legs = Vec::new();
    let mut anchor = 0;
    let mut previous: Option<f32> = None;
    while anchor + 1 < path.len() {
        let mut reach = anchor + 1;
        let mut room = plan
            .chart
            .clearance(path[anchor])
            .min(plan.chart.clearance(path[reach]));
        for j in anchor + 2..path.len() {
            room = room.min(plan.chart.clearance(path[j]));
            let turn_ok = previous.is_none_or(|from| {
                plan.turn_fits(path[anchor], from, heading(path[anchor], path[j]))
            });
            if !turn_ok
                || !plan.leg_fits(path[anchor], path[j], room)
                || plan.slowed_on(path[anchor], path[j]) > slowed[j + 1] - slowed[anchor]
            {
                break;
            }
            reach = j;
        }
        previous = Some(heading(path[anchor], path[reach]));
        legs.push(path[reach]);
        anchor = reach;
    }
    legs
}

#[cfg(test)]
mod tests {
    use super::*;

    const DOT: Hull = Hull {
        x: 0,
        y: 0,
        width: 128,
        length: 128,
    };

    const SLOOP: Hull = Hull {
        x: 0,
        y: -256,
        width: 384,
        length: 1280,
    };

    fn sea(land: &[(i32, i32, i32, i32)]) -> impl Fn(i32, i32) -> bool {
        let land = land.to_vec();
        move |x, y| {
            !land
                .iter()
                .any(|&(x1, y1, x2, y2)| (x1..=x2).contains(&x) && (y1..=y2).contains(&y))
        }
    }

    #[test]
    fn the_bow_of_a_sloop_reaches_seven_tiles_ahead() {
        let cells = Shape::of(&SLOOP).cells(0.0);
        let ys: Vec<f32> = cells.iter().map(|c| c.1).collect();
        assert_eq!(ys.first().copied(), Some(3.0));
        assert_eq!(ys.last().copied(), Some(-7.0));
        assert_eq!(Shape::of(&SLOOP).need, 3);
    }

    #[test]
    fn open_water_is_one_leg() {
        let route = sea_route(sea(&[]), (100, 100), (160, 130), &SLOOP, &[]).unwrap();
        assert_eq!(route, vec![(160, 130)]);
    }

    #[test]
    fn an_island_is_passed_with_the_whole_hull_clear() {
        let open = sea(&[(120, 80, 140, 120)]);
        let route = sea_route(&open, (100, 100), (160, 100), &SLOOP, &[]).unwrap();
        assert!(route.len() >= 2);
        assert_eq!(*route.last().unwrap(), (160, 100));
        let shape = Shape::of(&SLOOP);
        let plan = Plan::new(
            Chart::new(&open, (100, 100), (160, 100), shape.need + ROOM, MARGIN),
            &shape,
            [(100, 100), (160, 100)],
        );
        let mut from = (100, 100);
        for &leg in &route {
            assert!(plan.leg_fits(from, leg, 1), "{from:?} -> {leg:?}");
            from = leg;
        }
    }

    #[test]
    fn a_rock_seven_tiles_ahead_touches_the_bow() {
        let rock = sea(&[(100, 100, 100, 100)]);
        let shape = Shape::of(&SLOOP);
        let chart = Chart::new(&rock, (100, 120), (100, 90), shape.need + ROOM, MARGIN);
        let south = shape.cells(0.0);
        assert!(!chart.fits(&shape, &south, (100.5, 108.5)));
        assert!(chart.fits(&shape, &south, (100.5, 110.5)));
    }

    #[test]
    fn a_boat_at_sea_keeps_its_whole_hull_clear_from_the_first_tile() {
        let rocks = sea(&[(127, 122, 128, 123)]);
        let route = sea_route(&rocks, (126, 134), (126, 100), &SLOOP, &[]).unwrap();
        assert!(route.len() >= 2, "{route:?}");
    }

    #[test]
    fn a_berthed_boat_may_leave_past_the_dock() {
        let dock = sea(&[
            (100, 95, 110, 98),
            (100, 102, 110, 105),
            (111, 95, 111, 105),
        ]);
        assert!(sea_route(&dock, (105, 100), (40, 100), &SLOOP, &[]).is_ok());
    }

    #[test]
    fn a_gap_narrower_than_the_hull_is_refused() {
        let wall = sea(&[(140, -2000, 141, 97), (140, 102, 141, 2200)]);
        assert!(sea_route(&wall, (100, 100), (180, 100), &DOT, &[]).is_ok());
        assert_eq!(
            sea_route(&wall, (100, 100), (180, 100), &SLOOP, &[]),
            Err(SeaError::NoRoute)
        );
    }

    #[test]
    fn a_goal_on_land_ends_at_the_nearest_open_water() {
        let route = sea_route(
            sea(&[(150, 90, 200, 110)]),
            (100, 100),
            (155, 100),
            &SLOOP,
            &[],
        )
        .unwrap();
        assert_eq!(*route.last().unwrap(), (147, 100));
    }

    #[test]
    fn a_closed_lagoon_far_from_its_shore_has_no_route() {
        let ring = sea(&[
            (110, 60, 112, 140),
            (188, 60, 190, 140),
            (110, 60, 190, 62),
            (110, 138, 190, 140),
        ]);
        assert_eq!(
            sea_route(ring, (80, 100), (150, 100), &DOT, &[]),
            Err(SeaError::NoRoute)
        );
    }

    #[test]
    fn a_berth_the_hull_cannot_reach_is_approached_from_outside() {
        let ring = sea(&[
            (140, 80, 142, 120),
            (158, 80, 160, 120),
            (140, 80, 160, 82),
            (140, 118, 160, 120),
        ]);
        let route = sea_route(ring, (100, 100), (150, 100), &DOT, &[]).unwrap();
        let &(x, y) = route.last().unwrap();
        assert!(
            x < 140 && (x - 150).abs().max((y - 100).abs()) <= APPROACH,
            "{route:?}"
        );
    }

    #[test]
    fn a_detour_beyond_the_first_box_is_found() {
        let wall = sea(&[(-400, 118, 300, 122)]);
        let route = sea_route(wall, (100, 100), (100, 140), &DOT, &[]).unwrap();
        assert_eq!(*route.last().unwrap(), (100, 140));
        assert!(route.iter().any(|&(x, _)| x > 300), "{route:?}");
    }

    #[test]
    fn a_start_inland_is_not_at_sea() {
        assert_eq!(
            sea_route(
                sea(&[(90, 90, 110, 110)]),
                (100, 100),
                (160, 100),
                &SLOOP,
                &[]
            ),
            Err(SeaError::NotAtSea((100, 100)))
        );
    }

    fn clear_of(route: &[Tile], from: Tile, danger: Danger) -> bool {
        let mut at = (from.0 as f32, from.1 as f32);
        route.iter().all(|&(x, y)| {
            let (ax, ay) = at;
            let (bx, by) = (x as f32, y as f32);
            at = (bx, by);
            (0..=40).all(|i| {
                let t = i as f32 / 40.0;
                let (px, py) = (ax + (bx - ax) * t, ay + (by - ay) * t);
                let (dx, dy) = (px - danger.at.0 as f32, py - danger.at.1 as f32);
                dx * dx + dy * dy > (danger.radius * danger.radius) as f32
            })
        })
    }

    #[test]
    fn a_danger_on_the_way_is_passed_outside_its_radius() {
        let danger = Danger {
            at: (130, 100),
            radius: 8,
            slow: 0,
        };
        let route = sea_route(sea(&[]), (100, 100), (160, 100), &SLOOP, &[danger]).unwrap();
        assert_eq!(*route.last().unwrap(), (160, 100));
        assert!(clear_of(&route, (100, 100), danger), "{route:?}");
    }

    #[test]
    fn a_danger_over_either_end_is_ignored() {
        let over_boat = Danger {
            at: (102, 100),
            radius: 8,
            slow: 0,
        };
        let over_goal = Danger {
            at: (158, 100),
            radius: 8,
            slow: 0,
        };
        assert_eq!(
            sea_route(
                sea(&[]),
                (100, 100),
                (160, 100),
                &SLOOP,
                &[over_boat, over_goal]
            ),
            Ok(vec![(160, 100)])
        );
    }

    #[test]
    fn a_small_slow_patch_is_sailed_around() {
        let patch = Danger {
            at: (130, 100),
            radius: 2,
            slow: 4,
        };
        let route = sea_route(sea(&[]), (100, 100), (160, 100), &DOT, &[patch]).unwrap();
        assert_eq!(*route.last().unwrap(), (160, 100));
        assert!(clear_of(&route, (100, 100), patch), "{route:?}");
    }

    #[test]
    fn a_slow_band_too_long_to_go_around_is_crossed() {
        let band: Vec<Danger> = (-300..=500)
            .step_by(2)
            .map(|y| Danger {
                at: (130, y),
                radius: 1,
                slow: 2,
            })
            .collect();
        let route = sea_route(sea(&[]), (100, 100), (160, 100), &DOT, &band).unwrap();
        assert_eq!(*route.last().unwrap(), (160, 100));
        assert!(
            route.iter().all(|&(_, y)| (y - 100).abs() <= 3),
            "{route:?}"
        );
    }

    #[test]
    fn overlapping_slow_dangers_add_up() {
        let band = |copies: usize| -> Vec<Danger> {
            (80..=120)
                .step_by(2)
                .flat_map(|y| {
                    std::iter::repeat_n(
                        Danger {
                            at: (130, y),
                            radius: 1,
                            slow: 2,
                        },
                        copies,
                    )
                })
                .collect()
        };
        let wide = |route: &[Tile]| route.iter().any(|&(_, y)| (y - 100).abs() > 20);
        let once = sea_route(sea(&[]), (100, 100), (160, 100), &DOT, &band(1)).unwrap();
        assert!(!wide(&once), "{once:?}");
        let stacked = sea_route(sea(&[]), (100, 100), (160, 100), &DOT, &band(30)).unwrap();
        assert!(wide(&stacked), "{stacked:?}");
    }

    #[test]
    fn sea_room_is_the_distance_to_the_nearest_land() {
        let open = sea(&[(90, 90, 110, 110)]);
        assert_eq!(sea_room(&open, (100, 100)), 0);
        assert_eq!(sea_room(&open, (100, 113)), 3);
        assert_eq!(sea_room(&open, (113, 113)), 3);
        assert_eq!(sea_room(&open, (100, 200)), ROOM_MAX);
    }

    #[test]
    fn too_far_apart_is_refused() {
        assert_eq!(
            sea_route(sea(&[]), (0, 0), (3000, 0), &DOT, &[]),
            Err(SeaError::TooFar)
        );
    }
}

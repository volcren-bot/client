use std::{
    cmp::Reverse,
    collections::{BinaryHeap, HashMap, HashSet},
};

use crate::{
    collision::{
        Movement, REGION_SIZE, SQUARES, Square, TILES, WorldCollision, plane_index, square_index,
    },
    nav::{Closed, PLANES, Point, fold},
    pathfinding::{DIRECTIONS, straight_blocks},
};

enum SquareLabels {
    Few(Vec<u32>, Box<[u8; TILES]>),
    Many(Box<[u32; TILES]>),
}

impl SquareLabels {
    fn new() -> Self {
        Self::Few(Vec::new(), Box::new([0; TILES]))
    }

    fn get(&self, tile: usize) -> u32 {
        match self {
            Self::Few(labels, tiles) => tiles[tile]
                .checked_sub(1)
                .map_or(0, |i| labels[usize::from(i)]),
            Self::Many(tiles) => tiles[tile],
        }
    }

    fn set(&mut self, tile: usize, label: u32) {
        if let Self::Few(labels, _) = self
            && labels.last() != Some(&label)
            && labels.len() == usize::from(u8::MAX)
        {
            *self = Self::Many(Box::new(std::array::from_fn(|t| self.get(t))));
        }
        match self {
            Self::Few(labels, tiles) => {
                if labels.last() != Some(&label) {
                    labels.push(label);
                }
                tiles[tile] = labels.len() as u8;
            }
            Self::Many(tiles) => tiles[tile] = label,
        }
    }
}

type Labels = Option<Box<SquareLabels>>;

pub struct Landmasses {
    squares: Vec<Labels>,
    pub count: u32,
}

const STAND_BLOCKS: u16 = Movement::BLOCKS | Movement::NO_FLOOR;

fn standable(flags: Option<Movement>) -> bool {
    flags.is_some_and(|m| m.opened().0 & STAND_BLOCKS == 0)
}

fn step_onto(flags: Option<Movement>, sx: i32, sy: i32) -> bool {
    flags.is_some_and(|m| m.opened().0 & (STAND_BLOCKS | straight_blocks(sx, sy)) == 0)
}

fn label_at(squares: &[Labels], square: usize, tile: usize) -> u32 {
    squares[square]
        .as_ref()
        .map_or(0, |labels| labels.get(tile))
}

fn set_label(squares: &mut [Labels], square: usize, tile: usize, label: u32) {
    squares[square]
        .get_or_insert_with(|| Box::new(SquareLabels::new()))
        .set(tile, label);
}

impl Landmasses {
    pub fn build(world: &WorldCollision, closed: &Closed) -> Self {
        let mut squares: Vec<Labels> = (0..PLANES as usize * SQUARES).map(|_| None).collect();
        let mut gated = vec![false; squares.len()];
        for &((x, y, plane), _) in closed {
            if let (Some(plane), Some((square, _))) = (plane_index(plane), square_index(x, y)) {
                gated[plane * SQUARES + square] = true;
            }
        }
        let mut count = 0;
        let mut stack: Vec<(i32, i32, usize)> = Vec::new();
        for (plane, labels) in squares.as_chunks_mut::<SQUARES>().0.iter_mut().enumerate() {
            for region in 0..SQUARES {
                let square = world.square(plane, region);
                if matches!(square, Square::Missing) {
                    continue;
                }
                let (rx, ry) = (
                    (region >> 8) as i32 * REGION_SIZE,
                    (region & 0xff) as i32 * REGION_SIZE,
                );
                for tile in 0..TILES {
                    if label_at(labels, region, tile) != 0 || !standable(square.tile(tile)) {
                        continue;
                    }
                    count += 1;
                    set_label(labels, region, tile, count);
                    stack.push((
                        rx + tile as i32 / REGION_SIZE,
                        ry + tile as i32 % REGION_SIZE,
                        region,
                    ));
                    while let Some((x, y, here)) = stack.pop() {
                        let gated = gated[plane * SQUARES + here];
                        for &(sx, sy) in &DIRECTIONS[..4] {
                            let (nx, ny) = (x + sx, y + sy);
                            let Some((next, index)) = square_index(nx, ny) else {
                                continue;
                            };
                            if label_at(labels, next, index) != 0
                                || !step_onto(world.square(plane, next).tile(index), sx, sy)
                                || (gated && closed.contains(&((x, y, plane as i32), (sx, sy))))
                            {
                                continue;
                            }
                            set_label(labels, next, index, count);
                            stack.push((nx, ny, next));
                        }
                    }
                }
            }
        }
        Self { squares, count }
    }

    fn raw(&self, x: i32, y: i32, plane: i32) -> u32 {
        match (plane_index(plane), square_index(x, y)) {
            (Some(plane), Some((square, index))) => {
                label_at(&self.squares, plane * SQUARES + square, index)
            }
            _ => 0,
        }
    }

    fn raw_near(&self, x: i32, y: i32, plane: i32, radius: i32) -> u32 {
        for r in 0..=radius {
            for dx in -r..=r {
                for dy in -r..=r {
                    if dx.abs().max(dy.abs()) == r {
                        let landmass = self.raw(x + dx, y + dy, plane);
                        if landmass != 0 {
                            return landmass;
                        }
                    }
                }
            }
        }
        0
    }
}

const CLIMB_COST: u32 = 20;

struct Link {
    from: Point,
    to: Point,
    to_mass: u32,
    key: Option<String>,
    wilderness: bool,
}

pub struct Reach {
    pub known: Vec<bool>,
    pub groups: Vec<u32>,
    pub walks: Vec<u8>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Route {
    Unknown,
    None,
    Walk,
    Through(Point, Point),
}

fn distance(a: Point, b: Point) -> u32 {
    (a.0 - b.0)
        .unsigned_abs()
        .max((fold(a).1 - fold(b).1).unsigned_abs())
}

pub struct WorldMap {
    pub masses: Landmasses,
    links: Vec<Link>,
    by_mass: HashMap<u32, Vec<usize>>,
    radius: i32,
}

impl WorldMap {
    pub fn new(
        masses: Landmasses,
        rows: impl IntoIterator<Item = (Point, Point, Option<String>, bool)>,
        exits: impl IntoIterator<Item = (Point, Point)>,
        radius: i32,
    ) -> Self {
        let mut links = Vec::new();
        let mut by_mass: HashMap<u32, Vec<usize>> = HashMap::new();
        let mut link = |from: Point, to: Point, key: Option<String>, wilderness: bool| {
            let from_mass = masses.raw_near(from.0, from.1, from.2, radius);
            let to_mass = masses.raw_near(to.0, to.1, to.2, radius);
            if from_mass == 0 || to_mass == 0 || from_mass == to_mass {
                return;
            }
            by_mass.entry(from_mass).or_default().push(links.len());
            links.push(Link {
                from,
                to,
                to_mass,
                key,
                wilderness,
            });
        };
        for (from, to, key, wilderness) in rows {
            link(from, to, key, wilderness);
        }
        for (from, to) in exits {
            link(from, to, None, false);
        }
        Self {
            masses,
            links,
            by_mass,
            radius,
        }
    }

    pub fn route(
        &self,
        from: Point,
        to: Point,
        allowed: &HashSet<&str>,
        wilderness: bool,
    ) -> Route {
        let start = self.masses.raw_near(from.0, from.1, from.2, self.radius);
        let goal = self.masses.raw_near(to.0, to.1, to.2, self.radius);
        if start == 0 || goal == 0 {
            return Route::Unknown;
        }
        if start == goal {
            return Route::Walk;
        }
        let usable = |link: &Link| usable(link, allowed, wilderness);
        let mut heap = BinaryHeap::new();
        let mut seen = vec![false; self.links.len()];
        for &i in self.by_mass.get(&start).into_iter().flatten() {
            if usable(&self.links[i]) {
                heap.push(Reverse((
                    distance(from, self.links[i].from) + CLIMB_COST,
                    i,
                    i,
                )));
            }
        }
        while let Some(Reverse((cost, i, first))) = heap.pop() {
            if seen[i] {
                continue;
            }
            seen[i] = true;
            let link = &self.links[i];
            if link.to_mass == goal {
                let f = &self.links[first];
                return Route::Through(f.from, f.to);
            }
            for &next in self.by_mass.get(&link.to_mass).into_iter().flatten() {
                if !seen[next] && usable(&self.links[next]) {
                    let step = distance(link.to, self.links[next].from) + CLIMB_COST;
                    heap.push(Reverse((cost + step, next, first)));
                }
            }
        }
        Route::None
    }

    pub fn reach(&self, points: &[Point], wild: &[bool], allowed: &HashSet<&str>) -> Reach {
        let masses: Vec<u32> = points
            .iter()
            .map(|&(x, y, plane)| self.masses.raw_near(x, y, plane, self.radius))
            .collect();
        let mut distinct: Vec<u32> = masses.iter().copied().filter(|&m| m != 0).collect();
        distinct.sort_unstable();
        distinct.dedup();
        let index: HashMap<u32, usize> =
            distinct.iter().enumerate().map(|(i, &m)| (m, i)).collect();
        let width = distinct.len();
        let mut safe = vec![false; width * width];
        let mut anywhere = vec![false; width * width];
        for (row, &mass) in distinct.iter().enumerate() {
            for (wilderness, table) in [(false, &mut safe), (true, &mut anywhere)] {
                for reached in self.reached(mass, allowed, wilderness) {
                    if let Some(&column) = index.get(&reached) {
                        table[row * width + column] = true;
                    }
                }
            }
        }
        let mut group_of = vec![0u32; width];
        let mut groups = 0;
        for row in 0..width {
            if group_of[row] != 0 {
                continue;
            }
            groups += 1;
            group_of[row] = groups;
            for column in row + 1..width {
                if group_of[column] == 0 && safe[row * width + column] && safe[column * width + row]
                {
                    group_of[column] = groups;
                }
            }
        }
        let count = points.len();
        let mut walks = vec![0u8; (count * count).div_ceil(8)];
        for (i, &a) in masses.iter().enumerate() {
            for (j, &b) in masses.iter().enumerate() {
                let walkable = a == 0 || b == 0 || a == b || {
                    let cell = index[&a] * width + index[&b];
                    if wild[i] || wild[j] {
                        anywhere[cell]
                    } else {
                        safe[cell]
                    }
                };
                if walkable {
                    let bit = i * count + j;
                    walks[bit / 8] |= 1 << (bit % 8);
                }
            }
        }
        Reach {
            known: masses.iter().map(|&m| m != 0).collect(),
            groups: masses
                .iter()
                .map(|m| index.get(m).map_or(0, |&i| group_of[i]))
                .collect(),
            walks,
        }
    }

    fn reached(&self, start: u32, allowed: &HashSet<&str>, wilderness: bool) -> HashSet<u32> {
        let mut seen = HashSet::from([start]);
        let mut stack = vec![start];
        while let Some(mass) = stack.pop() {
            for &i in self.by_mass.get(&mass).into_iter().flatten() {
                let link = &self.links[i];
                if usable(link, allowed, wilderness) && seen.insert(link.to_mass) {
                    stack.push(link.to_mass);
                }
            }
        }
        seen
    }
}

fn usable(link: &Link, allowed: &HashSet<&str>, wilderness: bool) -> bool {
    (wilderness || !link.wilderness) && link.key.as_deref().is_none_or(|k| allowed.contains(k))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::collision::flag;

    fn world(door_at: Option<i32>) -> WorldCollision {
        let mut w = WorldCollision::default();
        w.add_square(0x0101);
        let (rx, ry) = (64, 64);
        for y in 0..64 {
            let blocked = if Some(y) == door_at {
                flag::OBJECT | flag::DOOR_OBJECT
            } else {
                flag::OBJECT
            };
            w.add(0, rx + 20, ry + y, blocked);
        }
        w
    }

    #[test]
    fn a_wall_splits_a_square_in_two_and_the_sides_are_numbered() {
        let l = Landmasses::build(&world(None), &Default::default());
        let (west, east) = (l.raw(64 + 5, 64 + 5, 0), l.raw(64 + 40, 64 + 5, 0));
        assert!(west != 0 && east != 0 && west != east);
        assert_eq!(l.count, 2 + 3, "and the three other planes are open");
        assert_eq!(l.raw(64 + 20, 64 + 5, 0), 0, "the wall itself has none");
        assert_eq!(l.raw(10, 10, 0), 0, "outside the map has none");
    }

    #[test]
    fn a_square_of_more_landmasses_than_a_byte_holds_keeps_them_all() {
        let mut w = WorldCollision::default();
        w.add_square(0x0101);
        for x in 0..64 {
            for y in 0..64 {
                if (x + y) % 2 == 1 {
                    w.add(0, 64 + x, 64 + y, flag::OBJECT);
                }
            }
        }
        let l = Landmasses::build(&w, &Default::default());
        assert_eq!(l.count, 2048 + 3);
        let mut seen = HashSet::new();
        for x in 0..64 {
            for y in 0..64 {
                let label = l.raw(64 + x, 64 + y, 0);
                if (x + y) % 2 == 1 {
                    assert_eq!(label, 0);
                } else {
                    assert!(label != 0 && seen.insert(label), "{x}, {y}: {label}");
                }
            }
        }
    }

    #[test]
    fn a_closed_door_joins_the_sides() {
        let l = Landmasses::build(&world(Some(30)), &Default::default());
        assert_eq!(l.raw(64 + 5, 64 + 5, 0), l.raw(64 + 40, 64 + 5, 0));
        assert_eq!(l.count, 1 + 3);
    }

    #[test]
    fn near_finds_the_closest_landmass() {
        let l = Landmasses::build(&world(None), &Default::default());
        assert_eq!(
            l.raw_near(64 + 20, 64 + 5, 0, 0),
            0,
            "the wall has none of its own"
        );
        assert_ne!(l.raw_near(64 + 20, 64 + 5, 0, 2), 0);
        assert_eq!(l.raw_near(10, 10, 0, 3), 0);
    }

    fn map(rows: Vec<(Point, Point, Option<String>, bool)>) -> WorldMap {
        WorldMap::new(
            Landmasses::build(&world(None), &Default::default()),
            rows,
            [],
            0,
        )
    }

    #[test]
    fn a_door_that_asks_splits_the_map_and_only_its_row_and_its_exit_cross() {
        let mut closed = Closed::default();
        let (inside, outside): (Point, Point) = ((64 + 20, 64 + 30, 0), (64 + 21, 64 + 30, 0));
        closed.insert((inside, (1, 0)));
        closed.insert((outside, (-1, 0)));
        let masses = Landmasses::build(&world(Some(30)), &closed);
        let (west, east) = (
            masses.raw(64 + 5, 64 + 5, 0),
            masses.raw(64 + 40, 64 + 5, 0),
        );
        assert!(west != 0 && east != 0 && west != east, "{west} {east}");
        let key = "door".to_owned();
        let map = WorldMap::new(
            masses,
            [(inside, outside, Some(key.clone()), false)],
            [(outside, inside)],
            0,
        );
        let (w, e) = ((64 + 5, 64 + 5, 0), (64 + 40, 64 + 5, 0));
        let none = HashSet::new();
        let allowed = HashSet::from([key.as_str()]);
        assert_eq!(
            map.route(w, e, &none, false),
            Route::None,
            "in needs the row"
        );
        assert_eq!(
            map.route(w, e, &allowed, false),
            Route::Through(inside, outside)
        );
        assert_eq!(
            map.route(e, w, &none, false),
            Route::Through(outside, inside),
            "out is free"
        );
        assert_eq!(
            walks(&map, &[w, e], &none),
            [[true, false], [true, true]],
            "and reach agrees"
        );
    }

    const WEST: Point = (64 + 5, 64 + 5, 0);
    const EAST: Point = (64 + 40, 64 + 5, 0);
    const WEST_DOOR: Point = (64 + 19, 64 + 9, 0);
    const EAST_DOOR: Point = (64 + 21, 64 + 9, 0);

    #[test]
    fn the_same_landmass_is_walked_and_nothing_between_two_is_no_way() {
        let m = map(vec![]);
        let none = Default::default();
        assert_eq!(
            m.route(WEST, (64 + 9, 64 + 9, 0), &none, false),
            Route::Walk
        );
        assert_eq!(m.route(WEST, EAST, &none, false), Route::None);
        assert_eq!(m.route(WEST, (10, 10, 0), &none, false), Route::Unknown);
    }

    #[test]
    fn a_route_takes_a_climb_in_its_direction_only() {
        let m = map(vec![(WEST_DOOR, EAST_DOOR, None, false)]);
        let none = Default::default();
        assert_eq!(
            m.route(WEST, EAST, &none, false),
            Route::Through(WEST_DOOR, EAST_DOOR)
        );
        assert_eq!(
            m.route(EAST, WEST, &none, false),
            Route::None,
            "it is one way"
        );
        assert_eq!(
            walks(&m, &[WEST, EAST], &none),
            [[true, true], [false, true]],
            "and so does reach"
        );
    }

    #[test]
    fn a_climb_that_asks_for_something_needs_allowing() {
        let m = map(vec![(WEST_DOOR, EAST_DOOR, Some("key".to_owned()), false)]);
        assert_eq!(m.route(WEST, EAST, &Default::default(), false), Route::None);
        let allowed = HashSet::from(["key"]);
        assert_eq!(
            m.route(WEST, EAST, &allowed, false),
            Route::Through(WEST_DOOR, EAST_DOOR)
        );
        assert_eq!(
            walks(&m, &[WEST, EAST], &Default::default()),
            [[true, false], [false, true]]
        );
        assert_eq!(
            walks(&m, &[WEST, EAST], &allowed),
            [[true, true], [false, true]]
        );
    }

    #[test]
    fn a_wilderness_climb_is_only_for_a_walk_there() {
        let m = map(vec![(WEST_DOOR, EAST_DOOR, None, true)]);
        assert_eq!(m.route(WEST, EAST, &Default::default(), false), Route::None);
        assert_eq!(
            m.route(WEST, EAST, &Default::default(), true),
            Route::Through(WEST_DOOR, EAST_DOOR)
        );
        let points = [WEST, EAST];
        let none = Default::default();
        let reach = |wild: [bool; 2]| m.reach(&points, &wild, &none).walks[0] & 0b10 != 0;
        assert!(!reach([false, false]));
        assert!(reach([false, true]), "a walk that ends there takes it");
        assert!(reach([true, false]), "and one that starts there");
    }

    fn walks(m: &WorldMap, points: &[Point], allowed: &HashSet<&str>) -> Vec<Vec<bool>> {
        let reach = m.reach(points, &vec![false; points.len()], allowed);
        let n = points.len();
        (0..n)
            .map(|i| {
                (0..n)
                    .map(|j| reach.walks[(i * n + j) / 8] & (1 << ((i * n + j) % 8)) != 0)
                    .collect()
            })
            .collect()
    }

    #[test]
    fn a_group_is_the_points_that_walk_to_each_other_both_ways() {
        let none = Default::default();
        let groups = |rows| {
            map(rows)
                .reach(&[WEST, EAST], &[false, false], &none)
                .groups
        };
        let one_way = groups(vec![(WEST_DOOR, EAST_DOOR, None, false)]);
        assert_ne!(one_way[0], one_way[1]);
        let both = groups(vec![
            (WEST_DOOR, EAST_DOOR, None, false),
            (EAST_DOOR, WEST_DOOR, None, false),
        ]);
        assert_eq!(both[0], both[1]);
        let wild = groups(vec![
            (WEST_DOOR, EAST_DOOR, None, true),
            (EAST_DOOR, WEST_DOOR, None, true),
        ]);
        assert_ne!(wild[0], wild[1], "a group never leans on the wilderness");
    }

    #[test]
    fn reach_knows_only_points_on_a_landmass_and_lets_them_walk_anywhere() {
        let m = map(vec![]);
        let outside = (10, 10, 0);
        let reach = m.reach(&[WEST, outside], &[false, false], &Default::default());
        assert_eq!(reach.known, [true, false]);
        assert_eq!(reach.groups, [1, 0]);
        assert_eq!(
            walks(&m, &[WEST, EAST, outside], &Default::default()),
            [[true, false, true], [false, true, true], [true, true, true]]
        );
    }
}

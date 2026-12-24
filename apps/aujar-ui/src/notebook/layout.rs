//! How the window is divided: a tree of parts beside and under each other. What is in a part is
//! not known here.

/// The strip between two parts.
pub(super) const SEAM: f32 = 5.;
/// How much of two parts the first one can have.
const PARTS: std::ops::RangeInclusive<f32> = 0.15..=0.85;

/// Where a new part goes, seen from the one that is there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Side {
    Left,
    Right,
    Up,
    Down,
}

impl Side {
    /// Under each other, not beside.
    pub(super) fn is_down(self) -> bool {
        matches!(self, Self::Up | Self::Down)
    }

    pub(super) fn is_before(self) -> bool {
        matches!(self, Self::Left | Self::Up)
    }
}

/// The side that a place in a part is near to, from 0 to 1 both ways; `None` in the middle.
pub(super) fn near(x: f32, y: f32) -> Option<Side> {
    [
        (x, Side::Left),
        (1. - x, Side::Right),
        (y, Side::Up),
        (1. - y, Side::Down),
    ]
    .into_iter()
    .min_by(|a, b| a.0.total_cmp(&b.0))
    .filter(|(far, _)| *far < 0.28)
    .map(|(_, side)| side)
}

#[derive(Debug, Clone, PartialEq)]
pub(super) enum Tree<T> {
    One(T),
    Two(Box<Two<T>>),
}

#[derive(Debug, Clone, PartialEq)]
pub(super) struct Two<T> {
    pub(super) down: bool,
    /// How much the first one has.
    pub(super) part: f32,
    pub(super) first: Tree<T>,
    pub(super) second: Tree<T>,
}

/// Left, top, width, height.
type Area = (f32, f32, f32, f32);

impl<T: Clone + PartialEq> Tree<T> {
    pub(super) fn is_whole(&self) -> bool {
        matches!(self, Self::One(_))
    }

    /// What is in the parts, from the first to the last.
    pub(super) fn all(&self) -> Vec<T> {
        match self {
            Self::One(one) => vec![one.clone()],
            Self::Two(two) => {
                let mut all = two.first.all();

                all.extend(two.second.all());
                all
            }
        }
    }

    /// Divide the part of `beside` with `new`: `false` when there is no such part.
    pub(super) fn put(&mut self, beside: &T, new: T, side: Side) -> bool {
        match self {
            Self::One(one) if one == beside => {
                let (old, new) = (Self::One(one.clone()), Self::One(new));
                let (first, second) = if side.is_before() {
                    (new, old)
                } else {
                    (old, new)
                };

                *self = Self::Two(Box::new(Two {
                    down: side.is_down(),
                    part: 0.5,
                    first,
                    second,
                }));
                true
            }
            Self::One(_) => false,
            Self::Two(two) => {
                two.first.put(beside, new.clone(), side) || two.second.put(beside, new, side)
            }
        }
    }

    /// Take a part away: what is beside it gets its room.
    pub(super) fn take_out(&mut self, gone: &T) -> bool {
        let Self::Two(two) = self else {
            return false;
        };
        let is_gone = |tree: &Self| matches!(tree, Self::One(one) if one == gone);

        if is_gone(&two.first) {
            *self = two.second.clone();
            true
        } else if is_gone(&two.second) {
            *self = two.first.clone();
            true
        } else {
            two.first.take_out(gone) || two.second.take_out(gone)
        }
    }

    pub(super) fn swap_in(&mut self, old: &T, new: &T) {
        match self {
            Self::One(one) if one == old => *one = new.clone(),
            Self::One(_) => {}
            Self::Two(two) => {
                two.first.swap_in(old, new);
                two.second.swap_in(old, new);
            }
        }
    }

    /// The first one in what gets the room of `at` when that goes.
    pub(super) fn heir(&self, at: &T) -> Option<T> {
        let Self::Two(two) = self else {
            return None;
        };
        let is_it = |tree: &Self| matches!(tree, Self::One(one) if one == at);

        if is_it(&two.first) {
            two.second.all().into_iter().next()
        } else if is_it(&two.second) {
            two.first.all().into_iter().next()
        } else {
            two.first.heir(at).or_else(|| two.second.heir(at))
        }
    }

    /// Which sides of the window the part of `at` lies on: left, top, right, bottom.
    pub(super) fn edges(&self, at: &T) -> Option<[bool; 4]> {
        match self {
            Self::One(one) => (one == at).then_some([true; 4]),
            Self::Two(two) => {
                let (first, second) = (two.first.edges(at), two.second.edges(at));
                let far = if two.down { 3 } else { 2 };

                first
                    .map(|mut edges| {
                        edges[far] = false;
                        edges
                    })
                    .or_else(|| {
                        second.map(|mut edges| {
                            edges[far - 2] = false;
                            edges
                        })
                    })
            }
        }
    }

    /// The two parts at a seam: `seam` leads there, `true` for each second one.
    fn at(&mut self, seam: &[bool]) -> Option<&mut Two<T>> {
        let Self::Two(two) = self else {
            return None;
        };

        match seam.split_first() {
            None => Some(two),
            Some((false, rest)) => two.first.at(rest),
            Some((true, rest)) => two.second.at(rest),
        }
    }

    /// Put a seam where the mouse is, in a window of this size.
    pub(super) fn slide(&mut self, seam: &[bool], (x, y): (f32, f32), (wide, high): (f32, f32)) {
        let mut area: Area = (0., 0., wide, high);

        for (at, second) in seam.iter().enumerate() {
            let Some(two) = self.at(&seam[..at]) else {
                return;
            };

            area = two.area(area, *second);
        }

        if let Some(two) = self.at(seam) {
            let part = if two.down {
                (y - area.1) / area.3.max(1.)
            } else {
                (x - area.0) / area.2.max(1.)
            };

            two.part = part.clamp(*PARTS.start(), *PARTS.end());
        }
    }

    /// Give both parts at a seam the same room.
    pub(super) fn even(&mut self, seam: &[bool]) {
        if let Some(two) = self.at(seam) {
            two.part = 0.5;
        }
    }
}

impl<T> Two<T> {
    /// The room of the first or the second one in `area`.
    fn area(&self, (x, y, wide, high): Area, second: bool) -> Area {
        let first = if self.down { high } else { wide } * self.part;

        match (self.down, second) {
            (true, false) => (x, y, wide, first),
            (true, true) => (x, y + first + SEAM, wide, high - first - SEAM),
            (false, false) => (x, y, first, high),
            (false, true) => (x + first + SEAM, y, wide - first - SEAM, high),
        }
    }
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;

    /// 1 2
    /// 3 4
    fn four() -> Tree<u8> {
        let mut tree = Tree::One(1);

        assert!(tree.put(&1, 3, Side::Down));
        assert!(tree.put(&1, 2, Side::Right));
        assert!(tree.put(&3, 4, Side::Right));
        assert!(!tree.put(&9, 5, Side::Right));
        tree
    }

    #[test]
    fn a_part_can_be_divided_on_every_side() {
        assert_eq!(four().all(), [1, 2, 3, 4]);

        let mut tree = four();

        tree.put(&2, 5, Side::Up);
        tree.put(&4, 6, Side::Left);
        assert_eq!(tree.all(), [1, 5, 2, 3, 6, 4]);
    }

    #[test]
    fn what_is_beside_gets_the_room() {
        let mut tree = four();

        assert_eq!(tree.heir(&1), Some(2));
        assert_eq!(tree.heir(&4), Some(3));
        assert!(tree.take_out(&1));
        assert_eq!(tree.heir(&2), Some(3));
        assert!(tree.take_out(&2) && tree.take_out(&3));
        assert_eq!(tree, Tree::One(4));
        assert!(!tree.take_out(&4), "the last one stays");
    }

    #[test]
    fn only_parts_at_the_edge_have_the_corners_of_the_window() {
        let tree = four();

        assert_eq!(tree.edges(&1), Some([true, true, false, false]));
        assert_eq!(tree.edges(&2), Some([false, true, true, false]));
        assert_eq!(tree.edges(&3), Some([true, false, false, true]));
        assert_eq!(tree.edges(&4), Some([false, false, true, true]));
        assert_eq!(Tree::One(1).edges(&1), Some([true; 4]));
    }

    #[test]
    fn a_seam_follows_the_mouse() {
        let mut tree = four();
        let part = |tree: &mut Tree<u8>, seam: &[bool]| tree.at(seam).unwrap().part;

        tree.slide(&[], (0., 300.), (1000., 1000.));
        assert!((part(&mut tree, &[]) - 0.3).abs() < 1e-4);
        // The one between 3 and 4.
        tree.slide(&[true], (700., 900.), (1000., 1000.));
        assert!((part(&mut tree, &[true]) - 0.7).abs() < 1e-4);
        assert!((part(&mut tree, &[false]) - 0.5).abs() < 1e-4);
        tree.slide(&[true], (5000., 0.), (1000., 1000.));
        assert!(part(&mut tree, &[true]) <= 0.85);
        tree.even(&[true]);
        assert!((part(&mut tree, &[true]) - 0.5).abs() < 1e-4);
    }

    #[test]
    fn a_tab_goes_to_the_side_it_is_held_at() {
        assert_eq!(near(0.1, 0.5), Some(Side::Left));
        assert_eq!(near(0.8, 0.45), Some(Side::Right));
        assert_eq!(near(0.5, 0.05), Some(Side::Up));
        assert_eq!(near(0.6, 0.9), Some(Side::Down));
        assert_eq!(near(0.5, 0.5), None);
    }
}

// endregion: --- Tests

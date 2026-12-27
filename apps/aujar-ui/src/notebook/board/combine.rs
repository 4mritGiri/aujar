//! Shapes made of others, as logos are: joined, cut out of each other, or only where they meet.

use super::BoardUi;
use aujar_vault::notes::board::{At, Element};
use i_overlay::{
    core::{fill_rule::FillRule, overlay_rule::OverlayRule},
    float::single::SingleFloatOverlay,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Mix {
    Join,
    /// Those above are cut out of the lowest.
    Cut,
    /// What all have in common.
    Meet,
    /// What only one of them has.
    Except,
}

/// Closed ways: the first is around, the others are holes in it.
type Shape = Vec<Vec<[f64; 2]>>;

/// One closed way around a shape: it goes into each hole and back the way it came.
fn one_way(shape: Shape) -> Vec<At> {
    let mut ways = shape.into_iter().filter(|way| way.len() > 2);
    let Some(mut out) = ways.next() else {
        return Vec::new();
    };

    out.extend(out.first().copied());

    for hole in ways {
        let far = |a: [f64; 2], b: [f64; 2]| (a[0] - b[0]).hypot(a[1] - b[1]);
        let nearest = out
            .iter()
            .enumerate()
            .flat_map(|(at, a)| {
                hole.iter()
                    .enumerate()
                    .map(move |(to, b)| (at, to, far(*a, *b)))
            })
            .min_by(|a, b| a.2.total_cmp(&b.2));

        if let Some((at, to, _)) = nearest {
            let mut way: Vec<[f64; 2]> = hole[to..].iter().chain(&hole[..=to]).copied().collect();

            way.push(out[at]);
            out.splice(at + 1..at + 1, way);
        }
    }

    out.into_iter().map(|[x, y]| (x, y)).collect()
}

/// The shapes that come of `rims`, the lowest first, and whether each has holes.
fn mixed(rims: &[Vec<At>], mix: Mix) -> Vec<(Vec<At>, bool)> {
    let points = |rim: &Vec<At>| -> Vec<[f64; 2]> { rim.iter().map(|at| [at.0, at.1]).collect() };
    let rule = match mix {
        Mix::Join => OverlayRule::Union,
        Mix::Cut => OverlayRule::Difference,
        Mix::Meet => OverlayRule::Intersect,
        Mix::Except => OverlayRule::Xor,
    };
    let Some((first, others)) = rims.split_first() else {
        return Vec::new();
    };
    // A way that crosses itself has no hole there; those of holes run the other way round.
    let start: Vec<Shape> = vec![vec![points(first)]];

    others
        .iter()
        .fold(start, |shapes, rim| {
            shapes.overlay(&points(rim), rule, FillRule::NonZero)
        })
        .into_iter()
        .map(|shape| {
            let holes = shape.len() > 1;

            (one_way(shape), holes)
        })
        .filter(|(way, _)| way.len() > 3)
        .collect()
}

impl BoardUi {
    /// The picked things with an inside, the lowest first.
    fn solids(&self) -> Vec<&Element> {
        self.board
            .elements
            .iter()
            .filter(|element| self.picked.contains(&element.id) && element.is_solid())
            .collect()
    }

    pub(super) fn can_combine(&self) -> bool {
        self.solids().len() > 1
    }

    /// Make one of the picked shapes; `false` when nothing would be left.
    pub(super) fn combine(&mut self, mix: Mix) -> bool {
        let solids: Vec<Element> = self.solids().into_iter().cloned().collect();
        let rims: Vec<Vec<At>> = solids.iter().filter_map(Element::rim).collect();
        let made = mixed(&rims, mix);
        let Some(lowest) = solids.first().filter(|_| !made.is_empty()) else {
            return false;
        };
        let ids: Vec<String> = solids.iter().map(|solid| solid.id.clone()).collect();
        let place = self
            .board
            .elements
            .iter()
            .position(|element| element.id == lowest.id)
            .unwrap_or(0);

        self.remember();
        self.picked.clear();

        for (at, (way, holes)) in made.into_iter().enumerate() {
            let mut shape = Element {
                kind: "line".to_owned(),
                roughness: 0.,
                roundness: None,
                points: Vec::new(),
                angle: 0.,
                ..lowest.clone()
            };

            shape.rest.clear();
            shape.design_like(lowest);
            shape.set_path(&way);

            if shape.background_color == "transparent" {
                shape.background_color.clone_from(&shape.stroke_color);
            }

            // Else the way into the holes would be seen.
            if holes {
                shape.stroke_color = "transparent".to_owned();
            }

            let id = self.board.add(shape);

            // Where the lowest was.
            if let Some(shape) = self.board.elements.pop() {
                self.board.elements.insert(place + at, shape);
            }

            self.picked.push(id);
        }

        self.board.remove(&ids);

        if self.picked.len() > 1 {
            let picked = self.picked.clone();

            self.board.group(&picked);
        }

        true
    }
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;

    fn square(x: f64, side: f64) -> Element {
        Element {
            kind: "rectangle".to_owned(),
            x,
            y: x,
            width: side,
            height: side,
            background_color: "#3b82f6".to_owned(),
            ..Element::default()
        }
    }

    fn board(shapes: &[Element]) -> BoardUi {
        let mut ui = BoardUi::parse("").unwrap();

        ui.picked = shapes
            .iter()
            .map(|shape| ui.board.add(shape.clone()))
            .collect();
        ui
    }

    /// How large its inside is.
    fn area(element: &Element) -> f64 {
        element
            .path()
            .windows(2)
            .map(|pair| pair[0].0 * pair[1].1 - pair[1].0 * pair[0].1)
            .sum::<f64>()
            .abs()
            / 2.
    }

    #[test]
    fn shapes_are_joined_and_cut() {
        for (mix, count, size) in [
            (Mix::Join, 1, 17_500.),
            (Mix::Cut, 1, 7_500.),
            (Mix::Meet, 1, 2_500.),
            (Mix::Except, 2, 15_000.),
        ] {
            let mut ui = board(&[square(0., 100.), square(50., 100.)]);

            assert!(ui.can_combine());
            assert!(ui.combine(mix));
            assert_eq!(ui.board.elements.len(), count, "{mix:?}");

            let all: f64 = ui.board.elements.iter().map(area).sum();

            assert!((all - size).abs() < 1., "{mix:?}: {all}");
            assert!(ui.board.elements.iter().all(Element::is_ring));
        }
    }

    #[test]
    fn a_hole_is_a_hole_and_can_be_cut_again() {
        let mut ui = board(&[square(0., 100.), square(25., 50.)]);

        assert!(ui.combine(Mix::Cut));

        let ring = &ui.board.elements[0];

        assert!((area(ring) - 7_500.).abs() < 1.);
        assert!(!ring.is_at((50., 50.), 1., false));
        assert!(ring.is_at((10., 50.), 1., false));

        let more = ui.board.add(square(90., 40.));

        ui.picked.push(more);
        assert!(ui.combine(Mix::Cut));
        assert!((area(&ui.board.elements[0]) - 7_400.).abs() < 1.);
    }

    #[test]
    fn what_would_leave_nothing_is_not_done() {
        let mut ui = board(&[square(0., 10.), square(50., 10.)]);

        assert!(!ui.combine(Mix::Meet));
        assert_eq!(ui.board.elements.len(), 2);
    }
}

// endregion: --- Tests

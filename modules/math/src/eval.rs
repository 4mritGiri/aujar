//! Works a tree out.

use crate::{
    parser::{Cells, Function, Many, Op, Tree},
    value::{Kind, Trouble, Value},
};

/// Where the names and the cells of a sum have their values.
pub trait Scope {
    fn name(&self, name: &str) -> Option<Value>;

    /// The numbers in the lines above.
    fn run(&self) -> &[Value] {
        &[]
    }

    /// One cell; an empty one is 0.
    fn cell(&self, row: usize, column: usize) -> Result<Value, Trouble> {
        let _ = (row, column);

        Ok(Value::plain(0.))
    }

    /// The numbers in these cells. Words in them do not count.
    fn cells(&self, cells: &Cells) -> Result<Vec<Value>, Trouble> {
        let _ = cells;

        Ok(Vec::new())
    }

    /// The cell of a column in the row of the sum.
    fn beside(&self, column: usize) -> Result<Value, Trouble> {
        self.cell(0, column)
    }
}

/// Nearly nothing, left by a sine that is nothing.
fn cleaned(number: f64) -> f64 {
    if number.abs() < 1e-14 { 0. } else { number }
}

fn call(function: Function, value: Value, places: Option<f64>) -> Result<Value, Trouble> {
    // These keep what the number is of.
    let same: Option<fn(f64) -> f64> = match function {
        Function::Abs => Some(f64::abs),
        Function::Floor => Some(f64::floor),
        Function::Ceil => Some(f64::ceil),
        _ => None,
    };

    if let Some(same) = same {
        return Ok(Value {
            number: same(value.number),
            ..value
        });
    }

    if function == Function::Round {
        let by = 10_f64.powi(places.unwrap_or(0.).clamp(-15., 15.) as i32);

        return Ok(Value {
            number: (value.number * by).round() / by,
            ..value
        });
    }

    let number = value.bare()?;

    if matches!(function, Function::Ln | Function::Log | Function::Log2) && number <= 0. {
        return Err(Trouble::NoNumber);
    }

    Ok(Value::plain(match function {
        Function::Sqrt => number.sqrt(),
        Function::Cbrt => number.cbrt(),
        Function::Sin => cleaned(number.sin()),
        Function::Cos => cleaned(number.cos()),
        Function::Tan if cleaned(number.cos()) == 0. => return Err(Trouble::NoNumber),
        Function::Tan => cleaned(number.tan()),
        Function::Asin => number.asin(),
        Function::Acos => number.acos(),
        Function::Atan => number.atan(),
        Function::Ln => number.ln(),
        Function::Log => number.log10(),
        Function::Log2 => number.log2(),
        Function::Exp => number.exp(),
        Function::Abs | Function::Floor | Function::Ceil | Function::Round => number,
    }))
}

fn gather(many: Many, values: &[Value]) -> Result<Value, Trouble> {
    let Some((first, rest)) = values.split_first() else {
        return Ok(Value::plain(0.));
    };

    match many {
        Many::Count => Ok(Value::plain(values.len() as f64)),
        Many::Sum | Many::Average => {
            let mut sum = *first;

            for value in rest {
                sum.number += sum.alike(*value)?;
            }

            if many == Many::Average {
                sum.number /= values.len() as f64;
            }

            Ok(sum)
        }
        Many::Least | Many::Most => {
            let mut best = *first;

            for value in rest {
                let less = value.number < value.alike(best)?;

                if less == (many == Many::Least) {
                    best = *value;
                }
            }

            Ok(best)
        }
    }
}

pub fn work(tree: &Tree, scope: &dyn Scope) -> Result<Value, Trouble> {
    let value = match tree {
        Tree::Number(number) => Value::plain(*number),
        Tree::Percent(of) => Value::percent(work(of, scope)?.bare()?),
        Tree::Degrees(of) => Value::plain(work(of, scope)?.bare()?.to_radians()),
        Tree::Measure(of, unit) => Value::of(work(of, scope)?.bare()?, unit),
        // The reader only takes names that are known.
        Tree::Name(name) => scope.name(name).ok_or(Trouble::NoNumber)?,
        Tree::Negative(of) => {
            let value = work(of, scope)?;

            Value {
                number: -value.number,
                ..value
            }
        }
        Tree::Pair(op, a, b) => {
            let (a, b) = (work(a, scope)?, work(b, scope)?);

            match op {
                Op::Plus => a.plus(b, false)?,
                Op::Minus => a.plus(b, true)?,
                Op::Times => a.times(b)?,
                Op::Over => a.over(b)?,
                Op::Power => a.power(b)?,
                // Of a percentage or a part: `15% of 800`, `1/3 of 90`.
                Op::Of => match a.kind {
                    Kind::Percent => Value {
                        number: b.number * a.number / 100.,
                        ..b
                    },
                    _ => a.times(b)?,
                },
                Op::Off | Op::On if a.kind != Kind::Percent => return Err(Trouble::NoNumber),
                Op::Off => b.plus(a, true)?,
                Op::On => b.plus(a, false)?,
            }
        }
        Tree::Convert(of, unit) => work(of, scope)?.converted(unit)?,
        Tree::Call(function, of, places) => {
            let places = match places {
                Some(places) => Some(work(places, scope)?.bare()?),
                None => None,
            };

            call(*function, work(of, scope)?, places)?
        }
        Tree::Many(many, parts) => {
            let mut values = Vec::new();

            for part in parts {
                match part {
                    Tree::Cells(cells) => values.extend(scope.cells(cells)?),
                    part => values.push(work(part, scope)?),
                }
            }

            gather(*many, &values)?
        }
        Tree::Run(many) => gather(*many, scope.run())?,
        Tree::Cell(row, column) => scope.cell(*row, *column)?,
        Tree::Cells(Cells::Column(column)) => scope.beside(*column)?,
        Tree::Cells(_) => return Err(Trouble::NoNumber),
    };

    value.checked()
}

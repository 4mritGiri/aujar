//! Sums written among words. `240 * 1.13 =` in a note has an answer, `rent = 25000` a name
//! for later lines, and a table cell `=Price * Qty` a value.
//!
//! [`lexer`] cuts a line into tokens, [`parser`] makes a tree of them, [`eval`] works it out,
//! and [`sheet`] does that for a whole note from top to bottom, again only for lines whose
//! words or numbers changed. [`graph`] draws equations with `x` and `y`. [`tex`] reads
//! formulas, and [`mathml`] writes them for a browser. Nothing here knows how it is shown.

pub mod eval;
pub mod graph;
pub mod lexer;
pub mod mathml;
pub mod parser;
pub mod sheet;
pub mod table;
pub mod tex;
pub mod units;
pub mod value;

pub use sheet::{Answer, Follow, Line, Row, Sheet, names_given, rows_of};
pub use table::{Cell, Place};
pub use value::{Options, Trouble, Value};

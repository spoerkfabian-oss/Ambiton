//! One module per sound category. A generator is a fixed-size struct whose
//! `new` and `next_frame` never allocate, lock or block.

pub mod footstep;
pub mod impact;
pub mod laser;
pub mod stone;
pub mod ui;
pub mod whoosh;
pub mod wind;

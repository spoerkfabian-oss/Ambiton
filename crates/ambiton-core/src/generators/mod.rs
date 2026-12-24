//! One module per sound category. A generator is a fixed-size struct whose
//! `new` and `next_frame` never allocate, lock or block.

pub mod ambience;
pub mod engine_designs;
pub mod footstep;
pub mod impact;
pub mod laser;
pub mod motor;
pub mod pipe;
pub mod rumble;
pub mod stone;
pub mod ui;
pub mod whoosh;

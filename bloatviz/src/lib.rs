#![allow(unstable_name_collisions)] // To prevent `Itertools::intersperse` causing a warning
#![doc = include_str!("../../README.md")]
#![doc = include_str!("../doc/diagram-walkthrough.md")]
pub mod audit;
pub mod cli;
pub mod extract;
pub mod generate;
mod legacy;
pub mod style;
mod tree;
mod util;

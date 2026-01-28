#![cfg_attr(docsrs, feature(doc_auto_cfg))]
#![allow(unstable_name_collisions)] // To prevent `Itertools::intersperse` causing a warning
#![doc = include_str!("../doc/readme.md")]
#![doc = include_str!("../doc/diagram-walkthrough.md")]
pub mod cli;
pub mod extract;
pub mod generate;
pub mod style;
mod tree;
mod util;

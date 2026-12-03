//! The sanitiser's attack tests and its review rounds (E11d), one test target with a module
//! for each, so the crate's target count (which `cargo fmt` passes on one command line) stays
//! small.

#[path = "../common/mod.rs"]
mod common;

mod attacks;
mod outside;
mod review2;
mod review3;
mod review4;
mod review5;
mod review6;

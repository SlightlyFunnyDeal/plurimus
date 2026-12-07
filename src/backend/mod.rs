//! The terminals an app presents to: a live terminal through crossterm, or
//! a browser canvas.

#[cfg(feature = "crossterm")]
pub mod crossterm;
#[cfg(feature = "web")]
pub mod web;

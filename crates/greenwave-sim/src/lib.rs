//! Green Wave's simulation: what is true about a district's roads, the traffic on them and what
//! the engineer has changed. It draws nothing and reads no input.
//!
//! A [`plan::District`] is made from an OpenStreetMap file ([`import`]). A [`world::World`] is an
//! hour of traffic on it under a [`plan::Plan`]. The same district, hour, seed and commands at the
//! same ticks give the same traffic, which is what saves, trials and tests rest on.

pub mod book;
pub mod bus;
pub mod controller;
pub mod count;
pub mod demand;
pub mod engineer;
pub mod foot;
pub mod geometry;
pub mod hash;
pub mod import;
pub mod lesson;
pub mod measure;
pub mod network;
pub mod plan;
pub mod pupil;
pub mod replay;
pub mod route;
pub mod scenario;
pub mod scenery;
pub mod section;
pub mod signal;
pub mod sketch;
pub mod trial;
pub mod vehicle;
pub mod wave;
pub mod world;
pub mod yard;

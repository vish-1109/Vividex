#![allow(unsafe_code)]

pub mod client;
pub mod ffi;
pub mod render;

pub use client::{MpvClient, MpvEvent, PropertyValue, TrackInfo};
pub use render::{MpvRenderContext, RenderWakeCallback};

//! The screen region source: one window's captured frames, a region of them,
//! and the checks that read a value from that region.
//!
//! Capture is the only part that needs the operating system, so it sits
//! behind the [`Capture`] trait. Everything else here is portable Rust over a
//! cropped [`Image`] and gives the same result on every platform.
//! `wiki/Screen-regions.md` describes the source and its checks.

#![forbid(unsafe_code)]

pub mod check;
pub mod click;
pub mod detect;
pub mod digits;
pub mod find;
pub mod mask;
pub mod place;
pub mod saved;
pub mod scale;
pub mod settle;
pub mod text;
pub mod workings;

mod capture;
mod frames;
mod image;
mod layout;
mod masked;
mod placed;
mod resample;

pub use capture::{
    Capture, CaptureSession, Crop, Frame, FrameHandler, NoSession, content, content_on_screen,
    grab, in_frame, run_capture,
};
pub use frames::{
    FrameSource, Handler, NextFrame, Wake, composed_ago, first_frames, run_frames,
};
pub use image::{
    EmptyRegion, FrameBuffer, Image, ImageError, LARGEST_PICTURE, OutsideWindow, Region, Rgb, Size,
};
pub use layout::{Layout, Placement};
pub use placed::{FrameMeaning, Placed};

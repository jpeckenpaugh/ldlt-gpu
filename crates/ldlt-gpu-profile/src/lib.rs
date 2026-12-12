//! Named deterministic Lodolite GPU Profile v0.1 workloads.
//!
//! This is an application/demo crate, not a published core. It owns the exact
//! scenes that the native evidence tests and the web (wasm) bridge both call,
//! so the two paths cannot drift. Every workload returns a tightly packed RGBA8
//! frame, a SHA-256 over those exact bytes, dimensions and deterministic
//! counters.
//!
//! The crate is `no_std` + `alloc` and forbids unsafe. It depends only on
//! `ldlt-gles` by path.
//!
//! # Workloads
//!
//! | Function | Frame | Named features |
//! |---|---|---|
//! | [`graphics_v01`] | 320x320 | indexed strip, culling, near-plane clipping, mip sampling, depth/stencil texture, MRT draw-buffer selection, blit |
//! | [`glsl_v01`] | 256x256 | loops, function, array, struct, switch, logical ops, ivec/bvec, mat2/3/4, `gl_FragCoord` |
//! | [`compute_v01`] | 128x128 | `SobelMagnitude`, optional `TileDiffMax`, deterministic SSBO input |
//!
//! Compute here is the deterministic native/wasm CPU compute profile. It is
//! never WebGL2 and no workload claims GPU/WebGPU execution.

#![no_std]
#![forbid(unsafe_code)]

extern crate alloc;

mod compute;
mod glsl;
mod graphics;
mod sha256;

use alloc::vec::Vec;
use ldlt_gles::compute::ComputeCounters;
use ldlt_gles::{Context, Counters};

pub use compute::{
    compute_sobel_v01, compute_tilediff_v01, compute_v01, ComputeWorkload, COMPUTE_HEIGHT,
    COMPUTE_SHA256, COMPUTE_WIDTH, TILEDIFF_SHA256,
};
pub use glsl::{glsl_v01, GLSL_HEIGHT, GLSL_SHA256, GLSL_WIDTH};
pub use graphics::{
    graphics_v01, graphics_v01_render, GraphicsRender, GRAPHICS_HEIGHT, GRAPHICS_SHA256,
    GRAPHICS_WIDTH,
};

/// A tightly packed top-left-origin RGBA8 frame plus its exact digest.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Frame {
    pub width: u32,
    pub height: u32,
    /// Exactly `width * height * 4` bytes.
    pub pixels: Vec<u8>,
    /// SHA-256 over [`Frame::pixels`].
    pub sha256: [u8; 32],
}

impl Frame {
    pub(crate) fn from_pixels(width: u32, height: u32, pixels: Vec<u8>) -> Self {
        let sha256 = sha256::sha256(&pixels);
        Frame {
            width,
            height,
            pixels,
            sha256,
        }
    }

    /// Lower-case hexadecimal SHA-256 of the frame bytes.
    pub fn sha256_hex(&self) -> alloc::string::String {
        sha256::hex(&self.sha256)
    }

    /// Read the default framebuffer into a [`Frame`].
    pub(crate) fn read_default(ctx: &Context) -> Result<Self, ldlt_gles::Error> {
        let (width, height) = ctx.dimensions();
        let mut pixels = alloc::vec![0u8; width as usize * height as usize * 4];
        ctx.read_pixels(0, 0, width, height, &mut pixels)?;
        Ok(Self::from_pixels(width, height, pixels))
    }
}

/// Result of a graphics or shader workload.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GraphicsResult {
    pub frame: Frame,
    /// Counters after the final draw/composite, before readback.
    pub counters: Counters,
}

/// Result of a compute workload.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ComputeResult {
    pub frame: Frame,
    /// Deterministic compute counters for the dispatch.
    pub counters: ComputeCounters,
}

//! `glsl-v01`: a deterministic 256x256 shader workload.
//!
//! The fragment shader exercises the accepted Sprint 3 language surface:
//! `for` loops, a user function, a local array, a struct, `switch`, logical
//! `&&`, `ivec2`/`bvec2`, `mat2`/`mat3`/`mat4` and `gl_FragCoord`. The frame is
//! pinned by SHA-256.

use alloc::vec::Vec;

use ldlt_gles::*;

use crate::{Frame, GraphicsResult};

pub const GLSL_WIDTH: u32 = 256;
pub const GLSL_HEIGHT: u32 = 256;

/// Pinned SHA-256 of the final 256x256 RGBA8 frame.
pub const GLSL_SHA256: &str = "f41d259598496738f4352b8aafab1108b98dc2e1056fd66791138a4402a50d01";

const VERTEX: &str = r#"#version 300 es
in vec2 a_pos;
uniform mat4 u_mvp;
out vec2 v_uv;
void main() {
    gl_Position = u_mvp * vec4(a_pos, 0.0, 1.0);
    v_uv = a_pos;
}
"#;

const FRAGMENT: &str = r#"#version 300 es
precision mediump float;
in vec2 v_uv;
out vec4 frag_color;

struct Cell {
    int x;
    int y;
};

int classify(int value) {
    if (value > 6 || value == 3) {
        return 3;
    }
    return value;
}

float factor_for(int value) {
    float factor = 0.0;
    for (int i = 0; i < 4; i = i + 1) {
        if (i == value) {
            factor = float(i) / 8.0;
        }
    }
    return factor;
}

void main() {
    Cell cell = Cell(int(gl_FragCoord.x), int(gl_FragCoord.y));
    int table[4] = int[4](1, 3, 5, 7);
    ivec2 cell_index = ivec2(cell.x / 8, cell.y / 8);
    bvec2 inside = bvec2(cell_index.x >= 0, cell_index.y >= 0);
    int index = (cell_index.x + cell_index.y) - ((cell_index.x + cell_index.y) / 4) * 4;
    int value = table[index];
    int kind = classify(value);
    float factor = 0.0;
    switch (kind) {
        case 3:
            factor = factor_for(4) + 0.25;
            break;
        case 5:
            factor = 0.5;
            break;
        case 7:
            factor = 0.25;
            break;
        default:
            factor = 0.0;
    }
    if (inside.x && inside.y) {
        factor = min(factor, 0.75);
    }
    mat2 m2 = mat2(1.0, 0.0, 0.0, 1.0);
    mat3 m3 = mat3(1.0);
    mat4 m4 = mat4(1.0);
    vec2 uv2 = m2 * v_uv;
    vec3 tint = m3 * vec3(factor, float(index) / 4.0, 1.0 - factor);
    vec4 offset = m4 * vec4(uv2, 0.0, 0.0);
    frag_color = vec4(tint + vec3(offset.z), 1.0);
}
"#;

fn floats(values: &[f32]) -> Vec<u8> {
    let mut out = Vec::with_capacity(values.len() * 4);
    for value in values {
        out.extend_from_slice(&value.to_le_bytes());
    }
    out
}

/// Render `glsl-v01` and return its exact frame, digest and counters.
pub fn glsl_v01() -> Result<GraphicsResult, Error> {
    let (w, h) = (GLSL_WIDTH, GLSL_HEIGHT);
    let mut ctx = Context::new(w, h)?;
    ctx.set_viewport(0, 0, w, h)?;

    let buffer = ctx.create_buffer();
    ctx.buffer_data(
        buffer,
        &floats(&[
            0.0, 0.0, w as f32, 0.0, 0.0, h as f32, 0.0, h as f32, w as f32, 0.0, w as f32,
            h as f32,
        ]),
        Usage::Static,
    )?;
    let vao = ctx.create_vao();
    ctx.vertex_attrib(vao, 0, buffer, 2, 8, 0, 0)?;

    let program = ctx
        .create_program_from_source(VERTEX, FRAGMENT)
        .map_err(|_| Error::InvalidParameter)?;
    ctx.use_program(program)?;
    ctx.set_uniform_mat4("u_mvp", &ortho_pixels(w, h))?;
    ctx.bind_vao(vao)?;
    ctx.clear(ClearMask::COLOR, [0.0, 0.0, 0.0, 1.0], 1.0, 0)?;
    ctx.draw_arrays(Mode::Triangles, 0, 6)?;

    let frame = Frame::read_default(&ctx)?;
    let counters = ctx.counters();
    Ok(GraphicsResult { frame, counters })
}

//! `graphics-v01`: a deterministic 320x320 scene for the v0.1 graphics profile.
//!
//! The scene deliberately exercises the Sprint 1 and Sprint 2A features:
//! indexed triangle-strip drawing through an element buffer, back-face culling,
//! a near-plane clipped triangle, mipmapped texture sampling, a
//! `Depth24Stencil8` texture attachment, stencil masking, two colour
//! attachments with `draw_buffers` selection, framebuffer blit and a textured
//! composite of the second attachment.
//!
//! Every value is fixed. There is no clock, no randomness and no host state.

use alloc::vec::Vec;

use ldlt_gles::*;

use crate::{Frame, GraphicsResult};

pub const GRAPHICS_WIDTH: u32 = 320;
pub const GRAPHICS_HEIGHT: u32 = 320;

/// Pinned SHA-256 of the final 320x320 RGBA8 frame.
pub const GRAPHICS_SHA256: &str =
    "d0ced4cbe71be9ac94c0a04e8257a2eb817bd00528d450c0584e5dde7e0035f7";

const SOLID_VERTEX: &str = r#"#version 300 es
in vec4 a_pos;
uniform vec4 u_color;
out vec4 v_color;
void main() {
    gl_Position = a_pos;
    v_color = u_color;
}
"#;

const SOLID_FRAGMENT: &str = r#"#version 300 es
precision mediump float;
in vec4 v_color;
out vec4 o_color;
void main() {
    o_color = v_color;
}
"#;

/// A rendered graphics scene, kept together with its context so tests and the
/// bridge can snapshot or restore the exact state.
pub struct GraphicsRender {
    pub context: Context,
    pub result: GraphicsResult,
}

fn floats(values: &[f32]) -> Vec<u8> {
    let mut out = Vec::with_capacity(values.len() * 4);
    for value in values {
        out.extend_from_slice(&value.to_le_bytes());
    }
    out
}

fn shader_program(ctx: &mut Context, vertex: &str, fragment: &str) -> Result<ProgramId, Error> {
    ctx.create_program_from_source(vertex, fragment)
        .map_err(|_| Error::InvalidParameter)
}

fn solid_quad(ctx: &mut Context, x0: f32, y0: f32, x1: f32, y1: f32) -> VaoId {
    let buffer = ctx.create_buffer();
    ctx.buffer_data(
        buffer,
        &floats(&[
            x0, y0, x1, y0, x0, y1, // triangle 1
            x0, y1, x1, y0, x1, y1, // triangle 2
        ]),
        Usage::Static,
    )
    .expect("static quad buffer");
    let vao = ctx.create_vao();
    ctx.vertex_attrib(vao, 0, buffer, 2, 8, 0, 0)
        .expect("quad attribute");
    vao
}

fn textured_quad(ctx: &mut Context, x0: f32, y0: f32, x1: f32, y1: f32, u1: f32, v1: f32) -> VaoId {
    let buffer = ctx.create_buffer();
    ctx.buffer_data(
        buffer,
        &floats(&[
            x0, y0, 0.0, 0.0, x1, y0, u1, 0.0, x0, y1, 0.0, v1, x0, y1, 0.0, v1, x1, y0, u1, 0.0,
            x1, y1, u1, v1,
        ]),
        Usage::Static,
    )
    .expect("static textured buffer");
    let vao = ctx.create_vao();
    ctx.vertex_attrib(vao, 0, buffer, 2, 16, 0, 0)
        .expect("textured position attribute");
    ctx.vertex_attrib(vao, 1, buffer, 2, 16, 8, 0)
        .expect("textured uv attribute");
    vao
}

fn checker_texture(ctx: &mut Context) -> TextureId {
    let texture = ctx.create_texture_2d_levels(8, 8, Format::Rgba8, 4);
    let mut data = Vec::with_capacity(8 * 8 * 4);
    for y in 0..8u32 {
        for x in 0..8u32 {
            let checker = (x + y) % 2 == 0;
            let r = if checker { 230u8 } else { 25 };
            let g = (40 + x * 20) as u8;
            let b = (30 + y * 22) as u8;
            data.extend_from_slice(&[r, g, b, 255]);
        }
    }
    ctx.texture_sub_image(texture, 0, 0, 0, 0, 8, 8, &data)
        .expect("mip level 0 upload");
    ctx.generate_mipmap(texture).expect("generate mip chain");
    texture
}

/// Render `graphics-v01` and return both context and result.
pub fn graphics_v01_render() -> Result<GraphicsRender, Error> {
    let (w, h) = (GRAPHICS_WIDTH, GRAPHICS_HEIGHT);
    let mut ctx = Context::new(w, h)?;
    let projection = ortho_pixels(w, h);

    // Offscreen scene: two colour attachments plus a real depth/stencil
    // texture. Clear each colour attachment through draw-buffer selection.
    let color0 = ctx.create_texture_2d(w, h, Format::Rgba8);
    let color1 = ctx.create_texture_2d(w, h, Format::Rgba8);
    let depth = ctx.create_texture_2d(w, h, Format::Depth24Stencil8);
    let fbo = ctx.create_framebuffer();
    ctx.framebuffer_texture_2d(fbo, Attachment::Color0, color0, 0, 0)?;
    ctx.framebuffer_texture_2d(fbo, Attachment::Color1, color1, 0, 0)?;
    ctx.framebuffer_texture_2d(fbo, Attachment::DepthStencil, depth, 0, 0)?;
    ctx.bind_framebuffer(Some(fbo))?;
    ctx.set_viewport(0, 0, w, h)?;
    ctx.draw_buffers([true, false, false, false]);
    ctx.clear(ClearMask::ALL, [0.055, 0.070, 0.110, 1.0], 1.0, 0)?;
    ctx.draw_buffers([false, true, false, false]);
    ctx.clear(ClearMask::COLOR, [0.0, 0.0, 0.0, 1.0], 1.0, 0)?;
    ctx.draw_buffers([true, false, false, false]);

    // Mipmapped backdrop. UV span 80 over 320 pixels selects a mip level, so
    // both `generate_mipmap` and LOD/min filtering are exercised.
    let mip = checker_texture(&mut ctx);
    ctx.sampler(mip, Filter::Linear, Filter::Nearest, Wrap::Repeat)?;
    let textured = ctx.create_program(BuiltinProgram::Textured);
    ctx.use_program(textured)?;
    ctx.uniform_mat4(Uniform::Mvp, &projection)?;
    ctx.bind_texture(0, Some(mip))?;
    let backdrop = textured_quad(&mut ctx, 0.0, 0.0, w as f32, h as f32, 80.0, 80.0);
    ctx.bind_vao(backdrop)?;
    ctx.draw_arrays(Mode::Triangles, 0, 6)?;
    ctx.bind_texture(0, None)?;

    // Near-plane clipping and a depth-ordered pair. Fixed clip-space source
    // keeps the case independent of the built-in pixel-space matrix path.
    let clip_program = shader_program(&mut ctx, SOLID_VERTEX, SOLID_FRAGMENT)?;
    ctx.use_program(clip_program)?;
    let clip_buffer = ctx.create_buffer();
    let mut clip_vertices = Vec::with_capacity(15 * 4);
    // Near-clipped triangle: apex is behind the near plane; the visible band
    // survives clipping. Top-left region.
    clip_vertices.extend_from_slice(&[
        -1.0, -1.0, 0.0, 1.0, 0.0, -1.0, 0.0, 1.0, -0.5, 1.0, -3.0, 1.0,
    ]);
    // Far and near quads in the same NDC region, drawn far first then near.
    let quad = [0.375, -0.8125, 0.875, -0.375];
    for z in [0.8f32, 0.2] {
        clip_vertices.extend_from_slice(&[
            quad[0], quad[1], z, 1.0, quad[2], quad[1], z, 1.0, quad[0], quad[3], z, 1.0, quad[0],
            quad[3], z, 1.0, quad[2], quad[1], z, 1.0, quad[2], quad[3], z, 1.0,
        ]);
    }
    ctx.buffer_data(clip_buffer, &floats(&clip_vertices), Usage::Static)?;
    let clip_vao = ctx.create_vao();
    ctx.vertex_attrib(clip_vao, 0, clip_buffer, 4, 16, 0, 0)?;
    ctx.bind_vao(clip_vao)?;

    ctx.set_depth_test(true);
    ctx.depth_func(Compare::Less);
    ctx.depth_write(true);
    ctx.set_uniform_vec4("u_color", [0.80, 0.20, 0.20, 1.0])?;
    ctx.draw_arrays(Mode::Triangles, 3, 6)?;
    ctx.set_uniform_vec4("u_color", [0.20, 0.80, 0.35, 1.0])?;
    ctx.draw_arrays(Mode::Triangles, 9, 6)?;
    ctx.set_depth_test(false);
    ctx.depth_write(false);
    ctx.set_uniform_vec4("u_color", [1.0, 0.82, 0.22, 1.0])?;
    ctx.draw_arrays(Mode::Triangles, 0, 3)?;

    // Indexed triangle strip through an element buffer, with back-face culling.
    let solid = ctx.create_program(BuiltinProgram::Solid);
    ctx.use_program(solid)?;
    ctx.uniform_mat4(Uniform::Mvp, &projection)?;
    let strip_vertices = ctx.create_buffer();
    ctx.buffer_data(
        strip_vertices,
        &floats(&[70.0, 105.0, 250.0, 105.0, 70.0, 250.0, 250.0, 250.0]),
        Usage::Static,
    )?;
    let strip_vao = ctx.create_vao();
    ctx.vertex_attrib(strip_vao, 0, strip_vertices, 2, 8, 0, 0)?;
    let elements = ctx.create_buffer();
    let indices: [u16; 4] = [0, 1, 2, 3];
    let mut index_bytes = Vec::with_capacity(8);
    for index in indices {
        index_bytes.extend_from_slice(&index.to_le_bytes());
    }
    ctx.buffer_data(elements, &index_bytes, Usage::Static)?;
    ctx.bind_element_buffer(Some(elements))?;
    ctx.bind_vao(strip_vao)?;
    ctx.set_cull_face(true);
    ctx.cull_face(CullFace::Back);
    ctx.front_face(FrontFace::Ccw);
    ctx.uniform_vec4(Uniform::Color, [0.20, 0.55, 0.95, 1.0])?;
    ctx.draw_elements(Mode::TriangleStrip, 4, IndexType::U16)?;

    // The same state culls this clockwise triangle; it must not change the
    // frame. This makes culling an exercised path, not just metadata.
    let cull_buffer = ctx.create_buffer();
    ctx.buffer_data(
        cull_buffer,
        &floats(&[250.0, 250.0, 250.0, 310.0, 310.0, 250.0]),
        Usage::Static,
    )?;
    let cull_vao = ctx.create_vao();
    ctx.vertex_attrib(cull_vao, 0, cull_buffer, 2, 8, 0, 0)?;
    ctx.bind_vao(cull_vao)?;
    ctx.uniform_vec4(Uniform::Color, [1.0, 0.0, 1.0, 1.0])?;
    ctx.draw_arrays(Mode::Triangles, 0, 3)?;
    ctx.set_cull_face(false);
    ctx.bind_element_buffer(None)?;

    // Stencil-masked accent box using the Depth24Stencil8 attachment. The mask
    // draw disables colour writes, then an equal-stencil draw paints only the
    // masked region.
    ctx.set_stencil_test(true);
    ctx.stencil_func(Compare::Always, 1, 0xff);
    ctx.stencil_op(StencilOp::Keep, StencilOp::Keep, StencilOp::Replace);
    ctx.stencil_write_mask(0xff);
    ctx.color_mask([false, false, false, false]);
    let mask = solid_quad(&mut ctx, 205.0, 215.0, 305.0, 305.0);
    ctx.bind_vao(mask)?;
    ctx.draw_arrays(Mode::Triangles, 0, 6)?;
    ctx.color_mask([true, true, true, true]);
    ctx.stencil_func(Compare::Equal, 1, 0xff);
    ctx.stencil_op(StencilOp::Keep, StencilOp::Keep, StencilOp::Keep);
    ctx.uniform_vec4(Uniform::Color, [0.95, 0.48, 0.12, 1.0])?;
    let fill = solid_quad(&mut ctx, 190.0, 190.0, 315.0, 315.0);
    ctx.bind_vao(fill)?;
    ctx.draw_arrays(Mode::Triangles, 0, 6)?;
    ctx.set_stencil_test(false);

    // Line and point modes over the bottom edge.
    let line_buffer = ctx.create_buffer();
    ctx.buffer_data(
        line_buffer,
        &floats(&[30.0, 300.0, 120.0, 275.0, 120.0, 275.0, 210.0, 305.0]),
        Usage::Static,
    )?;
    let line_vao = ctx.create_vao();
    ctx.vertex_attrib(line_vao, 0, line_buffer, 2, 8, 0, 0)?;
    ctx.bind_vao(line_vao)?;
    ctx.uniform_vec4(Uniform::Color, [0.92, 0.94, 1.0, 1.0])?;
    ctx.draw_arrays(Mode::Lines, 0, 4)?;
    let point_buffer = ctx.create_buffer();
    ctx.buffer_data(
        point_buffer,
        &floats(&[
            40.0, 285.0, 80.0, 260.0, 160.0, 285.0, 240.0, 265.0, 300.0, 285.0,
        ]),
        Usage::Static,
    )?;
    let point_vao = ctx.create_vao();
    ctx.vertex_attrib(point_vao, 0, point_buffer, 2, 8, 0, 0)?;
    ctx.bind_vao(point_vao)?;
    ctx.uniform_vec4(Uniform::Color, [1.0, 0.95, 0.55, 1.0])?;
    ctx.draw_arrays(Mode::Points, 0, 5)?;

    // Second attachment: a magenta marker. Only Color1 is selected, proving
    // per-attachment draw-buffer selection. The final composite samples it.
    ctx.draw_buffers([false, true, false, false]);
    let accent = solid_quad(&mut ctx, 0.0, 0.0, 64.0, 64.0);
    ctx.bind_vao(accent)?;
    ctx.uniform_vec4(Uniform::Color, [0.95, 0.15, 0.65, 1.0])?;
    ctx.draw_arrays(Mode::Triangles, 0, 6)?;

    // Compose onto the default framebuffer: blit the scene, then sample the
    // second attachment into a corner region.
    ctx.bind_framebuffer(None)?;
    ctx.draw_buffers([true, true, true, true]);
    ctx.set_viewport(0, 0, w, h)?;
    ctx.clear(ClearMask::COLOR, [0.02, 0.02, 0.03, 1.0], 1.0, 0)?;
    ctx.blit_framebuffer(
        fbo,
        [0, 0, w as i32, h as i32],
        [0, 0, w as i32, h as i32],
        BlitMask::COLOR,
        Filter::Nearest,
    )?;
    ctx.use_program(textured)?;
    ctx.uniform_mat4(Uniform::Mvp, &projection)?;
    ctx.sampler(color1, Filter::Nearest, Filter::Nearest, Wrap::ClampToEdge)?;
    ctx.bind_texture(0, Some(color1))?;
    let accent_quad = textured_quad(&mut ctx, 240.0, 240.0, 304.0, 304.0, 1.0, 1.0);
    ctx.bind_vao(accent_quad)?;
    ctx.draw_arrays(Mode::Triangles, 0, 6)?;
    ctx.bind_texture(0, None)?;

    let frame = Frame::read_default(&ctx)?;
    let counters = ctx.counters();
    Ok(GraphicsRender {
        context: ctx,
        result: GraphicsResult { frame, counters },
    })
}

/// Render `graphics-v01` and return its frame, digest and counters.
pub fn graphics_v01() -> Result<GraphicsResult, Error> {
    Ok(graphics_v01_render()?.result)
}

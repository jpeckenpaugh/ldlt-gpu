//! v0.1 Sprint 2A gates: mip/LOD sampling, additional formats, depth/stencil
//! textures, framebuffer blit/invalidate and draw-buffer selection.
//!
//! These tests extend the accepted M0–M4 and Sprint 1 behaviour without
//! changing any pinned workload hash.

use std::panic::{catch_unwind, AssertUnwindSafe};

use ldlt_gles::*;

fn floats(values: &[f32]) -> Vec<u8> {
    let mut out = Vec::with_capacity(values.len() * 4);
    for value in values {
        out.extend_from_slice(&value.to_le_bytes());
    }
    out
}

fn textured_quad_bytes(x0: f32, y0: f32, x1: f32, y1: f32, u1: f32, v1: f32) -> Vec<u8> {
    let verts = [
        (x0, y0, 0.0, 0.0),
        (x1, y0, u1, 0.0),
        (x0, y1, 0.0, v1),
        (x0, y1, 0.0, v1),
        (x1, y0, u1, 0.0),
        (x1, y1, u1, v1),
    ];
    let mut values = Vec::new();
    for (x, y, u, v) in verts {
        values.extend_from_slice(&[x, y, u, v]);
    }
    floats(&values)
}

fn solid_quad_bytes(x0: f32, y0: f32, x1: f32, y1: f32) -> Vec<u8> {
    floats(&[
        x0, y0, x1, y0, x0, y1, // triangle 1
        x0, y1, x1, y0, x1, y1, // triangle 2
    ])
}

fn read_all(ctx: &Context, w: u32, h: u32) -> Vec<u8> {
    let mut out = vec![0u8; (w * h * 4) as usize];
    ctx.read_pixels(0, 0, w, h, &mut out).expect("read pixels");
    out
}

fn pixel(frame: &[u8], w: u32, x: u32, y: u32) -> [u8; 4] {
    let index = ((y * w + x) * 4) as usize;
    [
        frame[index],
        frame[index + 1],
        frame[index + 2],
        frame[index + 3],
    ]
}

fn setup_textured(ctx: &mut Context, size: f32, u1: f32, v1: f32) -> VaoId {
    let buffer = ctx.create_buffer();
    ctx.buffer_data(
        buffer,
        &textured_quad_bytes(0.0, 0.0, size, size, u1, v1),
        Usage::Static,
    )
    .unwrap();
    let vao = ctx.create_vao();
    ctx.vertex_attrib(vao, 0, buffer, 2, 16, 0, 0).unwrap();
    ctx.vertex_attrib(vao, 1, buffer, 2, 16, 8, 0).unwrap();
    let program = ctx.create_program(BuiltinProgram::Textured);
    ctx.use_program(program).unwrap();
    let projection = ortho_pixels(ctx.dimensions().0, ctx.dimensions().1);
    ctx.uniform_mat4(Uniform::Mvp, &projection).unwrap();
    vao
}

fn setup_solid(ctx: &mut Context, size: f32) -> VaoId {
    let buffer = ctx.create_buffer();
    ctx.buffer_data(
        buffer,
        &solid_quad_bytes(0.0, 0.0, size, size),
        Usage::Static,
    )
    .unwrap();
    let vao = ctx.create_vao();
    ctx.vertex_attrib(vao, 0, buffer, 2, 8, 0, 0).unwrap();
    let program = ctx.create_program(BuiltinProgram::Solid);
    ctx.use_program(program).unwrap();
    let projection = ortho_pixels(ctx.dimensions().0, ctx.dimensions().1);
    ctx.uniform_mat4(Uniform::Mvp, &projection).unwrap();
    vao
}

fn checker_texture(ctx: &mut Context, levels: u32) -> TextureId {
    let texture = ctx.create_texture_2d_levels(4, 4, Format::Rgba8, levels);
    let mut data = Vec::new();
    for y in 0..4 {
        for x in 0..4 {
            if (x + y) % 2 == 0 {
                data.extend_from_slice(&[255, 0, 0, 255]);
            } else {
                data.extend_from_slice(&[0, 0, 0, 255]);
            }
        }
    }
    ctx.texture_sub_image(texture, 0, 0, 0, 0, 4, 4, &data)
        .unwrap();
    texture
}

fn sample_texture_to_default(ctx: &mut Context, texture: TextureId, w: u32, h: u32) {
    ctx.bind_framebuffer(None).unwrap();
    ctx.draw_buffers([true; 4]);
    ctx.set_viewport(0, 0, w, h).unwrap();
    ctx.clear(ClearMask::COLOR, [0.0, 0.0, 0.0, 1.0], 1.0, 0)
        .unwrap();
    let vao = setup_textured(ctx, w as f32, 1.0, 1.0);
    ctx.bind_texture(0, Some(texture)).unwrap();
    ctx.bind_vao(vao).unwrap();
    ctx.draw_arrays(Mode::Triangles, 0, 6).unwrap();
}

#[test]
fn generated_mip_level_is_selected_by_lod() {
    let (w, h) = (8u32, 8u32);
    let mut ctx = Context::new(w, h).unwrap();
    let texture = checker_texture(&mut ctx, 3);
    ctx.sampler(texture, Filter::Nearest, Filter::Nearest, Wrap::Repeat)
        .unwrap();
    ctx.generate_mipmap(texture).unwrap();
    assert_eq!(ctx.texture_levels(texture).unwrap(), 3);

    // UV span 4 over 8 pixels gives a texel footprint of 2 -> LOD 1. Level 1
    // averages every red/black checker pair, so the whole target is 128.
    ctx.set_viewport(0, 0, w, h).unwrap();
    let vao = setup_textured(&mut ctx, w as f32, 4.0, 4.0);
    ctx.bind_texture(0, Some(texture)).unwrap();
    ctx.bind_vao(vao).unwrap();
    ctx.draw_arrays(Mode::Triangles, 0, 6).unwrap();
    let frame = read_all(&ctx, w, h);
    for y in 0..h {
        for x in 0..w {
            assert_eq!(
                pixel(&frame, w, x, y),
                [128, 0, 0, 255],
                "LOD sampling used level 0 at ({x},{y})"
            );
        }
    }

    // Without minification the historical level-0 mag path still shows the
    // checker, proving the LOD branch did not alter the base path.
    let mut ctx = Context::new(w, h).unwrap();
    let texture = checker_texture(&mut ctx, 3);
    ctx.sampler(texture, Filter::Nearest, Filter::Nearest, Wrap::Repeat)
        .unwrap();
    ctx.generate_mipmap(texture).unwrap();
    let vao = setup_textured(&mut ctx, w as f32, 1.0, 1.0);
    ctx.bind_texture(0, Some(texture)).unwrap();
    ctx.bind_vao(vao).unwrap();
    ctx.draw_arrays(Mode::Triangles, 0, 6).unwrap();
    let frame = read_all(&ctx, w, h);
    assert_eq!(pixel(&frame, w, 0, 0), [255, 0, 0, 255]);
    assert_eq!(pixel(&frame, w, 2, 0), [0, 0, 0, 255]);
}

#[test]
fn explicit_level_upload_is_sampled_and_validated() {
    let (w, h) = (8u32, 8u32);
    let mut ctx = Context::new(w, h).unwrap();
    let texture = ctx.create_texture_2d_levels(4, 4, Format::Rgba8, 2);
    assert_eq!(ctx.texture_levels(texture).unwrap(), 2);
    let clamped = ctx.create_texture_2d_levels(4, 4, Format::Rgba8, 9);
    assert_eq!(ctx.texture_levels(clamped).unwrap(), 3);
    // Copy the level-0 checker through a second upload for clarity.
    let mut data = Vec::new();
    for _ in 0..16 {
        data.extend_from_slice(&[255, 0, 0, 255]);
    }
    ctx.texture_sub_image(texture, 0, 0, 0, 0, 4, 4, &data)
        .unwrap();
    let green = [0u8, 255, 0, 255].repeat(4);
    ctx.texture_sub_image(texture, 1, 0, 0, 0, 2, 2, &green)
        .unwrap();
    assert_eq!(
        ctx.texture_sub_image(texture, 2, 0, 0, 0, 1, 1, &[0; 4]),
        Err(Error::UnsupportedLevel)
    );
    assert_eq!(
        ctx.texture_sub_image(texture, 1, 0, 1, 1, 2, 2, &[0; 16]),
        Err(Error::InvalidSubImage)
    );
    assert_eq!(
        ctx.texture_sub_image(texture, 0, 0, 0, 0, 4, 4, &[0; 4]),
        Err(Error::InvalidSubImage)
    );

    ctx.sampler(texture, Filter::Nearest, Filter::Nearest, Wrap::Repeat)
        .unwrap();
    let vao = setup_textured(&mut ctx, w as f32, 4.0, 4.0);
    ctx.bind_texture(0, Some(texture)).unwrap();
    ctx.bind_vao(vao).unwrap();
    ctx.draw_arrays(Mode::Triangles, 0, 6).unwrap();
    let frame = read_all(&ctx, w, h);
    assert_eq!(pixel(&frame, w, 4, 4), [0, 255, 0, 255]);
}

#[test]
fn additional_colour_formats_sample_and_expand_on_readback() {
    let (w, h) = (4u32, 4u32);
    let mut ctx = Context::new(w, h).unwrap();
    let r8 = ctx.create_texture_2d(w, h, Format::R8);
    let fbo = ctx.create_framebuffer();
    ctx.framebuffer_texture_2d(fbo, Attachment::Color0, r8, 0, 0)
        .unwrap();
    ctx.bind_framebuffer(Some(fbo)).unwrap();
    ctx.clear(ClearMask::COLOR, [0.5, 0.0, 0.0, 1.0], 1.0, 0)
        .unwrap();
    let frame = read_all(&ctx, w, h);
    assert_eq!(pixel(&frame, w, 1, 1), [128, 0, 0, 255]);

    // RG8 expands to red/green with zero blue and opaque alpha.
    let rg8 = ctx.create_texture_2d(w, h, Format::Rg8);
    let fbo = ctx.create_framebuffer();
    ctx.framebuffer_texture_2d(fbo, Attachment::Color0, rg8, 0, 0)
        .unwrap();
    ctx.bind_framebuffer(Some(fbo)).unwrap();
    ctx.clear(ClearMask::COLOR, [0.25, 0.75, 0.0, 1.0], 1.0, 0)
        .unwrap();
    let frame = read_all(&ctx, w, h);
    assert_eq!(pixel(&frame, w, 1, 1), [64, 191, 0, 255]);

    // Sampling R8 through the textured path yields the GL defaults.
    sample_texture_to_default(&mut ctx, r8, w, h);
    let frame = read_all(&ctx, w, h);
    assert_eq!(pixel(&frame, w, 1, 1), [128, 0, 0, 255]);
}

#[test]
fn depth_stencil_texture_attachment_renders_reads_and_snapshots() {
    let (w, h) = (4u32, 4u32);
    let mut ctx = Context::new(w, h).unwrap();
    let color = ctx.create_texture_2d(w, h, Format::Rgba8);
    let depth = ctx.create_texture_2d(w, h, Format::Depth24Stencil8);
    let fbo = ctx.create_framebuffer();
    ctx.framebuffer_texture_2d(fbo, Attachment::Color0, color, 0, 0)
        .unwrap();
    ctx.framebuffer_texture_2d(fbo, Attachment::DepthStencil, depth, 0, 0)
        .unwrap();
    ctx.bind_framebuffer(Some(fbo)).unwrap();
    ctx.set_viewport(0, 0, w, h).unwrap();
    ctx.clear(ClearMask::ALL, [0.0, 0.0, 0.0, 1.0], 0.9, 7)
        .unwrap();

    let mut depths = vec![0.0f32; (w * h) as usize];
    ctx.read_depth_pixels(0, 0, w, h, &mut depths).unwrap();
    assert!(depths.iter().all(|value| *value == 0.9));
    let mut stencil = vec![0u8; (w * h) as usize];
    ctx.read_stencil_pixels(0, 0, w, h, &mut stencil).unwrap();
    assert!(stencil.iter().all(|value| *value == 7));

    // Render a full-target quad at window depth 0.5; it passes Less against 0.9
    // and writes both the colour and depth attachments.
    let vao = setup_solid(&mut ctx, w as f32);
    ctx.set_depth_test(true);
    ctx.depth_func(Compare::Less);
    ctx.depth_write(true);
    ctx.uniform_vec4(Uniform::Color, [1.0, 0.0, 0.0, 1.0])
        .unwrap();
    ctx.bind_vao(vao).unwrap();
    ctx.draw_arrays(Mode::Triangles, 0, 6).unwrap();
    let frame = read_all(&ctx, w, h);
    assert_eq!(pixel(&frame, w, 1, 1), [255, 0, 0, 255]);
    ctx.read_depth_pixels(0, 0, w, h, &mut depths).unwrap();
    assert!(depths.iter().all(|value| *value == 0.5));

    let snapshot = ctx.snapshot();
    ctx.clear(ClearMask::ALL, [0.0, 0.0, 0.0, 1.0], 0.1, 3)
        .unwrap();
    ctx.restore(&snapshot).unwrap();
    assert_eq!(ctx.snapshot(), snapshot);
    ctx.read_depth_pixels(0, 0, w, h, &mut depths).unwrap();
    assert!(depths.iter().all(|value| *value == 0.5));
    ctx.read_stencil_pixels(0, 0, w, h, &mut stencil).unwrap();
    assert!(stencil.iter().all(|value| *value == 7));
}

#[test]
fn depth32f_attachment_keeps_implicit_stencil_and_rejects_colour_use() {
    let (w, h) = (2u32, 2u32);
    let mut ctx = Context::new(w, h).unwrap();
    let depth = ctx.create_texture_2d(w, h, Format::Depth32F);
    let fbo = ctx.create_framebuffer();
    assert_eq!(
        ctx.framebuffer_texture_2d(fbo, Attachment::Color0, depth, 0, 0),
        Err(Error::UnsupportedFormat)
    );
    let color = ctx.create_texture_2d(w, h, Format::Rgba8);
    assert_eq!(
        ctx.framebuffer_texture_2d(fbo, Attachment::Depth, color, 0, 0),
        Err(Error::UnsupportedFormat)
    );
    assert_eq!(
        ctx.framebuffer_texture_2d(fbo, Attachment::DepthStencil, depth, 0, 0),
        Err(Error::UnsupportedFormat)
    );
    ctx.framebuffer_texture_2d(fbo, Attachment::Color0, color, 0, 0)
        .unwrap();
    ctx.framebuffer_texture_2d(fbo, Attachment::Depth, depth, 0, 0)
        .unwrap();
    ctx.bind_framebuffer(Some(fbo)).unwrap();
    ctx.clear(
        ClearMask {
            color: true,
            depth: true,
            stencil: true,
        },
        [0.0, 0.0, 0.0, 1.0],
        0.25,
        9,
    )
    .unwrap();
    let mut depths = vec![0.0f32; (w * h) as usize];
    ctx.read_depth_pixels(0, 0, w, h, &mut depths).unwrap();
    assert!(depths.iter().all(|value| *value == 0.25));
    let mut stencil = vec![0u8; (w * h) as usize];
    ctx.read_stencil_pixels(0, 0, w, h, &mut stencil).unwrap();
    // Stencil falls back to the implicit buffer when the depth format lacks it.
    assert!(stencil.iter().all(|value| *value == 9));
}

#[test]
fn blit_copies_colour_and_depth_with_clipping() {
    let (w, h) = (8u32, 8u32);
    let mut ctx = Context::new(w, h).unwrap();
    let source_color = ctx.create_texture_2d(w, h, Format::Rgba8);
    let source_depth = ctx.create_texture_2d(w, h, Format::Depth32F);
    let fbo = ctx.create_framebuffer();
    ctx.framebuffer_texture_2d(fbo, Attachment::Color0, source_color, 0, 0)
        .unwrap();
    ctx.framebuffer_texture_2d(fbo, Attachment::Depth, source_depth, 0, 0)
        .unwrap();
    ctx.bind_framebuffer(Some(fbo)).unwrap();
    ctx.clear(ClearMask::COLOR, [1.0, 0.0, 0.0, 1.0], 0.0, 0)
        .unwrap();
    ctx.clear(ClearMask::DEPTH, [0.0; 4], 0.3, 0).unwrap();

    ctx.bind_framebuffer(None).unwrap();
    ctx.clear(ClearMask::ALL, [0.0, 0.0, 0.0, 1.0], 1.0, 0)
        .unwrap();
    // Draw only the overlapping region; negative destination origin and a
    // source rectangle larger than the source both clip deterministically.
    ctx.blit_framebuffer(
        fbo,
        [-2, -2, w as i32 + 4, h as i32 + 4],
        [2, 2, 4, 4],
        BlitMask {
            color: true,
            depth: true,
            stencil: false,
        },
        Filter::Nearest,
    )
    .unwrap();
    let frame = read_all(&ctx, w, h);
    assert_eq!(pixel(&frame, w, 1, 1), [0, 0, 0, 255]);
    assert_eq!(pixel(&frame, w, 2, 2), [255, 0, 0, 255]);
    assert_eq!(pixel(&frame, w, 5, 5), [255, 0, 0, 255]);
    assert_eq!(pixel(&frame, w, 6, 6), [0, 0, 0, 255]);
    let mut depths = vec![0.0f32; (w * h) as usize];
    ctx.read_depth_pixels(0, 0, w, h, &mut depths).unwrap();
    assert_eq!(depths[(2 * w + 2) as usize], 0.3);
    assert_eq!(depths[(6 * w + 6) as usize], 1.0);

    // Depth blits require nearest filtering and malformed handles do not panic.
    ctx.bind_framebuffer(None).unwrap();
    assert_eq!(
        ctx.blit_framebuffer(
            fbo,
            [0, 0, w as i32, h as i32],
            [0, 0, w as i32, h as i32],
            BlitMask::DEPTH,
            Filter::Linear
        ),
        Err(Error::InvalidParameter)
    );
    let result = catch_unwind(AssertUnwindSafe(|| {
        ctx.blit_framebuffer(
            foreign_framebuffer_id(),
            [0, 0, 1, 1],
            [0, 0, 1, 1],
            BlitMask::COLOR,
            Filter::Nearest,
        )
    }));
    assert_eq!(
        result.expect("foreign blit panicked"),
        Err(Error::InvalidHandle)
    );
}

fn foreign_framebuffer_id() -> FramebufferId {
    let mut other = Context::new(1, 1).unwrap();
    let mut id = other.create_framebuffer();
    for _ in 0..64 {
        id = other.create_framebuffer();
    }
    id
}

#[test]
fn invalidate_has_defined_contents_and_does_not_touch_counters() {
    let (w, h) = (4u32, 4u32);
    let mut ctx = Context::new(w, h).unwrap();
    let color = ctx.create_texture_2d(w, h, Format::Rgba8);
    let depth = ctx.create_texture_2d(w, h, Format::Depth24Stencil8);
    let fbo = ctx.create_framebuffer();
    ctx.framebuffer_texture_2d(fbo, Attachment::Color0, color, 0, 0)
        .unwrap();
    ctx.framebuffer_texture_2d(fbo, Attachment::DepthStencil, depth, 0, 0)
        .unwrap();
    ctx.bind_framebuffer(Some(fbo)).unwrap();
    ctx.clear(ClearMask::ALL, [0.25, 0.5, 0.75, 1.0], 0.25, 5)
        .unwrap();
    let counters = ctx.counters();
    ctx.invalidate_framebuffer(InvalidateMask::ALL).unwrap();
    assert_eq!(ctx.counters(), counters);
    let frame = read_all(&ctx, w, h);
    assert!(frame.iter().all(|value| *value == 0));
    let mut depths = vec![0.0f32; (w * h) as usize];
    ctx.read_depth_pixels(0, 0, w, h, &mut depths).unwrap();
    assert!(depths.iter().all(|value| *value == 1.0));
    let mut stencil = vec![0xFFu8; (w * h) as usize];
    ctx.read_stencil_pixels(0, 0, w, h, &mut stencil).unwrap();
    assert!(stencil.iter().all(|value| *value == 0));
}

#[test]
fn draw_buffer_selection_targets_only_selected_attachments() {
    let (w, h) = (4u32, 4u32);
    let mut ctx = Context::new(w, h).unwrap();
    let red_target = ctx.create_texture_2d(w, h, Format::Rgba8);
    let blue_target = ctx.create_texture_2d(w, h, Format::Rgba8);
    let fbo = ctx.create_framebuffer();
    ctx.framebuffer_texture_2d(fbo, Attachment::Color0, red_target, 0, 0)
        .unwrap();
    ctx.framebuffer_texture_2d(fbo, Attachment::Color1, blue_target, 0, 0)
        .unwrap();
    ctx.bind_framebuffer(Some(fbo)).unwrap();
    ctx.clear(ClearMask::COLOR, [0.0, 0.0, 0.0, 1.0], 1.0, 0)
        .unwrap();

    let vao = setup_solid(&mut ctx, w as f32);
    ctx.uniform_vec4(Uniform::Color, [1.0, 0.0, 0.0, 1.0])
        .unwrap();
    ctx.bind_vao(vao).unwrap();
    ctx.draw_buffers([true, false, false, false]);
    ctx.draw_arrays(Mode::Triangles, 0, 6).unwrap();
    assert_eq!(ctx.draw_buffers_state(), [true, false, false, false]);

    // Snapshot the selection and move it before restoring.
    let snapshot = ctx.snapshot();
    ctx.draw_buffers([false, true, false, false]);
    assert_ne!(ctx.snapshot(), snapshot);
    ctx.restore(&snapshot).unwrap();
    assert_eq!(ctx.draw_buffers_state(), [true, false, false, false]);

    // Attachment 0 is red; attachment 1 remained black because the first draw
    // selected only attachment 0.
    assert_eq!(pixel(&read_all(&ctx, w, h), w, 1, 1), [255, 0, 0, 255]);
    sample_texture_to_default(&mut ctx, blue_target, w, h);
    assert_eq!(pixel(&read_all(&ctx, w, h), w, 1, 1), [0, 0, 0, 255]);

    // Now select only attachment 1 and draw green.
    ctx.bind_framebuffer(Some(fbo)).unwrap();
    ctx.set_viewport(0, 0, w, h).unwrap();
    let vao = setup_solid(&mut ctx, w as f32);
    ctx.uniform_vec4(Uniform::Color, [0.0, 1.0, 0.0, 1.0])
        .unwrap();
    ctx.draw_buffers([false, true, false, false]);
    ctx.bind_vao(vao).unwrap();
    ctx.draw_arrays(Mode::Triangles, 0, 6).unwrap();
    sample_texture_to_default(&mut ctx, red_target, w, h);
    assert_eq!(pixel(&read_all(&ctx, w, h), w, 1, 1), [255, 0, 0, 255]);
    sample_texture_to_default(&mut ctx, blue_target, w, h);
    assert_eq!(pixel(&read_all(&ctx, w, h), w, 1, 1), [0, 255, 0, 255]);
}

#[test]
fn malformed_levels_and_formats_error_without_panic() {
    let mut ctx = Context::new(4, 4).unwrap();
    let texture = ctx.create_texture_2d_levels(4, 4, Format::Rgba8, 2);
    let result = catch_unwind(AssertUnwindSafe(|| {
        ctx.texture_sub_image(texture, 7, 0, 0, 0, 1, 1, &[0; 4])
    }));
    assert_eq!(
        result.expect("out-of-range level panicked"),
        Err(Error::UnsupportedLevel)
    );
    let result = catch_unwind(AssertUnwindSafe(|| {
        ctx.texture_sub_image(foreign_texture_id(), 0, 0, 0, 0, 1, 1, &[0; 4])
    }));
    assert_eq!(
        result.expect("foreign texture panicked"),
        Err(Error::InvalidHandle)
    );
    let depth = ctx.create_texture_2d(4, 4, Format::Depth32F);
    assert_eq!(
        ctx.texture_sub_image(depth, 0, 0, 0, 0, 1, 1, &[0; 4]),
        Err(Error::UnsupportedFormat)
    );
    assert_eq!(ctx.generate_mipmap(depth), Err(Error::UnsupportedFormat));

    let fbo = ctx.create_framebuffer();
    assert_eq!(
        ctx.framebuffer_texture_2d(fbo, Attachment::Color0, depth, 0, 0),
        Err(Error::UnsupportedFormat)
    );
    let color = ctx.create_texture_2d(4, 4, Format::Rgba8);
    assert_eq!(
        ctx.framebuffer_texture_2d(fbo, Attachment::Depth, color, 0, 0),
        Err(Error::UnsupportedFormat)
    );
}

fn foreign_texture_id() -> TextureId {
    let mut other = Context::new(1, 1).unwrap();
    let mut id = other.create_texture_2d(1, 1, Format::Rgba8);
    for _ in 0..64 {
        id = other.create_texture_2d(1, 1, Format::Rgba8);
    }
    id
}

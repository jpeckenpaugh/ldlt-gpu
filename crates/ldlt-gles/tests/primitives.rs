//! Sprint 1 v0.1 gates: indexed draws, primitive modes, culling, clipping and
//! perspective-correct interpolation.
//!
//! Every test uses a deterministic pixel oracle rather than comparing one
//! render against another blank render.

use std::panic::{catch_unwind, AssertUnwindSafe};

use ldlt_gles::*;

fn floats(values: &[f32]) -> Vec<u8> {
    let mut out = Vec::with_capacity(values.len() * 4);
    for value in values {
        out.extend_from_slice(&value.to_le_bytes());
    }
    out
}

fn read_all(ctx: &Context, w: u32, h: u32) -> Vec<u8> {
    let mut out = vec![0u8; w as usize * h as usize * 4];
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

fn white_count(frame: &[u8]) -> usize {
    frame
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|pixel| **pixel == [255, 255, 255, 255])
        .count()
}

const BLACK: [u8; 4] = [0, 0, 0, 255];
const WHITE: [u8; 4] = [255, 255, 255, 255];
const RED: [u8; 4] = [255, 0, 0, 255];

fn solid_program(ctx: &mut Context, w: u32, h: u32) -> ProgramId {
    let program = ctx.create_program(BuiltinProgram::Solid);
    ctx.use_program(program).unwrap();
    let projection = ortho_pixels(w, h);
    ctx.uniform_mat4(Uniform::Mvp, &projection).unwrap();
    ctx.uniform_vec4(Uniform::Color, [1.0, 1.0, 1.0, 1.0])
        .unwrap();
    program
}

fn clear_black(ctx: &mut Context) {
    ctx.clear(ClearMask::COLOR, [0.0, 0.0, 0.0, 1.0], 1.0, 0)
        .unwrap();
}

// ---- Indexed draws ----

#[test]
fn indexed_draws_match_expanded_arrays_for_u16_and_u32() {
    let (w, h) = (32u32, 32u32);
    let mut ctx = Context::new(w, h).unwrap();
    solid_program(&mut ctx, w, h);
    ctx.uniform_vec4(Uniform::Color, [1.0, 0.0, 0.0, 1.0])
        .unwrap();

    // Four shared vertices, drawn as two triangles through indices.
    let vertices = floats(&[0.0, 0.0, 16.0, 0.0, 0.0, 16.0, 16.0, 16.0]);
    let vertex_buffer = ctx.create_buffer();
    ctx.buffer_data(vertex_buffer, &vertices, Usage::Static)
        .unwrap();
    let vao = ctx.create_vao();
    ctx.vertex_attrib(vao, 0, vertex_buffer, 2, 8, 0, 0)
        .unwrap();
    ctx.bind_vao(vao).unwrap();

    let indices = [0u16, 1, 2, 2, 1, 3];
    let mut index_bytes = Vec::new();
    for index in indices {
        index_bytes.extend_from_slice(&index.to_le_bytes());
    }
    let element_buffer = ctx.create_buffer();
    ctx.buffer_data(element_buffer, &index_bytes, Usage::Static)
        .unwrap();
    ctx.bind_element_buffer(Some(element_buffer)).unwrap();

    clear_black(&mut ctx);
    ctx.draw_elements(Mode::Triangles, 6, IndexType::U16)
        .unwrap();
    let u16_frame = read_all(&ctx, w, h);
    assert_eq!(pixel(&u16_frame, w, 8, 8), RED);
    assert_eq!(pixel(&u16_frame, w, 24, 8), BLACK);
    assert_eq!(pixel(&u16_frame, w, 8, 24), BLACK);

    // Same indices as u32.
    let mut index_bytes = Vec::new();
    for index in [0u32, 1, 2, 2, 1, 3] {
        index_bytes.extend_from_slice(&index.to_le_bytes());
    }
    let element_buffer32 = ctx.create_buffer();
    ctx.buffer_data(element_buffer32, &index_bytes, Usage::Static)
        .unwrap();
    ctx.bind_element_buffer(Some(element_buffer32)).unwrap();
    clear_black(&mut ctx);
    ctx.draw_elements(Mode::Triangles, 6, IndexType::U32)
        .unwrap();
    let u32_frame = read_all(&ctx, w, h);
    assert_eq!(u16_frame, u32_frame);

    // Reference: the same two triangles expanded into a non-indexed array.
    let expanded = floats(&[
        0.0, 0.0, 16.0, 0.0, 0.0, 16.0, // triangle 1
        0.0, 16.0, 16.0, 0.0, 16.0, 16.0, // triangle 2
    ]);
    let expanded_buffer = ctx.create_buffer();
    ctx.buffer_data(expanded_buffer, &expanded, Usage::Static)
        .unwrap();
    let expanded_vao = ctx.create_vao();
    ctx.vertex_attrib(expanded_vao, 0, expanded_buffer, 2, 8, 0, 0)
        .unwrap();
    ctx.bind_vao(expanded_vao).unwrap();
    clear_black(&mut ctx);
    ctx.draw_arrays(Mode::Triangles, 0, 6).unwrap();
    assert_eq!(read_all(&ctx, w, h), u16_frame);
}

#[test]
fn indexed_instancing_matches_repeated_indexed_draws() {
    let (w, h) = (32u32, 32u32);
    let mut ctx = Context::new(w, h).unwrap();
    solid_program(&mut ctx, w, h);

    let quad = floats(&[0.0, 0.0, 8.0, 0.0, 0.0, 8.0, 8.0, 8.0]);
    let positions = ctx.create_buffer();
    ctx.buffer_data(positions, &quad, Usage::Static).unwrap();
    let elements = ctx.create_buffer();
    // Two triangles: 0,1,2 and 2,1,3.
    let index_bytes = [0u8, 0, 1, 0, 2, 0, 2, 0, 1, 0, 3, 0];
    ctx.buffer_data(elements, &index_bytes, Usage::Static)
        .unwrap();

    let instances = [
        (0.0f32, 0.0f32, [1.0f32, 0.0, 0.0, 1.0]),
        (16.0, 16.0, [0.0, 1.0, 0.0, 1.0]),
    ];
    let mut instance_bytes = Vec::new();
    for (x, y, color) in instances {
        instance_bytes.extend_from_slice(&x.to_le_bytes());
        instance_bytes.extend_from_slice(&y.to_le_bytes());
        for channel in color {
            instance_bytes.extend_from_slice(&channel.to_le_bytes());
        }
    }
    let instance_buffer = ctx.create_buffer();
    ctx.buffer_data(instance_buffer, &instance_bytes, Usage::Static)
        .unwrap();

    let instanced_vao = ctx.create_vao();
    ctx.vertex_attrib(instanced_vao, 0, positions, 2, 8, 0, 0)
        .unwrap();
    ctx.vertex_attrib(instanced_vao, 2, instance_buffer, 2, 24, 0, 1)
        .unwrap();
    ctx.vertex_attrib(instanced_vao, 3, instance_buffer, 4, 24, 8, 1)
        .unwrap();
    ctx.bind_vao(instanced_vao).unwrap();
    ctx.bind_element_buffer(Some(elements)).unwrap();

    clear_black(&mut ctx);
    ctx.draw_elements_instanced(Mode::Triangles, 6, IndexType::U16, 2)
        .unwrap();
    let instanced = read_all(&ctx, w, h);
    assert_eq!(pixel(&instanced, w, 4, 4), RED);
    assert_eq!(pixel(&instanced, w, 20, 20), [0, 255, 0, 255]);
    assert_eq!(pixel(&instanced, w, 20, 4), BLACK);

    // Repeat with two ordinary indexed draws and translated geometry.
    let plain_vao = ctx.create_vao();
    ctx.vertex_attrib(plain_vao, 0, positions, 2, 8, 0, 0)
        .unwrap();
    ctx.bind_vao(plain_vao).unwrap();
    clear_black(&mut ctx);
    for (x, y, color) in instances {
        let translated = floats(&[x, y, x + 8.0, y, x, y + 8.0, x + 8.0, y + 8.0]);
        ctx.buffer_data(positions, &translated, Usage::Dynamic)
            .unwrap();
        ctx.uniform_vec4(Uniform::Color, color).unwrap();
        ctx.draw_elements(Mode::Triangles, 6, IndexType::U16)
            .unwrap();
    }
    assert_eq!(read_all(&ctx, w, h), instanced);
}

#[test]
fn element_buffer_validation_returns_errors_without_panic() {
    let (w, h) = (8u32, 8u32);
    let mut ctx = Context::new(w, h).unwrap();
    solid_program(&mut ctx, w, h);
    let vertices = floats(&[0.0, 0.0, 8.0, 0.0, 0.0, 8.0]);
    let vertex_buffer = ctx.create_buffer();
    ctx.buffer_data(vertex_buffer, &vertices, Usage::Static)
        .unwrap();
    let vao = ctx.create_vao();
    ctx.vertex_attrib(vao, 0, vertex_buffer, 2, 8, 0, 0)
        .unwrap();
    ctx.bind_vao(vao).unwrap();

    // No element buffer bound.
    assert_eq!(
        ctx.draw_elements(Mode::Triangles, 3, IndexType::U16),
        Err(Error::MissingBinding)
    );

    // Buffer shorter than count * index size.
    let short = ctx.create_buffer();
    ctx.buffer_data(short, &[0, 0, 1, 0], Usage::Static)
        .unwrap();
    ctx.bind_element_buffer(Some(short)).unwrap();
    assert_eq!(
        ctx.draw_elements(Mode::Triangles, 3, IndexType::U16),
        Err(Error::BufferOutOfBounds)
    );

    // Index points past the vertex attribute storage.
    let mut bytes = Vec::new();
    for index in [0u16, 1, 100] {
        bytes.extend_from_slice(&index.to_le_bytes());
    }
    let far = ctx.create_buffer();
    ctx.buffer_data(far, &bytes, Usage::Static).unwrap();
    ctx.bind_element_buffer(Some(far)).unwrap();
    let result = catch_unwind(AssertUnwindSafe(|| {
        ctx.draw_elements(Mode::Triangles, 3, IndexType::U16)
    }));
    assert!(result.is_ok(), "out-of-range index panicked");
    assert_eq!(result.unwrap(), Err(Error::BufferOutOfBounds));

    // A stale handle is rejected. Create enough objects in the other context
    // that its newest buffer id is outside this context's table.
    let mut other = Context::new(w, h).unwrap();
    for _ in 0..8 {
        other.create_buffer();
    }
    let stale = other.create_buffer();
    assert_eq!(
        ctx.bind_element_buffer(Some(stale)),
        Err(Error::InvalidHandle)
    );

    // Unbind restores the previous MissingBinding behaviour.
    ctx.bind_element_buffer(None).unwrap();
    assert_eq!(
        ctx.draw_elements(Mode::Triangles, 3, IndexType::U16),
        Err(Error::MissingBinding)
    );
}

// ---- Primitive modes ----

#[test]
fn points_rasterize_one_pixel_per_vertex_and_count_vertices() {
    let (w, h) = (16u32, 16u32);
    let mut ctx = Context::new(w, h).unwrap();
    solid_program(&mut ctx, w, h);
    let points = floats(&[2.0, 2.0, 5.0, 5.0, 10.0, 2.0]);
    let buffer = ctx.create_buffer();
    ctx.buffer_data(buffer, &points, Usage::Static).unwrap();
    let vao = ctx.create_vao();
    ctx.vertex_attrib(vao, 0, buffer, 2, 8, 0, 0).unwrap();
    ctx.bind_vao(vao).unwrap();

    clear_black(&mut ctx);
    ctx.draw_arrays(Mode::Points, 0, 3).unwrap();
    let frame = read_all(&ctx, w, h);
    assert_eq!(pixel(&frame, w, 2, 2), WHITE);
    assert_eq!(pixel(&frame, w, 5, 5), WHITE);
    assert_eq!(pixel(&frame, w, 10, 2), WHITE);
    assert_eq!(pixel(&frame, w, 3, 2), BLACK);
    assert_eq!(white_count(&frame), 3);

    let counters = ctx.counters();
    assert_eq!(counters.draws, 1);
    assert_eq!(counters.vertices, 3);
    assert_eq!(counters.primitive_tests, 3);
    assert_eq!(counters.fragments, 3);
}

#[test]
fn lines_line_strip_and_line_loop_have_deterministic_pixels() {
    let (w, h) = (16u32, 16u32);
    let mut ctx = Context::new(w, h).unwrap();
    solid_program(&mut ctx, w, h);

    // Horizontal line: pixels x = 1..=8 on row 1.
    let lines = floats(&[1.0, 1.0, 8.0, 1.0]);
    let buffer = ctx.create_buffer();
    ctx.buffer_data(buffer, &lines, Usage::Static).unwrap();
    let vao = ctx.create_vao();
    ctx.vertex_attrib(vao, 0, buffer, 2, 8, 0, 0).unwrap();
    ctx.bind_vao(vao).unwrap();

    clear_black(&mut ctx);
    ctx.draw_arrays(Mode::Lines, 0, 2).unwrap();
    let frame = read_all(&ctx, w, h);
    assert_eq!(pixel(&frame, w, 1, 1), WHITE);
    assert_eq!(pixel(&frame, w, 8, 1), WHITE);
    assert_eq!(pixel(&frame, w, 4, 1), WHITE);
    assert_eq!(pixel(&frame, w, 4, 2), BLACK);
    assert_eq!(white_count(&frame), 8);
    assert_eq!(ctx.counters().primitive_tests, 1);

    // A single trailing vertex in Lines mode is ignored.
    ctx.buffer_data(buffer, &floats(&[1.0, 1.0]), Usage::Dynamic)
        .unwrap();
    clear_black(&mut ctx);
    ctx.draw_arrays(Mode::Lines, 0, 1).unwrap();
    assert_eq!(white_count(&read_all(&ctx, w, h)), 0);

    // Strip: (2,2)-(8,2)-(8,8).
    let strip = floats(&[2.0, 2.0, 8.0, 2.0, 8.0, 8.0]);
    ctx.buffer_data(buffer, &strip, Usage::Static).unwrap();
    clear_black(&mut ctx);
    ctx.draw_arrays(Mode::LineStrip, 0, 3).unwrap();
    let strip_frame = read_all(&ctx, w, h);
    assert_eq!(pixel(&strip_frame, w, 5, 2), WHITE);
    assert_eq!(pixel(&strip_frame, w, 8, 5), WHITE);
    assert_eq!(pixel(&strip_frame, w, 5, 5), BLACK);
    assert_eq!(ctx.counters().primitive_tests, 1 + 2);

    // Loop adds the closing diagonal.
    clear_black(&mut ctx);
    ctx.draw_arrays(Mode::LineLoop, 0, 3).unwrap();
    let loop_frame = read_all(&ctx, w, h);
    assert_eq!(pixel(&loop_frame, w, 3, 3), WHITE);
    assert_eq!(pixel(&loop_frame, w, 5, 5), WHITE);
    assert_eq!(pixel(&loop_frame, w, 7, 7), WHITE);
    assert_eq!(pixel(&loop_frame, w, 5, 3), BLACK);
    assert_eq!(
        white_count(&loop_frame),
        white_count(&strip_frame) + 5,
        "the closing diagonal adds five new off-strip pixels"
    );
}

#[test]
fn triangle_strip_and_triangle_fan_match_pixel_oracles() {
    let (w, h) = (16u32, 16u32);
    let mut ctx = Context::new(w, h).unwrap();
    solid_program(&mut ctx, w, h);

    // Strip over a 12x12 square.
    let strip = floats(&[2.0, 2.0, 14.0, 2.0, 2.0, 14.0, 14.0, 14.0]);
    let buffer = ctx.create_buffer();
    ctx.buffer_data(buffer, &strip, Usage::Static).unwrap();
    let vao = ctx.create_vao();
    ctx.vertex_attrib(vao, 0, buffer, 2, 8, 0, 0).unwrap();
    ctx.bind_vao(vao).unwrap();

    clear_black(&mut ctx);
    ctx.draw_arrays(Mode::TriangleStrip, 0, 4).unwrap();
    let strip_frame = read_all(&ctx, w, h);
    assert_eq!(pixel(&strip_frame, w, 8, 8), WHITE);
    assert_eq!(pixel(&strip_frame, w, 3, 3), WHITE);
    assert_eq!(pixel(&strip_frame, w, 12, 3), WHITE);
    assert_eq!(pixel(&strip_frame, w, 1, 1), BLACK);
    assert_eq!(ctx.counters().primitive_tests, 2);

    // Fan over the same square.
    let fan = floats(&[2.0, 2.0, 14.0, 2.0, 14.0, 14.0, 2.0, 14.0]);
    ctx.buffer_data(buffer, &fan, Usage::Static).unwrap();
    clear_black(&mut ctx);
    ctx.draw_arrays(Mode::TriangleFan, 0, 4).unwrap();
    let fan_frame = read_all(&ctx, w, h);
    assert_eq!(pixel(&fan_frame, w, 8, 8), WHITE);
    assert_eq!(pixel(&fan_frame, w, 3, 3), WHITE);
    assert_eq!(pixel(&fan_frame, w, 12, 12), WHITE);
    assert_eq!(pixel(&fan_frame, w, 1, 1), BLACK);
    assert_eq!(ctx.counters().primitive_tests, 2 + 2);
    assert_eq!(fan_frame, strip_frame);
}

// ---- Culling and winding ----

fn triangle_scene(vertices: &[f32]) -> Context {
    let (w, h) = (16u32, 16u32);
    let mut ctx = Context::new(w, h).unwrap();
    solid_program(&mut ctx, w, h);
    ctx.uniform_vec4(Uniform::Color, [1.0, 0.0, 0.0, 1.0])
        .unwrap();
    let buffer = ctx.create_buffer();
    ctx.buffer_data(buffer, &floats(vertices), Usage::Static)
        .unwrap();
    let vao = ctx.create_vao();
    ctx.vertex_attrib(vao, 0, buffer, 2, 8, 0, 0).unwrap();
    ctx.bind_vao(vao).unwrap();
    clear_black(&mut ctx);
    ctx
}

#[test]
fn culling_front_and_back_respects_declared_winding() {
    let (w, h) = (16u32, 16u32);

    // Positive screen area: counter-clockwise in NDC, the default front face.
    let ccw = [2.0f32, 2.0, 14.0, 2.0, 2.0, 14.0];
    let mut ctx = triangle_scene(&ccw);
    ctx.draw_arrays(Mode::Triangles, 0, 3).unwrap();
    assert_eq!(pixel(&read_all(&ctx, w, h), w, 4, 4), RED);

    // Cull back faces: the front triangle survives.
    let mut ctx = triangle_scene(&ccw);
    ctx.set_cull_face(true);
    ctx.cull_face(CullFace::Back);
    ctx.front_face(FrontFace::Ccw);
    ctx.draw_arrays(Mode::Triangles, 0, 3).unwrap();
    assert_eq!(pixel(&read_all(&ctx, w, h), w, 4, 4), RED);

    // Cull front faces: the same triangle is discarded.
    let mut ctx = triangle_scene(&ccw);
    ctx.set_cull_face(true);
    ctx.cull_face(CullFace::Front);
    ctx.front_face(FrontFace::Ccw);
    ctx.draw_arrays(Mode::Triangles, 0, 3).unwrap();
    assert_eq!(pixel(&read_all(&ctx, w, h), w, 4, 4), BLACK);
    assert_eq!(ctx.counters().primitive_tests, 0);

    // Clockwise in NDC: back face under the default CCW declaration.
    let cw = [2.0f32, 2.0, 2.0, 14.0, 14.0, 2.0];
    let mut ctx = triangle_scene(&cw);
    ctx.set_cull_face(true);
    ctx.cull_face(CullFace::Back);
    ctx.front_face(FrontFace::Ccw);
    ctx.draw_arrays(Mode::Triangles, 0, 3).unwrap();
    assert_eq!(pixel(&read_all(&ctx, w, h), w, 4, 4), BLACK);

    // Declaring CW as front keeps it, and culling front removes it.
    let mut ctx = triangle_scene(&cw);
    ctx.set_cull_face(true);
    ctx.cull_face(CullFace::Back);
    ctx.front_face(FrontFace::Cw);
    ctx.draw_arrays(Mode::Triangles, 0, 3).unwrap();
    assert_eq!(pixel(&read_all(&ctx, w, h), w, 4, 4), RED);

    let mut ctx = triangle_scene(&cw);
    ctx.set_cull_face(true);
    ctx.cull_face(CullFace::Front);
    ctx.front_face(FrontFace::Cw);
    ctx.draw_arrays(Mode::Triangles, 0, 3).unwrap();
    assert_eq!(pixel(&read_all(&ctx, w, h), w, 4, 4), BLACK);
}

// ---- Clipping ----

const CLIP_VERTEX_SOURCE: &str = r#"#version 300 es
in vec4 a_pos;
out vec4 v_color;
void main() {
    gl_Position = a_pos;
    v_color = vec4(1.0, 1.0, 1.0, 1.0);
}
"#;

const CLIP_FRAGMENT_SOURCE: &str = r#"#version 300 es
precision mediump float;
in vec4 v_color;
out vec4 o_color;
void main() {
    o_color = v_color;
}
"#;

fn clip_scene(vertices: &[f32]) -> (Context, u32) {
    let (w, h) = (16u32, 16u32);
    let mut ctx = Context::new(w, h).unwrap();
    let program = ctx
        .create_program_from_source(CLIP_VERTEX_SOURCE, CLIP_FRAGMENT_SOURCE)
        .expect("clip program");
    ctx.use_program(program).unwrap();
    let buffer = ctx.create_buffer();
    ctx.buffer_data(buffer, &floats(vertices), Usage::Static)
        .unwrap();
    let vao = ctx.create_vao();
    ctx.vertex_attrib(vao, 0, buffer, 4, 16, 0, 0).unwrap();
    ctx.bind_vao(vao).unwrap();
    clear_black(&mut ctx);
    (ctx, w)
}

#[test]
fn geometry_behind_the_camera_is_clipped_away() {
    let (mut ctx, w) = clip_scene(&[
        -1.0, -1.0, -1.0, -1.0, // behind: w < 0
        1.0, -1.0, -1.0, -1.0, 0.0, 1.0, -1.0, -1.0,
    ]);
    ctx.draw_arrays(Mode::Triangles, 0, 3).unwrap();
    assert_eq!(white_count(&read_all(&ctx, w, 16)), 0);
}

#[test]
fn near_and_far_clip_planes_reject_fully_outside_geometry() {
    // Entirely beyond the far plane (z > w) and entirely behind the near
    // plane (z < -w).
    for z in [2.0f32, -3.0] {
        let (mut ctx, w) = clip_scene(&[-1.0, -1.0, z, 1.0, 1.0, -1.0, z, 1.0, 0.0, 1.0, z, 1.0]);
        ctx.draw_arrays(Mode::Triangles, 0, 3).unwrap();
        assert_eq!(white_count(&read_all(&ctx, w, 16)), 0, "z = {z}");
    }
}

#[test]
fn near_plane_clipping_keeps_the_visible_band() {
    // Apex is behind the near plane; clipping produces a trapezoid covering
    // the top band of the viewport (NDC y < -1/3).
    let (mut ctx, w) = clip_scene(&[
        -1.0, -1.0, 0.0, 1.0, 1.0, -1.0, 0.0, 1.0, 0.0, 1.0, -3.0, 1.0,
    ]);
    ctx.draw_arrays(Mode::Triangles, 0, 3).unwrap();
    let frame = read_all(&ctx, w, 16);
    assert_eq!(pixel(&frame, w, 8, 2), WHITE);
    assert_eq!(pixel(&frame, w, 8, 10), BLACK);
}

#[test]
fn x_and_y_clip_planes_do_not_panic_or_draw_outside_the_viewport() {
    // Base and apex both extend outside the guard band; the visible square
    // must still be covered.
    let (mut ctx, w) = clip_scene(&[
        -3.0, -3.0, 0.0, 1.0, 3.0, -3.0, 0.0, 1.0, 0.0, 3.0, 0.0, 1.0,
    ]);
    let result = catch_unwind(AssertUnwindSafe(|| ctx.draw_arrays(Mode::Triangles, 0, 3)));
    assert!(result.unwrap().is_ok(), "clipped triangle draw failed");
    let frame = read_all(&ctx, w, 16);
    // The triangle covers the whole visible square; every corner is inside.
    assert_eq!(pixel(&frame, w, 8, 8), WHITE);
    assert_eq!(pixel(&frame, w, 0, 0), WHITE);
    assert_eq!(pixel(&frame, w, 15, 15), WHITE);
}

#[test]
fn points_and_lines_behind_the_camera_are_clipped() {
    let (mut ctx, w) = clip_scene(&[-1.0, -1.0, 0.0, -1.0]);
    ctx.draw_arrays(Mode::Points, 0, 1).unwrap();
    assert_eq!(white_count(&read_all(&ctx, w, 16)), 0);

    let (mut ctx, w) = clip_scene(&[-1.0, -1.0, 0.0, -1.0, 1.0, 1.0, 0.0, -1.0]);
    ctx.draw_arrays(Mode::Lines, 0, 2).unwrap();
    assert_eq!(white_count(&read_all(&ctx, w, 16)), 0);
}

// ---- Perspective-correct interpolation ----

const PERSPECTIVE_VERTEX_SOURCE: &str = r#"#version 300 es
in vec4 a_pos;
out vec4 v_color;
void main() {
    gl_Position = a_pos;
    v_color = vec4(a_pos.w * 0.25, 0.0, 0.0, 1.0);
}
"#;

#[test]
fn perspective_correct_interpolation_differs_from_screen_linear() {
    let (w, h) = (16u32, 16u32);
    let mut ctx = Context::new(w, h).unwrap();
    let program = ctx
        .create_program_from_source(PERSPECTIVE_VERTEX_SOURCE, CLIP_FRAGMENT_SOURCE)
        .expect("perspective program");
    ctx.use_program(program).unwrap();
    // A and B have w = 1; C has w = 3.
    let vertices = floats(&[
        -1.0, -1.0, 0.0, 1.0, 1.0, -1.0, 0.0, 1.0, -1.0, 1.0, 0.0, 3.0,
    ]);
    let buffer = ctx.create_buffer();
    ctx.buffer_data(buffer, &vertices, Usage::Static).unwrap();
    let vao = ctx.create_vao();
    ctx.vertex_attrib(vao, 0, buffer, 4, 16, 0, 0).unwrap();
    ctx.bind_vao(vao).unwrap();
    clear_black(&mut ctx);
    ctx.draw_arrays(Mode::Triangles, 0, 3).unwrap();
    let frame = read_all(&ctx, w, h);
    let sample = pixel(&frame, w, 2, 2);

    // Screen positions, matching the pipeline's viewport transform.
    let project = |clip: [f32; 4]| {
        let inv = 1.0 / clip[3];
        let ndc_x = clip[0] * inv;
        let ndc_y = clip[1] * inv;
        [
            (ndc_x * 0.5 + 0.5) * w as f32,
            (ndc_y * 0.5 + 0.5) * h as f32,
        ]
    };
    let a = project([-1.0, -1.0, 0.0, 1.0]);
    let b = project([1.0, -1.0, 0.0, 1.0]);
    let c = project([-1.0, 1.0, 0.0, 3.0]);
    let edge = |ax: f32, ay: f32, bx: f32, by: f32, px: f32, py: f32| {
        (bx - ax) * (py - ay) - (by - ay) * (px - ax)
    };
    let px = 2.5f32;
    let py = 2.5f32;
    let area = edge(a[0], a[1], b[0], b[1], c[0], c[1]);
    let b0 = edge(b[0], b[1], c[0], c[1], px, py) / area;
    let b1 = edge(c[0], c[1], a[0], a[1], px, py) / area;
    let b2 = edge(a[0], a[1], b[0], b[1], px, py) / area;
    let linear = 0.25 * b0 + 0.25 * b1 + 0.75 * b2;
    let iw = [1.0f32, 1.0, 1.0 / 3.0];
    let denominator = b0 * iw[0] + b1 * iw[1] + b2 * iw[2];
    let corrected = (b0 * iw[0] * 0.25 + b1 * iw[1] * 0.25 + b2 * iw[2] * 0.75) / denominator;
    let expected = (corrected.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
    let linear_expected = (linear.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;

    assert_eq!(sample[0], expected, "perspective-correct value at (2,2)");
    assert!(
        expected.abs_diff(linear_expected) >= 8,
        "oracle must distinguish perspective-correct from screen-linear"
    );
    assert_eq!(sample[1], 0);
    assert_eq!(sample[3], 255);
}

#[test]
fn orthographic_draws_still_use_the_exact_w_equals_one_path() {
    // The pinned orthographic hash tests are the stronger gate; this local
    // check ensures a w == 1 triangle keeps a constant varying bit-exact.
    let (w, h) = (8u32, 8u32);
    let mut ctx = Context::new(w, h).unwrap();
    let program = ctx
        .create_program_from_source(
            r#"#version 300 es
in vec4 a_pos;
out vec4 v_color;
uniform vec4 u_color;
void main() {
    gl_Position = a_pos;
    v_color = u_color;
}
"#,
            CLIP_FRAGMENT_SOURCE,
        )
        .unwrap();
    ctx.use_program(program).unwrap();
    ctx.set_uniform_vec4("u_color", [0.13, 0.42, 0.71, 1.0])
        .unwrap();
    let buffer = ctx.create_buffer();
    ctx.buffer_data(
        buffer,
        &floats(&[
            -1.0, -1.0, 0.0, 1.0, 3.0, -1.0, 0.0, 1.0, -1.0, 3.0, 0.0, 1.0,
        ]),
        Usage::Static,
    )
    .unwrap();
    let vao = ctx.create_vao();
    ctx.vertex_attrib(vao, 0, buffer, 4, 16, 0, 0).unwrap();
    ctx.bind_vao(vao).unwrap();
    clear_black(&mut ctx);
    ctx.draw_arrays(Mode::Triangles, 0, 3).unwrap();
    // Constant varying must encode exactly once across the covered region.
    let frame = read_all(&ctx, w, h);
    let first = pixel(&frame, w, 2, 2);
    assert_eq!(first[0], (0.13f32 * 255.0 + 0.5) as u8);
    assert_eq!(first[1], (0.42f32 * 255.0 + 0.5) as u8);
    assert_eq!(first[2], (0.71f32 * 255.0 + 0.5) as u8);
    for (index, chunk) in frame.as_chunks::<4>().0.iter().enumerate() {
        if *chunk != BLACK {
            assert_eq!(chunk, &first, "varying drifted at pixel {index}");
        }
    }
}

// ---- Snapshot state ----

#[test]
fn snapshot_round_trips_element_buffer_and_cull_state() {
    let (w, h) = (16u32, 16u32);
    let mut ctx = Context::new(w, h).unwrap();
    solid_program(&mut ctx, w, h);
    ctx.uniform_vec4(Uniform::Color, [1.0, 0.0, 0.0, 1.0])
        .unwrap();
    let buffer = ctx.create_buffer();
    ctx.buffer_data(
        buffer,
        &floats(&[2.0, 2.0, 2.0, 14.0, 14.0, 2.0]),
        Usage::Static,
    )
    .unwrap();
    let vao = ctx.create_vao();
    ctx.vertex_attrib(vao, 0, buffer, 2, 8, 0, 0).unwrap();
    ctx.bind_vao(vao).unwrap();
    let elements = ctx.create_buffer();
    ctx.buffer_data(elements, &[0, 0, 1, 0, 2, 0], Usage::Static)
        .unwrap();
    ctx.bind_element_buffer(Some(elements)).unwrap();
    ctx.set_cull_face(true);
    ctx.cull_face(CullFace::Front);
    ctx.front_face(FrontFace::Cw);

    let snapshot = ctx.snapshot();

    // Move every piece of new state somewhere else.
    ctx.bind_element_buffer(None).unwrap();
    ctx.set_cull_face(false);
    ctx.cull_face(CullFace::Back);
    ctx.front_face(FrontFace::Ccw);
    assert_ne!(ctx.snapshot(), snapshot);

    ctx.restore(&snapshot).unwrap();
    assert_eq!(ctx.snapshot(), snapshot);

    // The element binding is restored: the draw succeeds and the front face
    // is still culled under the restored state.
    clear_black(&mut ctx);
    ctx.draw_elements(Mode::Triangles, 3, IndexType::U16)
        .unwrap();
    assert_eq!(pixel(&read_all(&ctx, w, h), w, 4, 4), BLACK);

    // Switching the rest of the state reveals the restored binding.
    ctx.set_cull_face(false);
    clear_black(&mut ctx);
    ctx.draw_elements(Mode::Triangles, 3, IndexType::U16)
        .unwrap();
    assert_eq!(pixel(&read_all(&ctx, w, h), w, 4, 4), RED);

    // A second restore must reproduce the identical byte stream.
    let again = ctx.snapshot();
    ctx.bind_element_buffer(None).unwrap();
    ctx.restore(&snapshot).unwrap();
    assert_eq!(ctx.snapshot(), snapshot);
    assert_ne!(again, snapshot);
}

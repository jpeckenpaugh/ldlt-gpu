# Lodolite GLES — restricted GLSL ES 3.00/3.10 workload subset

Status: **v0.1 Sprint 3 subset implemented and locally tested.** This is a
capability profile, not a conformance claim. The subset is chosen so the
Lodolite deterministic workloads can be expressed in shader source while the
pipeline stays snapshot-safe. Constructs outside the grammar below are rejected
with a deterministic line/column diagnostic.

Entry point:

```rust
let program = ctx.create_program_from_source(vertex_src, fragment_src)?;
ctx.use_program(program)?;
ctx.set_uniform_mat4("u_mvp", &projection)?;
ctx.set_uniform_vec4("u_color", [1.0, 0.5, 0.25, 1.0])?;
ctx.draw_arrays(Mode::Triangles, 0, 6)?;
```

`create_program_from_source` returns `Result<ProgramId, GlslError>`. Compile
errors implement `Display` as `vertex shader 3:5: <message>` and carry
`stage`, `line`, `column` and `message` fields.

## Grammar subset

```
translation_unit := [ "#version 300 es" ] { declaration } EOF

declaration := precision_decl
             | struct_decl
             | "uniform" type declarator { "," declarator } ";"
             | "const" type declarator "=" expression { "," ... } ";"
             | ("in" | "out") type declarator { "," declarator } ";"
             | function_def

struct_decl := "struct" IDENT "{" { type IDENT { "," IDENT } ";" } "}"

function_def := ("void" | type) IDENT "(" [ param { "," param } ] ")" block
param := type IDENT

precision_decl := ("highp" | "mediump" | "lowp") type ";"

type := "float" | "int" | "bool"
      | "vec2" | "vec3" | "vec4"
      | "ivec2" | "ivec3" | "ivec4"
      | "bvec2" | "bvec3" | "bvec4"
      | "mat2" | "mat3" | "mat4"
      | "sampler2D"
      | IDENT                         // a previously declared struct

statement := block
           | "const"? type declarator { "," declarator } ";"
           | lvalue "=" expression ";"
           | "if" "(" expression ")" statement [ "else" statement ]
           | "for" "(" [declaration | assignment] ";" [expression] ";"
                      [assignment] ")" statement
           | "while" "(" expression ")" statement
           | "switch" "(" expression ")" "{" { case } "}"
           | "break" ";"
           | "continue" ";"
           | "return" [expression] ";"
           | "discard" ";"

case := ("case" expression ":" | "default" ":") { statement }

lvalue := IDENT { "." IDENT | "[" expression "]" }
declarator := IDENT [ "[" INTEGER "]" ] [ "=" expression ]

expression := logical_or
logical_or  := logical_and { "||" logical_and }
logical_and := comparison { "&&" comparison }
comparison  := additive { ("<"|"<="|">"|">="|"=="|"!=") additive }
additive    := multiplicative { ("+"|"-") multiplicative }
multiplicative := unary { ("*"|"/") unary }
unary       := ("-"|"!"|"+") unary | postfix
postfix     := primary { "." IDENT | "[" expression "]" }
primary     := FLOAT | INT | "true" | "false"
             | IDENT
             | "(" expression ")"
             | type "(" [ expression { "," expression } ] ")"
             | type "[" INTEGER "]" "(" [ expression { "," expression } ] ")"
             | IDENT "(" [ expression { "," expression } ] ")"
             | "texture" "(" expression "," expression ")"
```

Notes:

- `#version 300 es` is optional but, if present, must be the first token on the
  first line. Any other `#` directive is an error.
- `precision` statements are parsed and ignored; the profile always evaluates
  in f32. They may appear at global scope in either stage.
- `//` and `/* ... */` comments are skipped.
- `if`/`else`, loop and `switch` bodies may be a block or a single statement.
- `for` supports one declaration or assignment initializer, an optional
  condition and one assignment step. `break` and `continue` work in loops;
  `continue` in a `for` runs the step before re-testing. `do ... while` is not
  supported and is rejected with a positioned diagnostic.
- A loop is capped at 1,000,000 iterations. Exceeding the cap fails the draw
  with `Error::InvalidParameter` rather than hanging.
- `switch` selects on an `int`; case labels must be integer constant
  expressions. Cases fall through until `break`, as in GLSL.
- `&&` and `||` short-circuit and require `bool` operands.
- Swizzles accept 1–4 selectors from either `xyzw` or `rgba` (not mixed).
  Every selector must be in range for the source vector. Swizzles work on
  float, integer and boolean vectors and preserve the component kind.
- There is no assignment expression, only an assignment statement. Targets may
  be a local scalar/vector/matrix, an array element, a struct field, a varying,
  `gl_Position`, a fragment output, or a whole array/struct initialized with a
  constructor. Swizzle assignment is not supported.

## Stage interface

### Vertex inputs (fixed names)

Attributes bind by name, not by declaration order:

| Name | Attribute location | Accepted types |
|---|---|---|
| `a_pos` | 0 | `vec2`, `vec3`, `vec4` |
| `a_uv` | 1 | `vec2` |
| `a_offset` | 2 | `vec2`, `vec3` |
| `a_color` | 3 | `vec3`, `vec4` |

Declare only the inputs you use. Unknown names are compile errors.

### Varyings

- Vertex declares `out` varyings; fragment declares matching `in` varyings.
- Matching is by name and exact type; mismatches are link errors.
- `float`, `vec2`, `vec3` and `vec4` are supported.
- At most **two** varyings are supported, because the pipeline interpolates two
  `vec4` slots. Unused components are zero-filled.
- Varying interpolation is the pipeline's existing barycentric interpolation.

### Vertex position

`gl_Position` is an implicit `vec4` output. A vertex shader must assign it at
least once (checked syntactically) or compilation fails. It is clip space; the
pipeline performs perspective division and the viewport transform exactly as
for built-in programs.

### Fragment outputs and discard

- A fragment shader declares one to four `out vec4` variables. Declaration
  order selects the colour attachment: output `i` is routed to attachment `i`.
- With a single declared output, the value is replicated to every attachment
  selected by `draw_buffers`, preserving the M0–M4 behaviour. With two or more,
  each attachment reads its corresponding output; a declared output that is
  never assigned reads zero rather than another output's value.
- Assigning at least one output is required. `draw_buffers` still selects which
  attachments are written.
- `gl_FragCoord` is available in the fragment stage as a `vec4`: `(x, y, z, w)`
  with a half-pixel centre, window-space depth in `z`, and `1/w` in `w`.
- `texture(sampler, vec2)` samples texture unit 0 with the existing sampler
  state (nearest/linear, wrap, sRGB decode, mip/LOD) and the program layer.
- `discard` skips the fragment before depth, stencil and colour writes,
  matching the built-in `Sprite` path.
- Derivatives (`dFdx`, `dFdy`, `fwidth`) are **deferred**; see the limits below.

## Types, arrays and structs

- Scalar, vector and matrix constructors follow GLSL component rules:
  scalar splat, component concatenation, matrix-from-scalar diagonal, and
  component or matrix copies. `ivec*`/`bvec*` constructors accept int, float,
  bool and matching vectors.
- Integer arithmetic is wrapping `i32`; integer division by zero yields `0`.
  Boolean vectors support constructors, swizzles and whole-value `==`/`!=`.
- Matrix operations implemented for `mat2`/`mat3`/`mat4`:
  `matrix * vector`, `matrix * matrix`, `matrix +/- matrix`, and
  `matrix * scalar` / `scalar * matrix` / `matrix / scalar`.
  Multiplication uses column-major, source-order arithmetic matching the
  built-in `mat4 * vec4` expression order.
- Arrays are **local only**, use a positive integer literal size and are
  indexed with an `int`. Initialization uses `type[N](...)`; assignment to an
  element uses `a[i] = ...`. At most one array dimension is supported, and the
  element type must be a scalar, vector or matrix.
- Structs are **local only**. Fields must be scalar, vector or matrix types.
  Construction uses `S(...)`, fields are read/written with `.name`, and arrays
  of structs / nested arrays / nested struct fields are rejected.
- Arrays and structs cannot be function parameters or return values, cannot be
  `const`, and cannot be copied by bare name. Whole-value initialization or
  assignment uses a constructor. The compiler flattens them into ordinary local
  slots, so the interpreter never allocates an aggregate value.
- A runtime array index outside `[0, len)` is clamped deterministically. GLSL
  leaves this undefined; the profile chooses clamping so malformed shaders
  cannot panic or read another variable's storage.

## User functions

- Functions have scalar/vector/matrix parameters and an optional
  scalar/vector/matrix return type. Calls are expressions, and this subset has
  no expression-statement form, so `void` functions cannot be called. Use a
  return value or restructure the shader.
- Functions may call functions declared later in the same stage. Recursion,
  direct or indirect, is rejected with a positioned diagnostic.
- Parameters are passed by value. A function's local slots are reset to their
  typed zero values on every call, so repeated calls do not leak state.
- Functions can read stage globals and global `const` values.
- Only `void main()` is an entry point; `main` cannot take parameters.

## Built-in math functions

`abs`, `floor`, `ceil`, `fract`, `min`, `max`, `clamp`, `mix`, `step`,
`smoothstep`, `dot`, `length`, `normalize`, `sqrt`, `pow`.

All operate on float scalars/vectors (with the usual argument-shape rules for
`step` and `mix`). `sqrt` uses a fixed Newton iteration and `pow` uses exact
repeated multiplication for small integer exponents and a fixed series
otherwise, so results are host-independent. `sin`, `cos`, `tan`, `exp`, `log`,
`mod` and matrix built-ins are not implemented.

## Uniforms

Uniforms are declared with `uniform` in the stage that uses them. A name used in
both stages must be declared in both stages with the same type; linking merges
them into one program-wide slot. Values start at zero (a matrix starts as all
zeros, not identity).

Upload by name on the currently bound GLSL program:

```rust
set_uniform_f32 / set_uniform_i32 / set_uniform_bool
set_uniform_vec2 / set_uniform_vec3 / set_uniform_vec4
set_uniform_ivec2 / set_uniform_ivec3 / set_uniform_ivec4
set_uniform_bvec2 / set_uniform_bvec3 / set_uniform_bvec4
set_uniform_mat2 / set_uniform_mat3 / set_uniform_mat4
```

An unknown name or a type mismatch returns `Error::InvalidParameter`. The old
slot API is also mapped for GLSL programs so existing draw code works:

| `Uniform` slot | GLSL name |
|---|---|
| `Mvp` | `u_mvp` |
| `TextureMatrix` | `u_tex_matrix` |
| `Color` | `u_color` |
| `Layer` | program layer (not a shader uniform) |

If the named uniform is not declared the slot upload is a no-op, mirroring the
built-in API's treatment of inapplicable slots.

Only texture unit 0 is sampled. A `sampler2D` uniform is a name only; its value
is not uploaded. Declaring a sampler in the fragment stage makes the draw
require a bound texture on unit 0.

Uniform blocks (`uniform Block { ... };`) are **deferred** by admission: no
named v0.1 workload requires them. They are rejected with `uniform blocks are
not supported` rather than silently ignored.

## IR

Both stages compile to a small explicit tree, not GLSL bytecode. Sprint 3 adds
function calls, dynamic local indexing, loops, switch, short-circuit logical
ops and built-ins:

```text
IrExpr := Const(value)
        | Attribute(location, type)
        | Varying(index, type)
        | Uniform(index)
        | Local(index)
        | LocalIndex(base, stride, len, index)
        | FragCoord
        | Sample { sampler, coord }
        | Unary(op, expr)
        | Binary(op, left, right)
        | Logical { and, left, right }
        | MatrixMul { type, matrix, vector }
        | Swizzle(expr, selector)
        | Construct(type, [expr])
        | Builtin(op, [expr])
        | Call { function, [expr] }

IrStmt := StoreLocal(index, expr)
        | StoreLocalIndex { base, stride, len, index, value }
        | StorePosition(expr)
        | StoreVarying(index, expr)
        | StoreOutput(index, expr)
        | If(cond, [stmt], [stmt])
        | While { condition, body, step }
        | Switch { selector, cases, default }
        | Break | Continue
        | Discard
        | Return([expr])
```

The compiler resolves names to slots and inserts explicit conversions:
`float(int)`, `int(float)`, scalar/vector broadcasts and vector constructors all
appear in the IR. There are no hidden promotions at execution time. Linking
rewrites stage-local uniform and varying indices to program-wide indices.

Local slots are initialised to the zero value of their declared type: `float`
`0.0`, `int` `0`, `bool` `false`, `vecN` an all-zero vector, matrices all-zero
(not identity). Array elements and struct fields are flattened into consecutive
slots with the same typed-zero rule. Global `const` declarations are
constant-folded at compile time and stored into local slots in a prelude. Local
`const` declarations are also constant-folded. Shadowing in an inner block is
allowed; duplicate declarations in one scope are rejected.

## Determinism rules

- Arithmetic is `f32` with explicit operations in source order. The interpreter
  never fuses multiply-add; `a * b + c` is two operations, as written.
- `mat2/3/4 * vec` and `mat * mat` use column-major source order so identical
  inputs produce identical bits on every host.
- Texture sampling reuses exactly one sampler implementation and increments the
  ordinary `texture_samples` counter.
- Integer arithmetic is wrapping (`i32`). Integer division by zero is defined
  as `0`; floating-point division follows IEEE-754. `int(float)` truncates
  toward zero and saturates at the `i32` bounds rather than trapping.
  NaN/Infinity literals are rejected and non-finite `gl_Position.w` is rejected
  at draw time.
- Execution order is fixed: vertices in draw order, fragments in raster order,
  statements in source order, `if` selects one branch, `switch` falls through
  in source order. Loops stop at the documented cap. No threads, timers,
  randomness or iteration over unordered containers.
- Programs are immutable after compilation; the only mutable state is the
  uniform table and program layer. There is no per-draw hidden state.
- Snapshot stores the two source strings and uniform values and recompiles on
  restore. Compilation is deterministic, so restored programs execute
  identically; snapshot portability across compiler versions is not guaranteed.
  Sampler uniforms carry no state and are not serialised.

## Limitations / deferred

- **Derivatives are deferred, not faked.** The fragment interpreter executes
  one fragment at a time and the pipeline only exposes a triangle-level
  derivative for texture LOD. There is no per-quad neighbour model from which
  `dFdx`/`dFdy`/`fwidth` of an arbitrary expression could be recovered; adding
  them would require a raster sample grid or forward-mode derivative
  propagation. `dFdx`/`dFdy`/`fwidth` are therefore rejected as unknown
  functions until that work has its own oracle.
- **Uniform blocks are deferred** by the same admission rule recorded in the
  SOW; no named v0.1 workload requires them.
- No recursion, no function overloads, no `inout`/`out` parameters, no
  arrays/structs as parameters or returns, no void function calls in statement
  position.
- No `do`/`while`, `?:`, `++`, `--`, compound assignment, bit operations,
  `%`, preprocessor macros, `samplerCube`, `sampler2DArray`, or `gl_FrontFacing`.
- Texture sampling remains `texture(sampler2D, vec2)` on unit 0 only; no
  `textureLod`/`textureGrad`, integer samplers or explicit-LOD forms.
- No `sin`/`cos`/`exp`/`log` built-ins and no matrix built-ins (`transpose`,
  `inverse`, etc.).
- The front end is an interpreter. It is substantially slower per vertex and
  fragment than a built-in path, and it allocates one local-value vector per
  stage execution. The vertical slice targets correctness and determinism, not
  shader throughput; measured workloads should treat interpreted programs as a
  separate path.

## Adding a built-in program

The existing `BuiltinProgram` model is unchanged. To add a new fixed workload:

1. Add the enum variant in `crates/ldlt-gles/src/lib.rs` and its stable snapshot code in
   `BuiltinProgram::code`/`from_code`.
2. Extend the vertex/fragment matches in `crates/ldlt-gles/src/pipeline.rs`, keeping the
   built-in branch separate from the `shader.is_some()` branch.
3. Add exact pixel tests in `crates/ldlt-gles/tests/` and, if it is a workload fixture,
   a SHA-256 parity check.
4. If the workload can be expressed in the GLSL subset, prefer adding it as a
   GLSL program in a test instead; no snapshot format change is then needed.

## Parity with built-ins

The built-in `Solid` and `Textured` programs compute their colour and tint by
interpolating a constant vertex varying. A GLSL program that does the same
(`v_color = u_color`, then reads `v_color` in the fragment stage) is bit-exact
with the built-in path; the parity tests use non-trivial values
(`[0.3, 0.7, 0.2, 0.9]`) and compare the full frame byte-for-byte.

A GLSL program that reads the uniform directly in the fragment stage is
mathematically equivalent but can differ by **at most 1 LSB per channel** after
8-bit encoding, because interpolating a constant need not return the exact
constant. This is not a texture/filtering difference; it is the same
interpolation rounding the built-in applies. The tolerance is documented and
covered by `uniform_only_solid_is_within_one_lsb_of_builtin`.

The textured parity shader applies the tint with `texture(...) * v_tint`, the
same operand order as the built-in `Textured` program, and is bit-exact with a
non-white tint. Both paths use the same sampler state and nearest filtering, so
no filtering tolerance is needed.

## Evidence

Commands (run from the workspace root):

```
cargo test -p ldlt-gles --locked --offline
cargo clippy -p ldlt-gles --all-targets --locked --offline -- -D warnings
cargo run --release -p ldlt-gles --example checkers_parity
cargo run -p ldlt-gles --example glsl_workload
```

`crates/ldlt-gles/tests/glsl.rs` covers compile diagnostics, bit-exact solid/textured
parity with built-ins when the shader mirrors their varying path, the documented
1-LSB tolerance for uniform-only solid colour, sprite discard, uniform upload,
typed zero initialisation of uninitialised locals, swizzle validation,
constructor/const execution, snapshot round-trip and an optional full Checkers
port.

Sprint 3 adds:

- `loops_functions_arrays_structs_switch_and_matrices_have_exact_output` — a
  rendered 4x4 exact pixel oracle exercising `for`, `while`, user functions,
  arrays, structs, `switch`, `&&`/`||`, `ivec3`, `bvec3`, `mat2/3/4` and math
  built-ins.
- `gl_frag_coord_is_window_space_and_deterministic` — exact `gl_FragCoord.xy`
  and `w` values in a rendered frame.
- `distinct_mrt_fragment_outputs_route_to_attachments` — two named fragment
  outputs routed to two colour attachments, including snapshot restore.
- `sprint3_negative_diagnostics_are_positioned_and_stable` — negative tests for
  a non-int switch selector, unknown struct field, out-of-range constant index,
  recursion, deferred derivatives, and deferred uniform blocks.
- `named_sprint3_shader_workload_matches_pinned_hash` and the
  `glsl_workload` example — a 64x64 named workload pinned by SHA-256.

The existing Checkers GLSL port still asserts the three fixture hashes
(`6c76c3…`, `3836c9…`, `0ae34b…`), proving the interpreter reproduces the
built-in arithmetic at 1280x720.

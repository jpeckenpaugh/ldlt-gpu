//! Types, values and operators shared by the GLSL subset compiler and IR.

use crate::{Counters, Error};

/// Shader stage, used for diagnostics and stage-specific rules.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShaderStage {
    /// Vertex shader stage.
    Vertex,
    /// Fragment shader stage.
    Fragment,
}

impl ShaderStage {
    pub(crate) fn name(self) -> &'static str {
        match self {
            ShaderStage::Vertex => "vertex",
            ShaderStage::Fragment => "fragment",
        }
    }
}

/// The GLSL ES 3.00 types accepted by the subset.
///
/// Arrays and structs are not runtime `Value` types: the compiler lowers a
/// local array or struct variable to a run of scalar/vector slots. This keeps
/// the interpreter free of aggregate allocation while still supporting the
/// practical local uses of arrays and structs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Type {
    Float,
    Int,
    Bool,
    Vec2,
    Vec3,
    Vec4,
    Ivec2,
    Ivec3,
    Ivec4,
    Bvec2,
    Bvec3,
    Bvec4,
    Mat2,
    Mat3,
    Mat4,
    Sampler2D,
}

impl Type {
    pub(crate) fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "float" => Type::Float,
            "int" => Type::Int,
            "bool" => Type::Bool,
            "vec2" => Type::Vec2,
            "vec3" => Type::Vec3,
            "vec4" => Type::Vec4,
            "ivec2" => Type::Ivec2,
            "ivec3" => Type::Ivec3,
            "ivec4" => Type::Ivec4,
            "bvec2" => Type::Bvec2,
            "bvec3" => Type::Bvec3,
            "bvec4" => Type::Bvec4,
            "mat2" => Type::Mat2,
            "mat3" => Type::Mat3,
            "mat4" => Type::Mat4,
            "sampler2D" => Type::Sampler2D,
            _ => return None,
        })
    }

    /// Number of scalar components. A matrix counts as n*n; a sampler as 1.
    pub(crate) fn components(self) -> usize {
        match self {
            Type::Float | Type::Int | Type::Bool | Type::Sampler2D => 1,
            Type::Vec2 | Type::Ivec2 | Type::Bvec2 => 2,
            Type::Vec3 | Type::Ivec3 | Type::Bvec3 => 3,
            Type::Vec4 | Type::Ivec4 | Type::Bvec4 => 4,
            Type::Mat2 => 4,
            Type::Mat3 => 9,
            Type::Mat4 => 16,
        }
    }

    pub(crate) fn is_float_scalar(self) -> bool {
        matches!(self, Type::Float)
    }

    pub(crate) fn is_int_scalar(self) -> bool {
        matches!(self, Type::Int)
    }

    pub(crate) fn is_scalar(self) -> bool {
        matches!(self, Type::Float | Type::Int | Type::Bool)
    }

    pub(crate) fn is_vector(self) -> bool {
        matches!(
            self,
            Type::Vec2
                | Type::Vec3
                | Type::Vec4
                | Type::Ivec2
                | Type::Ivec3
                | Type::Ivec4
                | Type::Bvec2
                | Type::Bvec3
                | Type::Bvec4
        )
    }

    pub(crate) fn is_matrix(self) -> bool {
        matches!(self, Type::Mat2 | Type::Mat3 | Type::Mat4)
    }

    /// A float scalar or float vector. Matrices are excluded because most
    /// component-wise arithmetic on them has matrix-specific semantics.
    pub(crate) fn is_float_vector(self) -> bool {
        matches!(self, Type::Vec2 | Type::Vec3 | Type::Vec4)
    }

    pub(crate) fn is_int_vector(self) -> bool {
        matches!(self, Type::Ivec2 | Type::Ivec3 | Type::Ivec4)
    }

    pub(crate) fn is_bool_vector(self) -> bool {
        matches!(self, Type::Bvec2 | Type::Bvec3 | Type::Bvec4)
    }

    pub(crate) fn is_float_based(self) -> bool {
        matches!(
            self,
            Type::Float
                | Type::Vec2
                | Type::Vec3
                | Type::Vec4
                | Type::Mat2
                | Type::Mat3
                | Type::Mat4
        )
    }

    pub(crate) fn is_int_based(self) -> bool {
        matches!(self, Type::Int | Type::Ivec2 | Type::Ivec3 | Type::Ivec4)
    }

    /// Build a vector of the same component kind as `self` with `len`
    /// components. Used by swizzle typing.
    pub(crate) fn with_vector_len(self, len: usize) -> Option<Type> {
        if len == 0 || len > 4 {
            return None;
        }
        Some(match (self, len) {
            (Type::Float | Type::Vec2 | Type::Vec3 | Type::Vec4, 1) => Type::Float,
            (Type::Int | Type::Ivec2 | Type::Ivec3 | Type::Ivec4, 1) => Type::Int,
            (Type::Bool | Type::Bvec2 | Type::Bvec3 | Type::Bvec4, 1) => Type::Bool,
            (Type::Float | Type::Vec2 | Type::Vec3 | Type::Vec4, 2) => Type::Vec2,
            (Type::Float | Type::Vec2 | Type::Vec3 | Type::Vec4, 3) => Type::Vec3,
            (Type::Float | Type::Vec2 | Type::Vec3 | Type::Vec4, 4) => Type::Vec4,
            (Type::Int | Type::Ivec2 | Type::Ivec3 | Type::Ivec4, 2) => Type::Ivec2,
            (Type::Int | Type::Ivec2 | Type::Ivec3 | Type::Ivec4, 3) => Type::Ivec3,
            (Type::Int | Type::Ivec2 | Type::Ivec3 | Type::Ivec4, 4) => Type::Ivec4,
            (Type::Bool | Type::Bvec2 | Type::Bvec3 | Type::Bvec4, 2) => Type::Bvec2,
            (Type::Bool | Type::Bvec2 | Type::Bvec3 | Type::Bvec4, 3) => Type::Bvec3,
            (Type::Bool | Type::Bvec2 | Type::Bvec3 | Type::Bvec4, 4) => Type::Bvec4,
            _ => return None,
        })
    }

    pub(crate) fn default_value(self) -> Value {
        match self {
            Type::Float => Value::Float(0.0),
            Type::Int => Value::Int(0),
            Type::Bool => Value::Bool(false),
            Type::Vec2 => Value::Vec2([0.0; 2]),
            Type::Vec3 => Value::Vec3([0.0; 3]),
            Type::Vec4 => Value::Vec4([0.0; 4]),
            Type::Ivec2 => Value::Ivec2([0; 2]),
            Type::Ivec3 => Value::Ivec3([0; 3]),
            Type::Ivec4 => Value::Ivec4([0; 4]),
            Type::Bvec2 => Value::Bvec2([false; 2]),
            Type::Bvec3 => Value::Bvec3([false; 3]),
            Type::Bvec4 => Value::Bvec4([false; 4]),
            Type::Mat2 => Value::Mat2([0.0; 4]),
            Type::Mat3 => Value::Mat3([0.0; 9]),
            Type::Mat4 => Value::Mat4([0.0; 16]),
            Type::Sampler2D => Value::Sampler,
        }
    }

    pub(crate) fn code(self) -> u8 {
        match self {
            Type::Float => 0,
            Type::Int => 1,
            Type::Bool => 2,
            Type::Vec2 => 3,
            Type::Vec3 => 4,
            Type::Vec4 => 5,
            Type::Mat4 => 6,
            Type::Sampler2D => 7,
            Type::Ivec2 => 8,
            Type::Ivec3 => 9,
            Type::Ivec4 => 10,
            Type::Bvec2 => 11,
            Type::Bvec3 => 12,
            Type::Bvec4 => 13,
            Type::Mat2 => 14,
            Type::Mat3 => 15,
        }
    }
}

/// A runtime value. Samplers carry no data because the subset samples the
/// texture bound to unit 0. Arrays and structs never appear as values.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Value {
    Float(f32),
    Int(i32),
    Bool(bool),
    Vec2([f32; 2]),
    Vec3([f32; 3]),
    Vec4([f32; 4]),
    Ivec2([i32; 2]),
    Ivec3([i32; 3]),
    Ivec4([i32; 4]),
    Bvec2([bool; 2]),
    Bvec3([bool; 3]),
    Bvec4([bool; 4]),
    Mat2([f32; 4]),
    Mat3([f32; 9]),
    Mat4([f32; 16]),
    Sampler,
}

impl Value {
    pub(crate) fn ty(self) -> Type {
        match self {
            Value::Float(_) => Type::Float,
            Value::Int(_) => Type::Int,
            Value::Bool(_) => Type::Bool,
            Value::Vec2(_) => Type::Vec2,
            Value::Vec3(_) => Type::Vec3,
            Value::Vec4(_) => Type::Vec4,
            Value::Ivec2(_) => Type::Ivec2,
            Value::Ivec3(_) => Type::Ivec3,
            Value::Ivec4(_) => Type::Ivec4,
            Value::Bvec2(_) => Type::Bvec2,
            Value::Bvec3(_) => Type::Bvec3,
            Value::Bvec4(_) => Type::Bvec4,
            Value::Mat2(_) => Type::Mat2,
            Value::Mat3(_) => Type::Mat3,
            Value::Mat4(_) => Type::Mat4,
            Value::Sampler => Type::Sampler2D,
        }
    }

    /// Float components of scalar/vector values, zero padded to four.
    /// Integer and boolean values are converted; matrices and samplers are not
    /// component-addressable and read as zeros.
    pub(crate) fn components(self) -> [f32; 4] {
        match self {
            Value::Float(v) => [v, 0.0, 0.0, 0.0],
            Value::Int(v) => [v as f32, 0.0, 0.0, 0.0],
            Value::Bool(v) => [f32::from(v as u8), 0.0, 0.0, 0.0],
            Value::Vec2(v) => [v[0], v[1], 0.0, 0.0],
            Value::Vec3(v) => [v[0], v[1], v[2], 0.0],
            Value::Vec4(v) => v,
            Value::Ivec2(v) => [v[0] as f32, v[1] as f32, 0.0, 0.0],
            Value::Ivec3(v) => [v[0] as f32, v[1] as f32, v[2] as f32, 0.0],
            Value::Ivec4(v) => [v[0] as f32, v[1] as f32, v[2] as f32, v[3] as f32],
            Value::Bvec2(v) => [f32::from(v[0] as u8), f32::from(v[1] as u8), 0.0, 0.0],
            Value::Bvec3(v) => [
                f32::from(v[0] as u8),
                f32::from(v[1] as u8),
                f32::from(v[2] as u8),
                0.0,
            ],
            Value::Bvec4(v) => [
                f32::from(v[0] as u8),
                f32::from(v[1] as u8),
                f32::from(v[2] as u8),
                f32::from(v[3] as u8),
            ],
            Value::Mat2(_) | Value::Mat3(_) | Value::Mat4(_) | Value::Sampler => [0.0; 4],
        }
    }

    pub(crate) fn int_components(self) -> [i32; 4] {
        match self {
            Value::Int(v) => [v, 0, 0, 0],
            Value::Ivec2(v) => [v[0], v[1], 0, 0],
            Value::Ivec3(v) => [v[0], v[1], v[2], 0],
            Value::Ivec4(v) => v,
            _ => [0; 4],
        }
    }

    pub(crate) fn bool_components(self) -> [bool; 4] {
        match self {
            Value::Bool(v) => [v, false, false, false],
            Value::Bvec2(v) => [v[0], v[1], false, false],
            Value::Bvec3(v) => [v[0], v[1], v[2], false],
            Value::Bvec4(v) => v,
            _ => [false; 4],
        }
    }

    pub(crate) fn from_components(ty: Type, components: [f32; 4]) -> Value {
        match ty {
            Type::Float => Value::Float(components[0]),
            Type::Vec2 => Value::Vec2([components[0], components[1]]),
            Type::Vec3 => Value::Vec3([components[0], components[1], components[2]]),
            Type::Vec4 => Value::Vec4(components),
            Type::Int => Value::Int(components[0] as i32),
            Type::Ivec2 => Value::Ivec2([components[0] as i32, components[1] as i32]),
            Type::Ivec3 => Value::Ivec3([
                components[0] as i32,
                components[1] as i32,
                components[2] as i32,
            ]),
            Type::Ivec4 => Value::Ivec4([
                components[0] as i32,
                components[1] as i32,
                components[2] as i32,
                components[3] as i32,
            ]),
            Type::Bool => Value::Bool(components[0] != 0.0),
            Type::Bvec2 => Value::Bvec2([components[0] != 0.0, components[1] != 0.0]),
            Type::Bvec3 => Value::Bvec3([
                components[0] != 0.0,
                components[1] != 0.0,
                components[2] != 0.0,
            ]),
            Type::Bvec4 => Value::Bvec4([
                components[0] != 0.0,
                components[1] != 0.0,
                components[2] != 0.0,
                components[3] != 0.0,
            ]),
            _ => ty.default_value(),
        }
    }

    pub(crate) fn as_bool(self) -> bool {
        matches!(self, Value::Bool(true))
    }
}

/// Component selection for a swizzle. `components[k]` is the source index.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Swizzle {
    pub(crate) components: [u8; 4],
    pub(crate) len: u8,
}

impl Swizzle {
    pub(crate) fn result_type(self, source: Type) -> Option<Type> {
        source.with_vector_len(self.len as usize)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum UnOp {
    Neg,
    Not,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
    Lt,
    Le,
    Gt,
    Ge,
    Eq,
    Ne,
}

impl BinOp {
    pub(crate) fn is_comparison(self) -> bool {
        matches!(
            self,
            BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge | BinOp::Eq | BinOp::Ne
        )
    }
}

fn float_pair(op: BinOp, a: f32, b: f32) -> f32 {
    match op {
        BinOp::Add => a + b,
        BinOp::Sub => a - b,
        BinOp::Mul => a * b,
        BinOp::Div => a / b,
        _ => 0.0,
    }
}

fn int_pair(op: BinOp, a: i32, b: i32) -> i32 {
    match op {
        BinOp::Add => a.wrapping_add(b),
        BinOp::Sub => a.wrapping_sub(b),
        BinOp::Mul => a.wrapping_mul(b),
        // Documented deterministic rule: integer division by zero yields 0.
        BinOp::Div => {
            if b == 0 {
                0
            } else {
                a.wrapping_div(b)
            }
        }
        _ => 0,
    }
}

/// Multiply a column-major matrix by a vector using the same operation order
/// as the built-in pipeline, so identical inputs produce identical bits.
pub(crate) fn mat4_mul_vec4(matrix: &[f32; 16], value: [f32; 4]) -> [f32; 4] {
    let mut out = [0.0f32; 4];
    for row in 0..4 {
        out[row] = matrix[row] * value[0]
            + matrix[4 + row] * value[1]
            + matrix[8 + row] * value[2]
            + matrix[12 + row] * value[3];
    }
    out
}

pub(crate) fn mat2_mul_vec2(matrix: &[f32; 4], value: [f32; 2]) -> [f32; 2] {
    [
        matrix[0] * value[0] + matrix[2] * value[1],
        matrix[1] * value[0] + matrix[3] * value[1],
    ]
}

pub(crate) fn mat3_mul_vec3(matrix: &[f32; 9], value: [f32; 3]) -> [f32; 3] {
    [
        matrix[0] * value[0] + matrix[3] * value[1] + matrix[6] * value[2],
        matrix[1] * value[0] + matrix[4] * value[1] + matrix[7] * value[2],
        matrix[2] * value[0] + matrix[5] * value[1] + matrix[8] * value[2],
    ]
}

pub(crate) fn matrix_mul_vector(ty: Type, matrix: Value, vector: Value) -> Value {
    match (ty, matrix, vector) {
        (Type::Mat2, Value::Mat2(m), Value::Vec2(v)) => Value::Vec2(mat2_mul_vec2(&m, v)),
        (Type::Mat3, Value::Mat3(m), Value::Vec3(v)) => Value::Vec3(mat3_mul_vec3(&m, v)),
        (Type::Mat4, Value::Mat4(m), Value::Vec4(v)) => Value::Vec4(mat4_mul_vec4(&m, v)),
        _ => ty.default_value(),
    }
}

/// Column-major matrix product. Each output column is the product of the
/// left matrix with the corresponding right column, in source order.
fn matrix_mul_matrix(ty: Type, a: Value, b: Value) -> Value {
    match ty {
        Type::Mat2 => {
            let (Value::Mat2(a), Value::Mat2(b)) = (a, b) else {
                return ty.default_value();
            };
            let mut out = [0.0; 4];
            for column in 0..2 {
                let vector = [b[column * 2], b[column * 2 + 1]];
                let product = mat2_mul_vec2(&a, vector);
                out[column * 2] = product[0];
                out[column * 2 + 1] = product[1];
            }
            Value::Mat2(out)
        }
        Type::Mat3 => {
            let (Value::Mat3(a), Value::Mat3(b)) = (a, b) else {
                return ty.default_value();
            };
            let mut out = [0.0; 9];
            for column in 0..3 {
                let start = column * 3;
                let vector = [b[start], b[start + 1], b[start + 2]];
                let product = mat3_mul_vec3(&a, vector);
                out[start] = product[0];
                out[start + 1] = product[1];
                out[start + 2] = product[2];
            }
            Value::Mat3(out)
        }
        Type::Mat4 => {
            let (Value::Mat4(a), Value::Mat4(b)) = (a, b) else {
                return ty.default_value();
            };
            let mut out = [0.0; 16];
            for column in 0..4 {
                let start = column * 4;
                let vector = [b[start], b[start + 1], b[start + 2], b[start + 3]];
                let product = mat4_mul_vec4(&a, vector);
                out[start] = product[0];
                out[start + 1] = product[1];
                out[start + 2] = product[2];
                out[start + 3] = product[3];
            }
            Value::Mat4(out)
        }
        _ => ty.default_value(),
    }
}

/// Apply a constructor to already evaluated arguments. The compiler has
/// validated the argument types and component counts.
pub(crate) fn construct_value(ty: Type, arguments: &[Value]) -> Option<Value> {
    let scalar = arguments.first().copied();
    match ty {
        Type::Float => Some(Value::Float(match scalar? {
            Value::Float(v) => v,
            Value::Int(v) => v as f32,
            Value::Bool(v) => f32::from(v as u8),
            _ => return None,
        })),
        Type::Int => Some(Value::Int(match scalar? {
            Value::Float(v) => v as i32,
            Value::Int(v) => v,
            Value::Bool(v) => v as i32,
            _ => return None,
        })),
        Type::Bool => Some(Value::Bool(match scalar? {
            Value::Float(v) => v != 0.0,
            Value::Int(v) => v != 0,
            Value::Bool(v) => v,
            _ => return None,
        })),
        Type::Vec2 | Type::Vec3 | Type::Vec4 => {
            let wanted = ty.components();
            if arguments.len() == 1 {
                if let Value::Float(value) = arguments[0] {
                    return Some(Value::from_components(ty, [value; 4]));
                }
            }
            let mut components = [0.0f32; 4];
            let mut written = 0usize;
            for argument in arguments {
                if written >= wanted {
                    break;
                }
                match argument {
                    Value::Float(v) => {
                        components[written] = *v;
                        written += 1;
                    }
                    Value::Vec2(v) => {
                        for value in v {
                            if written < wanted {
                                components[written] = *value;
                                written += 1;
                            }
                        }
                    }
                    Value::Vec3(v) => {
                        for value in v {
                            if written < wanted {
                                components[written] = *value;
                                written += 1;
                            }
                        }
                    }
                    Value::Vec4(v) => {
                        for value in v {
                            if written < wanted {
                                components[written] = *value;
                                written += 1;
                            }
                        }
                    }
                    _ => return None,
                }
            }
            if written == wanted {
                Some(Value::from_components(ty, components))
            } else {
                None
            }
        }
        Type::Ivec2 | Type::Ivec3 | Type::Ivec4 => {
            let wanted = ty.components();
            if arguments.len() == 1 {
                match arguments[0] {
                    Value::Int(value) => {
                        return Some(Value::from_components(ty, [value as f32; 4]));
                    }
                    Value::Float(value) => {
                        return Some(Value::from_components(ty, [value; 4]));
                    }
                    Value::Bool(value) => {
                        return Some(Value::from_components(ty, [f32::from(value as u8); 4]));
                    }
                    _ => {}
                }
            }
            let mut components = [0i32; 4];
            let mut written = 0usize;
            for argument in arguments {
                if written >= wanted {
                    break;
                }
                match argument {
                    Value::Int(v) => {
                        components[written] = *v;
                        written += 1;
                    }
                    Value::Float(v) => {
                        components[written] = *v as i32;
                        written += 1;
                    }
                    Value::Bool(v) => {
                        components[written] = *v as i32;
                        written += 1;
                    }
                    Value::Ivec2(v) => {
                        for value in v {
                            if written < wanted {
                                components[written] = *value;
                                written += 1;
                            }
                        }
                    }
                    Value::Ivec3(v) => {
                        for value in v {
                            if written < wanted {
                                components[written] = *value;
                                written += 1;
                            }
                        }
                    }
                    Value::Ivec4(v) => {
                        for value in v {
                            if written < wanted {
                                components[written] = *value;
                                written += 1;
                            }
                        }
                    }
                    _ => return None,
                }
            }
            if written == wanted {
                Some(match ty {
                    Type::Ivec2 => Value::Ivec2([components[0], components[1]]),
                    Type::Ivec3 => Value::Ivec3([components[0], components[1], components[2]]),
                    _ => Value::Ivec4(components),
                })
            } else {
                None
            }
        }
        Type::Bvec2 | Type::Bvec3 | Type::Bvec4 => {
            let wanted = ty.components();
            let mut components = [false; 4];
            let mut written = 0usize;
            if arguments.len() == 1 {
                match arguments[0] {
                    Value::Bool(value) => {
                        return Some(match ty {
                            Type::Bvec2 => Value::Bvec2([value; 2]),
                            Type::Bvec3 => Value::Bvec3([value; 3]),
                            _ => Value::Bvec4([value; 4]),
                        });
                    }
                    Value::Int(value) => {
                        return Some(Value::from_components(
                            ty,
                            [if value != 0 { 1.0 } else { 0.0 }; 4],
                        ));
                    }
                    Value::Float(value) => {
                        return Some(Value::from_components(ty, [value; 4]));
                    }
                    _ => {}
                }
            }
            for argument in arguments {
                if written >= wanted {
                    break;
                }
                match argument {
                    Value::Bool(v) => {
                        components[written] = *v;
                        written += 1;
                    }
                    Value::Int(v) => {
                        components[written] = *v != 0;
                        written += 1;
                    }
                    Value::Float(v) => {
                        components[written] = *v != 0.0;
                        written += 1;
                    }
                    Value::Bvec2(v) => {
                        for value in v {
                            if written < wanted {
                                components[written] = *value;
                                written += 1;
                            }
                        }
                    }
                    Value::Bvec3(v) => {
                        for value in v {
                            if written < wanted {
                                components[written] = *value;
                                written += 1;
                            }
                        }
                    }
                    Value::Bvec4(v) => {
                        for value in v {
                            if written < wanted {
                                components[written] = *value;
                                written += 1;
                            }
                        }
                    }
                    _ => return None,
                }
            }
            if written == wanted {
                Some(match ty {
                    Type::Bvec2 => Value::Bvec2([components[0], components[1]]),
                    Type::Bvec3 => Value::Bvec3([components[0], components[1], components[2]]),
                    _ => Value::Bvec4(components),
                })
            } else {
                None
            }
        }
        Type::Mat2 | Type::Mat3 | Type::Mat4 => {
            let wanted = ty.components();
            let mut matrix = [0.0f32; 16];
            if arguments.len() == 1 {
                match arguments[0] {
                    Value::Mat2(value) if ty == Type::Mat2 => return Some(Value::Mat2(value)),
                    Value::Mat3(value) if ty == Type::Mat3 => return Some(Value::Mat3(value)),
                    Value::Mat4(value) if ty == Type::Mat4 => return Some(Value::Mat4(value)),
                    Value::Float(v) => {
                        return Some(diagonal_matrix(ty, v));
                    }
                    Value::Int(v) => {
                        return Some(diagonal_matrix(ty, v as f32));
                    }
                    Value::Bool(v) => {
                        return Some(diagonal_matrix(ty, f32::from(v as u8)));
                    }
                    _ => {}
                }
            }
            let mut written = 0usize;
            for argument in arguments {
                match argument {
                    Value::Float(v) => {
                        if written >= wanted {
                            return None;
                        }
                        matrix[written] = *v;
                        written += 1;
                    }
                    Value::Vec2(v) => {
                        for value in v {
                            if written >= wanted {
                                return None;
                            }
                            matrix[written] = *value;
                            written += 1;
                        }
                    }
                    Value::Vec3(v) => {
                        for value in v {
                            if written >= wanted {
                                return None;
                            }
                            matrix[written] = *value;
                            written += 1;
                        }
                    }
                    Value::Vec4(v) => {
                        for value in v {
                            if written >= wanted {
                                return None;
                            }
                            matrix[written] = *value;
                            written += 1;
                        }
                    }
                    Value::Mat2(v) if ty == Type::Mat2 => {
                        for value in v {
                            matrix[written] = *value;
                            written += 1;
                        }
                    }
                    Value::Mat3(v) if ty == Type::Mat3 => {
                        for value in v {
                            matrix[written] = *value;
                            written += 1;
                        }
                    }
                    Value::Mat4(v) if ty == Type::Mat4 => {
                        for value in v {
                            matrix[written] = *value;
                            written += 1;
                        }
                    }
                    _ => return None,
                }
            }
            if written != wanted {
                return None;
            }
            Some(match ty {
                Type::Mat2 => Value::Mat2([matrix[0], matrix[1], matrix[2], matrix[3]]),
                Type::Mat3 => Value::Mat3([
                    matrix[0], matrix[1], matrix[2], matrix[3], matrix[4], matrix[5], matrix[6],
                    matrix[7], matrix[8],
                ]),
                _ => Value::Mat4(matrix),
            })
        }
        Type::Sampler2D => None,
    }
}

fn diagonal_matrix(ty: Type, value: f32) -> Value {
    match ty {
        Type::Mat2 => Value::Mat2([value, 0.0, 0.0, value]),
        Type::Mat3 => Value::Mat3([value, 0.0, 0.0, 0.0, value, 0.0, 0.0, 0.0, value]),
        Type::Mat4 => {
            let mut matrix = [0.0; 16];
            matrix[0] = value;
            matrix[5] = value;
            matrix[10] = value;
            matrix[15] = value;
            Value::Mat4(matrix)
        }
        _ => ty.default_value(),
    }
}

pub(crate) fn compare_scalar(op: BinOp, a: Value, b: Value) -> Option<bool> {
    match (a, b) {
        (Value::Float(a), Value::Float(b)) => Some(match op {
            BinOp::Lt => a < b,
            BinOp::Le => a <= b,
            BinOp::Gt => a > b,
            BinOp::Ge => a >= b,
            BinOp::Eq => a == b,
            BinOp::Ne => a != b,
            _ => return None,
        }),
        (Value::Int(a), Value::Int(b)) => Some(match op {
            BinOp::Lt => a < b,
            BinOp::Le => a <= b,
            BinOp::Gt => a > b,
            BinOp::Ge => a >= b,
            BinOp::Eq => a == b,
            BinOp::Ne => a != b,
            _ => return None,
        }),
        (Value::Bool(a), Value::Bool(b)) => match op {
            BinOp::Eq => Some(a == b),
            BinOp::Ne => Some(a != b),
            _ => None,
        },
        _ => None,
    }
}

/// Whole-value equality for vectors and matrices. GLSL `==` on aggregates
/// yields a scalar `bool`; component-wise comparison is a separate built-in.
fn aggregate_eq(a: Value, b: Value) -> Option<bool> {
    if a.ty() != b.ty() {
        return None;
    }
    Some(match (a, b) {
        (Value::Vec2(a), Value::Vec2(b)) => a == b,
        (Value::Vec3(a), Value::Vec3(b)) => a == b,
        (Value::Vec4(a), Value::Vec4(b)) => a == b,
        (Value::Ivec2(a), Value::Ivec2(b)) => a == b,
        (Value::Ivec3(a), Value::Ivec3(b)) => a == b,
        (Value::Ivec4(a), Value::Ivec4(b)) => a == b,
        (Value::Bvec2(a), Value::Bvec2(b)) => a == b,
        (Value::Bvec3(a), Value::Bvec3(b)) => a == b,
        (Value::Bvec4(a), Value::Bvec4(b)) => a == b,
        (Value::Mat2(a), Value::Mat2(b)) => a == b,
        (Value::Mat3(a), Value::Mat3(b)) => a == b,
        (Value::Mat4(a), Value::Mat4(b)) => a == b,
        _ => return None,
    })
}

/// Apply a binary operator to two already type-checked values.
pub(crate) fn eval_binary(op: BinOp, a: Value, b: Value) -> Value {
    if op.is_comparison() {
        if let Some(result) = compare_scalar(op, a, b) {
            return Value::Bool(result);
        }
        if matches!(op, BinOp::Eq | BinOp::Ne) {
            if let Some(equal) = aggregate_eq(a, b) {
                return Value::Bool(if op == BinOp::Eq { equal } else { !equal });
            }
        }
        return Value::Bool(false);
    }
    let ty = a.ty();
    debug_assert_eq!(ty, b.ty());
    match (a, b) {
        (Value::Float(a), Value::Float(b)) => Value::Float(float_pair(op, a, b)),
        (Value::Int(a), Value::Int(b)) => Value::Int(int_pair(op, a, b)),
        (Value::Vec2(a), Value::Vec2(b)) => {
            Value::Vec2([float_pair(op, a[0], b[0]), float_pair(op, a[1], b[1])])
        }
        (Value::Vec3(a), Value::Vec3(b)) => Value::Vec3([
            float_pair(op, a[0], b[0]),
            float_pair(op, a[1], b[1]),
            float_pair(op, a[2], b[2]),
        ]),
        (Value::Vec4(a), Value::Vec4(b)) => Value::Vec4([
            float_pair(op, a[0], b[0]),
            float_pair(op, a[1], b[1]),
            float_pair(op, a[2], b[2]),
            float_pair(op, a[3], b[3]),
        ]),
        (Value::Ivec2(a), Value::Ivec2(b)) => {
            Value::Ivec2([int_pair(op, a[0], b[0]), int_pair(op, a[1], b[1])])
        }
        (Value::Ivec3(a), Value::Ivec3(b)) => Value::Ivec3([
            int_pair(op, a[0], b[0]),
            int_pair(op, a[1], b[1]),
            int_pair(op, a[2], b[2]),
        ]),
        (Value::Ivec4(a), Value::Ivec4(b)) => Value::Ivec4([
            int_pair(op, a[0], b[0]),
            int_pair(op, a[1], b[1]),
            int_pair(op, a[2], b[2]),
            int_pair(op, a[3], b[3]),
        ]),
        (Value::Mat2(a), Value::Mat2(b)) if op == BinOp::Mul => {
            matrix_mul_matrix(Type::Mat2, Value::Mat2(a), Value::Mat2(b))
        }
        (Value::Mat3(a), Value::Mat3(b)) if op == BinOp::Mul => {
            matrix_mul_matrix(Type::Mat3, Value::Mat3(a), Value::Mat3(b))
        }
        (Value::Mat4(a), Value::Mat4(b)) if op == BinOp::Mul => {
            matrix_mul_matrix(Type::Mat4, Value::Mat4(a), Value::Mat4(b))
        }
        (Value::Mat2(a), Value::Mat2(b)) => Value::Mat2([
            float_pair(op, a[0], b[0]),
            float_pair(op, a[1], b[1]),
            float_pair(op, a[2], b[2]),
            float_pair(op, a[3], b[3]),
        ]),
        (Value::Mat3(a), Value::Mat3(b)) => Value::Mat3([
            float_pair(op, a[0], b[0]),
            float_pair(op, a[1], b[1]),
            float_pair(op, a[2], b[2]),
            float_pair(op, a[3], b[3]),
            float_pair(op, a[4], b[4]),
            float_pair(op, a[5], b[5]),
            float_pair(op, a[6], b[6]),
            float_pair(op, a[7], b[7]),
            float_pair(op, a[8], b[8]),
        ]),
        (Value::Mat4(a), Value::Mat4(b)) => Value::Mat4([
            float_pair(op, a[0], b[0]),
            float_pair(op, a[1], b[1]),
            float_pair(op, a[2], b[2]),
            float_pair(op, a[3], b[3]),
            float_pair(op, a[4], b[4]),
            float_pair(op, a[5], b[5]),
            float_pair(op, a[6], b[6]),
            float_pair(op, a[7], b[7]),
            float_pair(op, a[8], b[8]),
            float_pair(op, a[9], b[9]),
            float_pair(op, a[10], b[10]),
            float_pair(op, a[11], b[11]),
            float_pair(op, a[12], b[12]),
            float_pair(op, a[13], b[13]),
            float_pair(op, a[14], b[14]),
            float_pair(op, a[15], b[15]),
        ]),
        (Value::Mat2(a), Value::Float(b)) => {
            let mut m = a;
            for value in &mut m {
                *value = float_pair(op, *value, b);
            }
            Value::Mat2(m)
        }
        (Value::Mat3(a), Value::Float(b)) => {
            let mut m = a;
            for value in &mut m {
                *value = float_pair(op, *value, b);
            }
            Value::Mat3(m)
        }
        (Value::Mat4(a), Value::Float(b)) => {
            let mut m = a;
            for value in &mut m {
                *value = float_pair(op, *value, b);
            }
            Value::Mat4(m)
        }
        (Value::Float(a), Value::Mat2(b)) if op == BinOp::Mul => {
            let mut m = b;
            for value in &mut m {
                *value = float_pair(op, a, *value);
            }
            Value::Mat2(m)
        }
        (Value::Float(a), Value::Mat3(b)) if op == BinOp::Mul => {
            let mut m = b;
            for value in &mut m {
                *value = float_pair(op, a, *value);
            }
            Value::Mat3(m)
        }
        (Value::Float(a), Value::Mat4(b)) if op == BinOp::Mul => {
            let mut m = b;
            for value in &mut m {
                *value = float_pair(op, a, *value);
            }
            Value::Mat4(m)
        }
        _ => ty.default_value(),
    }
}

pub(crate) fn eval_unary(op: UnOp, value: Value) -> Value {
    match (op, value) {
        (UnOp::Neg, Value::Float(v)) => Value::Float(-v),
        (UnOp::Neg, Value::Int(v)) => Value::Int(v.wrapping_neg()),
        (UnOp::Neg, Value::Vec2(v)) => Value::Vec2([-v[0], -v[1]]),
        (UnOp::Neg, Value::Vec3(v)) => Value::Vec3([-v[0], -v[1], -v[2]]),
        (UnOp::Neg, Value::Vec4(v)) => Value::Vec4([-v[0], -v[1], -v[2], -v[3]]),
        (UnOp::Neg, Value::Ivec2(v)) => Value::Ivec2([v[0].wrapping_neg(), v[1].wrapping_neg()]),
        (UnOp::Neg, Value::Ivec3(v)) => Value::Ivec3([
            v[0].wrapping_neg(),
            v[1].wrapping_neg(),
            v[2].wrapping_neg(),
        ]),
        (UnOp::Neg, Value::Ivec4(v)) => Value::Ivec4([
            v[0].wrapping_neg(),
            v[1].wrapping_neg(),
            v[2].wrapping_neg(),
            v[3].wrapping_neg(),
        ]),
        (UnOp::Neg, Value::Mat2(mut m)) => {
            for value in m.iter_mut() {
                *value = -*value;
            }
            Value::Mat2(m)
        }
        (UnOp::Neg, Value::Mat3(mut m)) => {
            for value in m.iter_mut() {
                *value = -*value;
            }
            Value::Mat3(m)
        }
        (UnOp::Neg, Value::Mat4(mut m)) => {
            for value in m.iter_mut() {
                *value = -*value;
            }
            Value::Mat4(m)
        }
        (UnOp::Not, Value::Bool(v)) => Value::Bool(!v),
        _ => value,
    }
}

/// Common built-in math functions supported by the subset. They are named
/// here so the parser, compiler and interpreter share one list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BuiltinFn {
    Abs,
    Floor,
    Ceil,
    Fract,
    Min,
    Max,
    Clamp,
    Mix,
    Step,
    SmoothStep,
    Dot,
    Length,
    Normalize,
    Sqrt,
    Pow,
}

impl BuiltinFn {
    pub(crate) fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "abs" => BuiltinFn::Abs,
            "floor" => BuiltinFn::Floor,
            "ceil" => BuiltinFn::Ceil,
            "fract" => BuiltinFn::Fract,
            "min" => BuiltinFn::Min,
            "max" => BuiltinFn::Max,
            "clamp" => BuiltinFn::Clamp,
            "mix" => BuiltinFn::Mix,
            "step" => BuiltinFn::Step,
            "smoothstep" => BuiltinFn::SmoothStep,
            "dot" => BuiltinFn::Dot,
            "length" => BuiltinFn::Length,
            "normalize" => BuiltinFn::Normalize,
            "sqrt" => BuiltinFn::Sqrt,
            "pow" => BuiltinFn::Pow,
            _ => return None,
        })
    }
}

fn map_float(value: Value, mut f: impl FnMut(f32) -> f32) -> Value {
    match value {
        Value::Float(v) => Value::Float(f(v)),
        Value::Vec2(v) => Value::Vec2([f(v[0]), f(v[1])]),
        Value::Vec3(v) => Value::Vec3([f(v[0]), f(v[1]), f(v[2])]),
        Value::Vec4(v) => Value::Vec4([f(v[0]), f(v[1]), f(v[2]), f(v[3])]),
        other => other,
    }
}

pub(crate) fn floor_f32(value: f32) -> f32 {
    let truncated = value as i32 as f32;
    if value < 0.0 && truncated != value {
        truncated - 1.0
    } else {
        truncated
    }
}

pub(crate) fn ceil_f32(value: f32) -> f32 {
    let truncated = value as i32 as f32;
    if value > 0.0 && truncated != value {
        truncated + 1.0
    } else {
        truncated
    }
}

/// Newton iteration for `sqrt` without `std`. Non-finite and negative inputs
/// follow IEEE: negative becomes NaN, positive infinity stays infinity.
pub(crate) fn sqrt_f32(value: f32) -> f32 {
    if value < 0.0 {
        return f32::NAN;
    }
    if value == 0.0 || !value.is_finite() {
        return value;
    }
    let mut guess = if value > 1.0 { value } else { 1.0 };
    for _ in 0..24 {
        guess = 0.5 * (guess + value / guess);
    }
    guess
}

fn builtin_binary(op: BuiltinFn, a: Value, b: Value) -> Value {
    match op {
        BuiltinFn::Min => match (a, b) {
            (Value::Float(a), Value::Float(b)) => Value::Float(a.min(b)),
            (Value::Vec2(a), Value::Vec2(b)) => Value::Vec2([a[0].min(b[0]), a[1].min(b[1])]),
            (Value::Vec3(a), Value::Vec3(b)) => {
                Value::Vec3([a[0].min(b[0]), a[1].min(b[1]), a[2].min(b[2])])
            }
            (Value::Vec4(a), Value::Vec4(b)) => Value::Vec4([
                a[0].min(b[0]),
                a[1].min(b[1]),
                a[2].min(b[2]),
                a[3].min(b[3]),
            ]),
            _ => a,
        },
        BuiltinFn::Max => match (a, b) {
            (Value::Float(a), Value::Float(b)) => Value::Float(a.max(b)),
            (Value::Vec2(a), Value::Vec2(b)) => Value::Vec2([a[0].max(b[0]), a[1].max(b[1])]),
            (Value::Vec3(a), Value::Vec3(b)) => {
                Value::Vec3([a[0].max(b[0]), a[1].max(b[1]), a[2].max(b[2])])
            }
            (Value::Vec4(a), Value::Vec4(b)) => Value::Vec4([
                a[0].max(b[0]),
                a[1].max(b[1]),
                a[2].max(b[2]),
                a[3].max(b[3]),
            ]),
            _ => a,
        },
        BuiltinFn::Step => match (a, b) {
            (Value::Float(edge), Value::Float(x)) => Value::Float(if x < edge { 0.0 } else { 1.0 }),
            (Value::Float(edge), Value::Vec2(x)) => Value::Vec2([
                if x[0] < edge { 0.0 } else { 1.0 },
                if x[1] < edge { 0.0 } else { 1.0 },
            ]),
            (Value::Float(edge), Value::Vec3(x)) => Value::Vec3([
                if x[0] < edge { 0.0 } else { 1.0 },
                if x[1] < edge { 0.0 } else { 1.0 },
                if x[2] < edge { 0.0 } else { 1.0 },
            ]),
            (Value::Float(edge), Value::Vec4(x)) => Value::Vec4([
                if x[0] < edge { 0.0 } else { 1.0 },
                if x[1] < edge { 0.0 } else { 1.0 },
                if x[2] < edge { 0.0 } else { 1.0 },
                if x[3] < edge { 0.0 } else { 1.0 },
            ]),
            _ => a,
        },
        BuiltinFn::Pow => match (a, b) {
            (Value::Float(a), Value::Float(b)) => Value::Float(pow_f32(a, b)),
            _ => a,
        },
        _ => a,
    }
}

pub(crate) fn eval_builtin(op: BuiltinFn, arguments: &[Value]) -> Value {
    match op {
        BuiltinFn::Abs => map_float(arguments[0], |v| v.abs()),
        BuiltinFn::Floor => map_float(arguments[0], floor_f32),
        BuiltinFn::Ceil => map_float(arguments[0], ceil_f32),
        BuiltinFn::Fract => map_float(arguments[0], |v| v - floor_f32(v)),
        BuiltinFn::Sqrt => map_float(arguments[0], sqrt_f32),
        BuiltinFn::Min | BuiltinFn::Max | BuiltinFn::Step | BuiltinFn::Pow => {
            builtin_binary(op, arguments[0], arguments[1])
        }
        BuiltinFn::Clamp => {
            let lower = &arguments[1];
            let upper = &arguments[2];
            builtin_binary(
                BuiltinFn::Max,
                builtin_binary(BuiltinFn::Min, arguments[0], *upper),
                *lower,
            )
        }
        BuiltinFn::Mix => {
            let (a, b, t) = (arguments[0], arguments[1], arguments[2]);
            match (a, b, t) {
                (Value::Float(a), Value::Float(b), Value::Float(t)) => {
                    Value::Float(a + (b - a) * t)
                }
                (Value::Vec2(a), Value::Vec2(b), Value::Float(t)) => {
                    Value::Vec2([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t])
                }
                (Value::Vec3(a), Value::Vec3(b), Value::Float(t)) => Value::Vec3([
                    a[0] + (b[0] - a[0]) * t,
                    a[1] + (b[1] - a[1]) * t,
                    a[2] + (b[2] - a[2]) * t,
                ]),
                (Value::Vec4(a), Value::Vec4(b), Value::Float(t)) => Value::Vec4([
                    a[0] + (b[0] - a[0]) * t,
                    a[1] + (b[1] - a[1]) * t,
                    a[2] + (b[2] - a[2]) * t,
                    a[3] + (b[3] - a[3]) * t,
                ]),
                _ => a,
            }
        }
        BuiltinFn::SmoothStep => {
            let edge0 = arguments[0].components()[0];
            let edge1 = arguments[1].components()[0];
            let x = arguments[2];
            map_float(x, |v| {
                let t = ((v - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
                t * t * (3.0 - 2.0 * t)
            })
        }
        BuiltinFn::Dot => match (arguments[0], arguments[1]) {
            (Value::Vec2(a), Value::Vec2(b)) => Value::Float(a[0] * b[0] + a[1] * b[1]),
            (Value::Vec3(a), Value::Vec3(b)) => {
                Value::Float(a[0] * b[0] + a[1] * b[1] + a[2] * b[2])
            }
            (Value::Vec4(a), Value::Vec4(b)) => {
                Value::Float(a[0] * b[0] + a[1] * b[1] + a[2] * b[2] + a[3] * b[3])
            }
            _ => Value::Float(0.0),
        },
        BuiltinFn::Length => {
            let dot = eval_builtin(BuiltinFn::Dot, &[arguments[0], arguments[0]]);
            Value::Float(sqrt_f32(dot.components()[0]))
        }
        BuiltinFn::Normalize => {
            let length = eval_builtin(BuiltinFn::Length, &[arguments[0]]);
            let l = length.components()[0];
            if l == 0.0 {
                arguments[0]
            } else {
                let inverse = 1.0 / l;
                map_float(arguments[0], |v| v * inverse)
            }
        }
    }
}

/// Deterministic `pow` for non-negative bases. The subset does not depend on
/// a platform libm; integer exponents are exact repeated multiplication and a
/// fractional exponent uses exp(log(x) * y) approximated by a fixed series.
pub(crate) fn pow_f32(base: f32, exponent: f32) -> f32 {
    if exponent == 0.0 {
        return 1.0;
    }
    if base == 0.0 {
        return if exponent > 0.0 { 0.0 } else { f32::INFINITY };
    }
    if base < 0.0 {
        return f32::NAN;
    }
    let integer = exponent as i32;
    if integer as f32 == exponent && integer.abs() <= 32 {
        let mut result = 1.0f32;
        let mut remaining = integer.abs();
        let mut factor = base;
        while remaining > 0 {
            if remaining & 1 == 1 {
                result *= factor;
            }
            factor *= factor;
            remaining >>= 1;
        }
        return if integer < 0 { 1.0 / result } else { result };
    }
    // Fixed natural-log series around 1 and exp series; adequate for the
    // small deterministic workloads and identical on every host.
    let mut scaled = base;
    let mut shift = 0;
    while scaled > 2.0 {
        scaled *= 0.5;
        shift += 1;
    }
    while scaled < 0.5 {
        scaled *= 2.0;
        shift -= 1;
    }
    let z = scaled - 1.0;
    let mut log = 0.0f32;
    let mut term = z;
    let mut n = 1.0f32;
    for _ in 0..20 {
        log += term / n;
        n += 1.0;
        term *= z;
        if term.abs() < 1e-7 {
            break;
        }
    }
    log += shift as f32 * core::f32::consts::LN_2;
    let y = log * exponent;
    let mut result = 1.0f32;
    let mut term = 1.0f32;
    for n in 1..=20 {
        term *= y / n as f32;
        result += term;
    }
    result
}

/// Sample a texture at `(u, v)` for the given layer. The pipeline owns the
/// texture binding; the interpreter only needs the sampler name for checking.
pub(crate) fn sample_texture(
    texture: &crate::object::Texture,
    coord: [f32; 2],
    layer: u32,
    lod: f32,
    counters: &mut Counters,
) -> Result<[f32; 4], Error> {
    crate::texture::sample(texture, coord[0], coord[1], layer, lod, counters)
}

//! The small typed IR and its deterministic interpreter.
//!
//! The IR is intentionally explicit: no hidden promotion, no implicit
//! conversions, no per-draw state. The fragment interpreter samples texture
//! unit 0 and increments the ordinary texture-sample counter. Arrays and
//! structs are flattened into local slots by the compiler, so every local is a
//! scalar, vector or matrix value.

use alloc::boxed::Box;
use alloc::string::String;
use alloc::vec::Vec;

use super::ast::GlobalDecl;
use super::types::{
    construct_value, eval_binary, eval_builtin, eval_unary, matrix_mul_vector, sample_texture,
    BinOp, BuiltinFn, Swizzle, Type, UnOp, Value,
};
use crate::object::Texture;
use crate::{Counters, Error};

/// Hard iteration cap for a single loop. GLSL does not define one, but the
/// interpreter must stay deterministic and terminate on malformed input.
pub(crate) const MAX_LOOP_ITERATIONS: u32 = 1_000_000;

#[derive(Debug, Clone)]
pub(crate) enum IrExpr {
    Const(Value),
    Attribute(u8, Type),
    Varying(u8, Type),
    Uniform(u16),
    Local(u16),
    /// Dynamic local slot: `base + index * stride`, clamped to `len` slots.
    LocalIndex {
        base: u16,
        stride: u16,
        len: u32,
        index: Box<IrExpr>,
    },
    FragCoord,
    Sample {
        sampler: u16,
        coord: Box<IrExpr>,
    },
    Unary(UnOp, Box<IrExpr>),
    Binary(BinOp, Box<IrExpr>, Box<IrExpr>),
    Logical {
        and: bool,
        left: Box<IrExpr>,
        right: Box<IrExpr>,
    },
    MatrixMul {
        ty: Type,
        matrix: Box<IrExpr>,
        vector: Box<IrExpr>,
    },
    Swizzle(Box<IrExpr>, Swizzle),
    Construct(Type, Vec<IrExpr>),
    Builtin(BuiltinFn, Vec<IrExpr>),
    Call {
        function: u16,
        arguments: Vec<IrExpr>,
    },
}

#[derive(Debug, Clone)]
pub(crate) struct IrCase {
    pub(crate) label: i32,
    pub(crate) body: Vec<IrStmt>,
}

#[derive(Debug, Clone)]
pub(crate) enum IrStmt {
    StoreLocal(u16, IrExpr),
    StoreLocalIndex {
        base: u16,
        stride: u16,
        len: u32,
        index: IrExpr,
        value: IrExpr,
    },
    StorePosition(IrExpr),
    StoreVarying(u8, IrExpr),
    StoreOutput(u8, IrExpr),
    If(IrExpr, Vec<IrStmt>, Vec<IrStmt>),
    While {
        condition: IrExpr,
        body: Vec<IrStmt>,
        step: Vec<IrStmt>,
    },
    Switch {
        selector: IrExpr,
        cases: Vec<IrCase>,
        default: Option<Vec<IrStmt>>,
    },
    Break,
    Continue,
    Discard,
    Return(Option<IrExpr>),
}

#[derive(Debug, Clone)]
pub(crate) struct IrFunction {
    /// Absolute local slots holding the parameters, in declaration order.
    pub(crate) params: Vec<u16>,
    /// Inclusive start / exclusive end of this function's local slots. The
    /// range is reset to typed zero values on every call.
    pub(crate) local_start: u16,
    pub(crate) local_end: u16,
    pub(crate) return_ty: Option<Type>,
    pub(crate) body: Vec<IrStmt>,
}

/// One compiled stage, with stage-local uniform and varying indices. Linking
/// rewrites those indices to the program-wide tables.
#[derive(Debug, Clone)]
pub(crate) struct StageIr {
    pub(crate) uniforms: Vec<GlobalDecl>,
    pub(crate) inputs: Vec<GlobalDecl>,
    pub(crate) outputs: Vec<GlobalDecl>,
    pub(crate) local_types: Vec<Type>,
    pub(crate) body: Vec<IrStmt>,
    pub(crate) functions: Vec<IrFunction>,
    pub(crate) has_sampler: bool,
}

#[derive(Debug, Clone)]
pub(crate) struct UniformDef {
    pub(crate) name: String,
    pub(crate) ty: Type,
    pub(crate) value: Value,
}

/// Linked program: two executable stages plus the unified uniform table.
#[derive(Debug, Clone)]
pub(crate) struct ShaderProgram {
    pub(crate) vertex: ExecutableStage,
    pub(crate) fragment: ExecutableStage,
    pub(crate) uniforms: Vec<UniformDef>,
    pub(crate) has_sampler: bool,
    pub(crate) vertex_source: String,
    pub(crate) fragment_source: String,
}

#[derive(Debug, Clone)]
pub(crate) struct ExecutableStage {
    pub(crate) local_types: Vec<Type>,
    pub(crate) body: Vec<IrStmt>,
    pub(crate) functions: Vec<IrFunction>,
    /// Number of declared fragment colour outputs (zero for vertex stages).
    pub(crate) output_count: u8,
}

pub(crate) struct VertexResult {
    pub(crate) position: [f32; 4],
    pub(crate) varyings: [[f32; 4]; 2],
}

/// Fragment result. `values[i]` is the value written to colour output `i`.
pub(crate) struct FragmentResult {
    pub(crate) values: [[f32; 4]; 4],
    pub(crate) count: u8,
}

impl ShaderProgram {
    pub(crate) fn uniform_index(&self, name: &str) -> Option<usize> {
        self.uniforms
            .iter()
            .position(|uniform| uniform.name == name)
    }

    pub(crate) fn set_uniform(&mut self, name: &str, value: Value) -> bool {
        let Some(index) = self.uniform_index(name) else {
            return false;
        };
        if self.uniforms[index].ty != value.ty() {
            return false;
        }
        self.uniforms[index].value = value;
        true
    }
}

impl ExecutableStage {
    pub(crate) fn run_vertex(
        &self,
        uniforms: &[UniformDef],
        attributes: &[[f32; 4]; 4],
    ) -> Result<VertexResult, Error> {
        let mut execution = Execution::new(
            uniforms,
            attributes,
            &[[0.0; 4]; 2],
            &self.local_types,
            &self.functions,
        );
        execution.run(&self.body)?;
        Ok(VertexResult {
            position: execution.position,
            varyings: execution.varyings,
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn run_fragment(
        &self,
        uniforms: &[UniformDef],
        varyings: &[[f32; 4]; 2],
        frag_coord: [f32; 4],
        layer: u32,
        lod: f32,
        texture: Option<&Texture>,
        counters: &mut Counters,
    ) -> Result<Option<FragmentResult>, Error> {
        let mut execution = Execution::new(
            uniforms,
            &[[0.0; 4]; 4],
            varyings,
            &self.local_types,
            &self.functions,
        );
        execution.frag_coord = frag_coord;
        execution.texture = texture;
        execution.layer = layer;
        execution.lod = lod;
        execution.counters = Some(counters);
        execution.run(&self.body)?;
        if execution.discarded {
            Ok(None)
        } else {
            Ok(Some(FragmentResult {
                values: execution.outputs,
                count: self.output_count,
            }))
        }
    }
}

struct Execution<'a> {
    locals: Vec<Value>,
    position: [f32; 4],
    varyings: [[f32; 4]; 2],
    outputs: [[f32; 4]; 4],
    frag_coord: [f32; 4],
    attributes: &'a [[f32; 4]; 4],
    inputs: &'a [[f32; 4]; 2],
    uniforms: &'a [UniformDef],
    functions: &'a [IrFunction],
    local_types: &'a [Type],
    texture: Option<&'a Texture>,
    layer: u32,
    lod: f32,
    counters: Option<&'a mut Counters>,
    discarded: bool,
    returned: bool,
    return_value: Option<Value>,
    breaking: bool,
    continuing: bool,
}

impl<'a> Execution<'a> {
    fn new(
        uniforms: &'a [UniformDef],
        attributes: &'a [[f32; 4]; 4],
        inputs: &'a [[f32; 4]; 2],
        local_types: &'a [Type],
        functions: &'a [IrFunction],
    ) -> Self {
        Execution {
            locals: local_types.iter().map(|ty| ty.default_value()).collect(),
            position: [0.0, 0.0, 0.0, 1.0],
            varyings: [[0.0; 4]; 2],
            outputs: [[0.0; 4]; 4],
            frag_coord: [0.0, 0.0, 0.0, 1.0],
            attributes,
            inputs,
            uniforms,
            functions,
            local_types,
            texture: None,
            layer: 0,
            lod: 0.0,
            counters: None,
            discarded: false,
            returned: false,
            return_value: None,
            breaking: false,
            continuing: false,
        }
    }

    fn stopped(&self) -> bool {
        self.discarded || self.returned || self.breaking || self.continuing
    }

    fn run(&mut self, statements: &[IrStmt]) -> Result<(), Error> {
        for statement in statements {
            if self.stopped() {
                break;
            }
            match statement {
                IrStmt::StoreLocal(index, expr) => {
                    let value = self.eval(expr)?;
                    if let Some(slot) = self.locals.get_mut(*index as usize) {
                        *slot = value;
                    }
                }
                IrStmt::StoreLocalIndex {
                    base,
                    stride,
                    len,
                    index,
                    value,
                } => {
                    let index = self.eval(index)?;
                    let value = self.eval(value)?;
                    let slot = self.dynamic_slot(*base, *stride, *len, index);
                    if let Some(slot) = self.locals.get_mut(slot as usize) {
                        *slot = value;
                    }
                }
                IrStmt::StorePosition(expr) => {
                    let value = self.eval(expr)?;
                    self.position = value.components();
                }
                IrStmt::StoreVarying(index, expr) => {
                    let value = self.eval(expr)?;
                    if let Some(slot) = self.varyings.get_mut(*index as usize) {
                        *slot = value.components();
                    }
                }
                IrStmt::StoreOutput(index, expr) => {
                    let value = self.eval(expr)?;
                    if let Some(slot) = self.outputs.get_mut(*index as usize) {
                        *slot = value.components();
                    }
                }
                IrStmt::If(condition, then_branch, else_branch) => {
                    let value = self.eval(condition)?;
                    if value.as_bool() {
                        self.run(then_branch)?;
                    } else {
                        self.run(else_branch)?;
                    }
                }
                IrStmt::While {
                    condition,
                    body,
                    step,
                } => {
                    let mut iterations = 0u32;
                    loop {
                        let value = self.eval(condition)?;
                        if !value.as_bool() {
                            break;
                        }
                        iterations += 1;
                        if iterations > MAX_LOOP_ITERATIONS {
                            return Err(Error::InvalidParameter);
                        }
                        self.continuing = false;
                        self.run(body)?;
                        if self.returned || self.discarded {
                            break;
                        }
                        let was_break = self.breaking;
                        self.breaking = false;
                        if was_break {
                            break;
                        }
                        self.continuing = false;
                        self.run(step)?;
                        if self.returned || self.discarded || self.breaking {
                            if self.breaking {
                                self.breaking = false;
                            }
                            break;
                        }
                    }
                }
                IrStmt::Switch {
                    selector,
                    cases,
                    default,
                } => {
                    let value = self.eval(selector)?;
                    let selector = value.int_components()[0];
                    let start = cases.iter().position(|case| case.label == selector);
                    if let Some(start) = start {
                        for case in &cases[start..] {
                            self.run(&case.body)?;
                            if self.breaking {
                                self.breaking = false;
                                break;
                            }
                            if self.stopped() {
                                break;
                            }
                        }
                    } else if let Some(default) = default {
                        self.run(default)?;
                        self.breaking = false;
                    }
                }
                IrStmt::Break => self.breaking = true,
                IrStmt::Continue => self.continuing = true,
                IrStmt::Discard => self.discarded = true,
                IrStmt::Return(value) => {
                    let value = match value {
                        Some(expr) => Some(self.eval(expr)?),
                        None => None,
                    };
                    self.return_value = value;
                    self.returned = true;
                }
            }
        }
        Ok(())
    }

    fn dynamic_slot(&self, base: u16, stride: u16, len: u32, index: Value) -> u16 {
        let raw = index.int_components()[0];
        let max = len.saturating_sub(1);
        // GLSL leaves an out-of-range index undefined. The profile chooses a
        // deterministic clamp so malformed workloads cannot panic or read
        // another variable's storage.
        let clamped = if raw < 0 { 0 } else { (raw as u32).min(max) };
        base.saturating_add((clamped as u16).saturating_mul(stride))
    }

    fn eval(&mut self, expr: &IrExpr) -> Result<Value, Error> {
        Ok(match expr {
            IrExpr::Const(value) => *value,
            IrExpr::Attribute(location, ty) => {
                Value::from_components(*ty, self.attributes[*location as usize])
            }
            IrExpr::Varying(index, ty) => Value::from_components(*ty, self.inputs[*index as usize]),
            IrExpr::Uniform(index) => self
                .uniforms
                .get(*index as usize)
                .map(|uniform| uniform.value)
                .unwrap_or(Value::Float(0.0)),
            IrExpr::Local(index) => self
                .locals
                .get(*index as usize)
                .copied()
                .unwrap_or(Value::Float(0.0)),
            IrExpr::LocalIndex {
                base,
                stride,
                len,
                index,
                ..
            } => {
                let index = self.eval(index)?;
                let slot = self.dynamic_slot(*base, *stride, *len, index);
                self.locals
                    .get(slot as usize)
                    .copied()
                    .unwrap_or(Value::Float(0.0))
            }
            IrExpr::FragCoord => Value::Vec4(self.frag_coord),
            IrExpr::Sample { sampler, coord } => {
                let _ = sampler; // Unit 0 is the only supported sampler binding.
                let coord = self.eval(coord)?;
                let Some(texture) = self.texture else {
                    return Err(Error::MissingBinding);
                };
                let Some(counters) = self.counters.as_deref_mut() else {
                    return Err(Error::MissingBinding);
                };
                let components = coord.components();
                let texel = sample_texture(
                    texture,
                    [components[0], components[1]],
                    self.layer,
                    self.lod,
                    counters,
                )?;
                Value::Vec4(texel)
            }
            IrExpr::Unary(op, operand) => {
                let value = self.eval(operand)?;
                eval_unary(*op, value)
            }
            IrExpr::Binary(op, left, right) => {
                let left = self.eval(left)?;
                let right = self.eval(right)?;
                eval_binary(*op, left, right)
            }
            IrExpr::Logical { and, left, right } => {
                let left = self.eval(left)?;
                let left = left.as_bool();
                if (*and && !left) || (!*and && left) {
                    Value::Bool(!*and)
                } else {
                    Value::Bool(self.eval(right)?.as_bool())
                }
            }
            IrExpr::MatrixMul { ty, matrix, vector } => {
                let matrix = self.eval(matrix)?;
                let vector = self.eval(vector)?;
                matrix_mul_vector(*ty, matrix, vector)
            }
            IrExpr::Swizzle(inner, swizzle) => {
                let value = self.eval(inner)?;
                let source_components = value.components();
                let source_int = value.int_components();
                let source_bool = value.bool_components();
                let result_ty = swizzle.result_type(value.ty()).unwrap_or(Type::Float);
                let mut floats = [0.0f32; 4];
                let mut ints = [0i32; 4];
                let mut bools = [false; 4];
                for index in 0..swizzle.len as usize {
                    let source = swizzle.components[index] as usize;
                    floats[index] = source_components[source];
                    ints[index] = source_int[source];
                    bools[index] = source_bool[source];
                }
                match result_ty {
                    Type::Int => Value::Int(ints[0]),
                    Type::Ivec2 => Value::Ivec2([ints[0], ints[1]]),
                    Type::Ivec3 => Value::Ivec3([ints[0], ints[1], ints[2]]),
                    Type::Ivec4 => Value::Ivec4(ints),
                    Type::Bool => Value::Bool(bools[0]),
                    Type::Bvec2 => Value::Bvec2([bools[0], bools[1]]),
                    Type::Bvec3 => Value::Bvec3([bools[0], bools[1], bools[2]]),
                    Type::Bvec4 => Value::Bvec4(bools),
                    _ => Value::from_components(result_ty, floats),
                }
            }
            IrExpr::Construct(ty, arguments) => {
                let mut values = Vec::with_capacity(arguments.len());
                for argument in arguments {
                    values.push(self.eval(argument)?);
                }
                construct_value(*ty, &values).unwrap_or_else(|| ty.default_value())
            }
            IrExpr::Builtin(op, arguments) => {
                let mut values = Vec::with_capacity(arguments.len());
                for argument in arguments {
                    values.push(self.eval(argument)?);
                }
                eval_builtin(*op, &values)
            }
            IrExpr::Call {
                function,
                arguments,
            } => {
                let function_index = *function as usize;
                let Some(function_def) = self.functions.get(function_index) else {
                    return Err(Error::InvalidParameter);
                };
                let params = function_def.params.clone();
                let start = function_def.local_start as usize;
                let end = function_def.local_end as usize;
                let return_ty = function_def.return_ty;
                let mut values = Vec::with_capacity(arguments.len());
                for argument in arguments {
                    values.push(self.eval(argument)?);
                }
                for slot in start..end.min(self.locals.len()) {
                    self.locals[slot] = self.local_types[slot].default_value();
                }
                for (slot, value) in params.iter().zip(values) {
                    if let Some(destination) = self.locals.get_mut(*slot as usize) {
                        *destination = value;
                    }
                }
                let saved_returned = self.returned;
                let saved_value = self.return_value;
                let saved_breaking = self.breaking;
                let saved_continuing = self.continuing;
                self.returned = false;
                self.return_value = None;
                self.breaking = false;
                self.continuing = false;
                let body = self.functions[function_index].body.clone();
                self.run(&body)?;
                let value = if self.returned {
                    self.return_value
                        .unwrap_or_else(|| return_ty.unwrap_or(Type::Float).default_value())
                } else {
                    return_ty.unwrap_or(Type::Float).default_value()
                };
                self.returned = saved_returned;
                self.return_value = saved_value;
                self.breaking = saved_breaking;
                self.continuing = saved_continuing;
                value
            }
        })
    }
}

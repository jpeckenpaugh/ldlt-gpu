//! Type checking and lowering to the small execution IR.
//!
//! Arrays and structs are flattened into consecutive local slots. This keeps
//! the runtime value model scalar/vector/matrix-only and avoids aggregate
//! allocation while supporting the practical local uses in the profile.

use alloc::boxed::Box;
use alloc::string::String;
use alloc::vec::Vec;

use super::ast::{
    AstType, Declarator, Expr, ExprKind, LValue, LValueKind, Span, Stmt, TranslationUnit,
};
use super::error::GlslError;
use super::ir::{IrCase, IrExpr, IrFunction, IrStmt, StageIr};
use super::parser::parse_swizzle;
use super::types::{
    construct_value, eval_binary, eval_builtin, eval_unary, matrix_mul_vector, BinOp, BuiltinFn,
    ShaderStage, Swizzle, Type, UnOp, Value,
};

/// Maximum number of interpolated varyings between the two stages. The
/// pipeline carries two `vec4` varying slots.
pub(crate) const MAX_VARYINGS: usize = 2;
/// Maximum number of fragment colour outputs routed to draw buffers.
pub(crate) const MAX_FRAGMENT_OUTPUTS: usize = 4;

#[derive(Clone)]
struct LocalInfo {
    /// Absolute slot for scalars; base slot for arrays and structs.
    local_index: u16,
    storage: Storage,
    known: Option<Value>,
    is_const: bool,
}

#[derive(Clone, Copy)]
enum Storage {
    Scalar(Type),
    Array { base: u16, elem: Type, len: u32 },
    Struct { base: u16, def: usize },
}

struct StructLayout {
    name: String,
    fields: Vec<(String, Type)>,
}

struct FunctionSig {
    name: String,
    params: Vec<Type>,
    return_ty: Option<Type>,
    span: Span,
}

enum Place {
    Direct {
        index: u16,
        ty: Type,
    },
    Dynamic {
        base: u16,
        stride: u16,
        len: u32,
        ty: Type,
        index: IrExpr,
    },
    Array {
        base: u16,
        elem: Type,
        len: u32,
    },
    Struct {
        base: u16,
        def: usize,
    },
}

struct Compiler<'a> {
    stage: ShaderStage,
    unit: &'a TranslationUnit,
    local_types: Vec<Type>,
    local_infos: Vec<LocalInfo>,
    /// Active lexical bindings; index into `local_infos`.
    bindings: Vec<(String, usize)>,
    body: Vec<IrStmt>,
    position_assigned: bool,
    output_assigned: bool,
    has_sampler: bool,
    structs: Vec<StructLayout>,
    signatures: Vec<FunctionSig>,
    functions: Vec<IrFunction>,
    active_functions: Vec<usize>,
    call_edges: Vec<Vec<usize>>,
    in_function: bool,
    current_return: Option<Type>,
    loop_depth: u32,
    switch_depth: u32,
}

pub(crate) fn compile_stage(
    unit: &TranslationUnit,
    stage: ShaderStage,
) -> Result<StageIr, GlslError> {
    Compiler {
        stage,
        unit,
        local_types: Vec::new(),
        local_infos: Vec::new(),
        bindings: Vec::new(),
        body: Vec::new(),
        position_assigned: false,
        output_assigned: false,
        has_sampler: false,
        structs: Vec::new(),
        signatures: Vec::new(),
        functions: Vec::new(),
        active_functions: Vec::new(),
        call_edges: Vec::new(),
        in_function: false,
        current_return: None,
        loop_depth: 0,
        switch_depth: 0,
    }
    .compile()
}

fn attribute_location(name: &str, ty: Type) -> Option<u8> {
    let location = match name {
        "a_pos" => 0,
        "a_uv" => 1,
        "a_offset" => 2,
        "a_color" => 3,
        _ => return None,
    };
    let valid = match name {
        "a_pos" => matches!(ty, Type::Vec2 | Type::Vec3 | Type::Vec4),
        "a_uv" => ty == Type::Vec2,
        "a_offset" => matches!(ty, Type::Vec2 | Type::Vec3),
        "a_color" => matches!(ty, Type::Vec3 | Type::Vec4),
        _ => false,
    };
    if valid {
        Some(location)
    } else {
        None
    }
}

impl<'a> Compiler<'a> {
    fn error(&self, span: Span, message: impl Into<String>) -> GlslError {
        GlslError::new(self.stage, span.line, span.column, message)
    }

    fn compile(mut self) -> Result<StageIr, GlslError> {
        for decl in &self.unit.structs {
            self.structs.push(StructLayout {
                name: decl.name.clone(),
                fields: decl.fields.clone(),
            });
        }
        self.register_functions()?;
        let mut seen: Vec<String> = Vec::new();
        let mut interface_inputs = Vec::new();
        let mut interface_outputs = Vec::new();
        for decl in &self.unit.inputs {
            if seen.contains(&decl.name) {
                return Err(self.error(decl.span, "duplicate declaration"));
            }
            if self.stage == ShaderStage::Vertex {
                if attribute_location(&decl.name, decl.ty).is_none() {
                    return Err(self.error(
                        decl.span,
                        "unsupported vertex attribute; expected a_pos, a_uv, a_offset or a_color with a compatible type",
                    ));
                }
            } else if !matches!(decl.ty, Type::Float | Type::Vec2 | Type::Vec3 | Type::Vec4) {
                return Err(self.error(
                    decl.span,
                    "fragment varyings must be float, vec2, vec3 or vec4",
                ));
            }
            seen.push(decl.name.clone());
            interface_inputs.push(decl.clone());
        }
        for decl in &self.unit.outputs {
            if seen.contains(&decl.name) {
                return Err(self.error(decl.span, "duplicate declaration"));
            }
            if self.stage == ShaderStage::Vertex {
                if !matches!(decl.ty, Type::Float | Type::Vec2 | Type::Vec3 | Type::Vec4) {
                    return Err(self.error(
                        decl.span,
                        "vertex varyings must be float, vec2, vec3 or vec4",
                    ));
                }
                if interface_outputs.len() >= MAX_VARYINGS {
                    return Err(self.error(decl.span, "at most two vertex varyings are supported"));
                }
            } else {
                if decl.ty != Type::Vec4 {
                    return Err(self.error(decl.span, "fragment colour outputs must be vec4"));
                }
                if interface_outputs.len() >= MAX_FRAGMENT_OUTPUTS {
                    return Err(self.error(
                        decl.span,
                        "at most four fragment colour outputs are supported",
                    ));
                }
            }
            seen.push(decl.name.clone());
            interface_outputs.push(decl.clone());
        }
        if self.stage == ShaderStage::Fragment && interface_outputs.is_empty() {
            let span = self.unit.main_span.unwrap_or(Span { line: 1, column: 1 });
            return Err(self.error(
                span,
                "fragment shader needs at least one `out vec4` declaration",
            ));
        }
        for decl in &self.unit.uniforms {
            if seen.contains(&decl.name) {
                return Err(self.error(decl.span, "duplicate declaration"));
            }
            if decl.ty == Type::Sampler2D {
                self.has_sampler = true;
            }
            seen.push(decl.name.clone());
        }

        // Global constants are evaluated at compile time and stored into local
        // slots at the start of `main`.
        for constant in &self.unit.consts {
            if seen.contains(&constant.name) {
                return Err(self.error(constant.span, "duplicate declaration"));
            }
            if constant.ty == Type::Sampler2D {
                return Err(self.error(constant.span, "sampler constants are not supported"));
            }
            let (ty, expr) = self.expression(&constant.init)?;
            if ty != constant.ty {
                return Err(self.error(
                    constant.init.span,
                    "constant initializer type does not match its declaration",
                ));
            }
            let value = self.const_eval(&expr, constant.span)?;
            let index = self.allocate(constant.ty);
            self.body
                .push(IrStmt::StoreLocal(index, IrExpr::Const(value)));
            self.push_binding(
                constant.name.clone(),
                LocalInfo {
                    local_index: index,
                    storage: Storage::Scalar(constant.ty),
                    known: Some(value),
                    is_const: true,
                },
            );
            seen.push(constant.name.clone());
        }
        let prelude = core::mem::take(&mut self.body);

        let global_bindings = self.bindings.len();
        for index in 0..self.unit.functions.len() {
            self.compile_function(index, global_bindings)?;
        }
        self.check_recursion()?;

        let saved = core::mem::take(&mut self.body);
        self.compile_statements(&self.unit.main)?;
        let main_body = core::mem::take(&mut self.body);
        self.body = saved;
        self.body.extend(main_body);
        self.bindings.truncate(global_bindings);

        if self.stage == ShaderStage::Vertex && !self.position_assigned {
            let span = self.unit.main_span.unwrap_or(Span { line: 1, column: 1 });
            return Err(self.error(span, "vertex shader never assigns `gl_Position`"));
        }
        if self.stage == ShaderStage::Fragment && !self.output_assigned {
            let span = self.unit.main_span.unwrap_or(Span { line: 1, column: 1 });
            return Err(self.error(span, "fragment shader never assigns a colour output"));
        }

        let mut body = prelude;
        body.extend(self.body);

        Ok(StageIr {
            uniforms: self.unit.uniforms.clone(),
            inputs: interface_inputs,
            outputs: interface_outputs,
            local_types: self.local_types,
            body,
            functions: self.functions,
            has_sampler: self.has_sampler,
        })
    }

    fn register_functions(&mut self) -> Result<(), GlslError> {
        for function in &self.unit.functions {
            if self
                .signatures
                .iter()
                .any(|signature| signature.name == function.name)
            {
                return Err(self.error(function.span, "duplicate function definition"));
            }
            let mut params = Vec::new();
            for param in &function.params {
                let Some(ty) = param.ty.as_scalar() else {
                    return Err(self.error(
                        param.span,
                        "array and struct function parameters are not supported",
                    ));
                };
                if ty == Type::Sampler2D {
                    return Err(
                        self.error(param.span, "sampler function parameters are not supported")
                    );
                }
                params.push(ty);
            }
            let return_ty = match &function.return_ty {
                Some(ty) => {
                    let Some(ty) = ty.as_scalar() else {
                        return Err(self.error(
                            function.span,
                            "array and struct function return values are not supported",
                        ));
                    };
                    if ty == Type::Sampler2D {
                        return Err(
                            self.error(function.span, "sampler function returns are not supported")
                        );
                    }
                    Some(ty)
                }
                None => None,
            };
            self.signatures.push(FunctionSig {
                name: function.name.clone(),
                params,
                return_ty,
                span: function.span,
            });
        }
        self.call_edges = alloc::vec![Vec::new(); self.signatures.len()];
        Ok(())
    }

    fn compile_function(&mut self, index: usize, global_bindings: usize) -> Result<(), GlslError> {
        let decl = &self.unit.functions[index];
        let base = self.bindings.len();
        self.active_functions.push(index);
        let start = self.local_types.len() as u16;
        let mut params = Vec::new();
        for (param, ty) in decl
            .params
            .iter()
            .zip(self.signatures[index].params.clone())
        {
            let slot = self.allocate(ty);
            self.push_binding(
                param.name.clone(),
                LocalInfo {
                    local_index: slot,
                    storage: Storage::Scalar(ty),
                    known: None,
                    is_const: false,
                },
            );
            params.push(slot);
        }
        let saved_body = core::mem::take(&mut self.body);
        self.in_function = true;
        self.current_return = self.signatures[index].return_ty;
        self.loop_depth = 0;
        self.switch_depth = 0;
        self.compile_statements(&decl.body)?;
        self.in_function = false;
        self.current_return = None;
        let body = core::mem::take(&mut self.body);
        self.body = saved_body;
        let end = self.local_types.len() as u16;
        self.functions.push(IrFunction {
            params,
            local_start: start,
            local_end: end,
            return_ty: self.signatures[index].return_ty,
            body,
        });
        self.bindings.truncate(base.max(global_bindings));
        self.active_functions.pop();
        Ok(())
    }

    fn check_recursion(&self) -> Result<(), GlslError> {
        fn visit(
            node: usize,
            edges: &[Vec<usize>],
            state: &mut [u8],
            compiler: &Compiler<'_>,
        ) -> Result<(), GlslError> {
            state[node] = 1;
            for &next in &edges[node] {
                if state[next] == 1 {
                    return Err(compiler.error(
                        compiler.signatures[next].span,
                        "recursive function calls are not supported",
                    ));
                }
                if state[next] == 0 {
                    visit(next, edges, state, compiler)?;
                }
            }
            state[node] = 2;
            Ok(())
        }
        let mut state = alloc::vec![0u8; self.signatures.len()];
        for node in 0..self.signatures.len() {
            if state[node] == 0 {
                visit(node, &self.call_edges, &mut state, self)?;
            }
        }
        Ok(())
    }

    fn allocate(&mut self, ty: Type) -> u16 {
        let index = self.local_types.len() as u16;
        self.local_types.push(ty);
        index
    }

    fn push_binding(&mut self, name: String, info: LocalInfo) {
        let index = self.local_infos.len();
        self.local_infos.push(info);
        self.bindings.push((name, index));
    }

    fn find_binding(&self, name: &str) -> Option<&LocalInfo> {
        self.bindings
            .iter()
            .rev()
            .find(|(entry, _)| entry == name)
            .and_then(|(_, index)| self.local_infos.get(*index))
    }

    fn find_binding_index(&self, name: &str) -> Option<usize> {
        self.bindings
            .iter()
            .rev()
            .find(|(entry, _)| entry == name)
            .map(|(_, index)| *index)
    }

    fn uniform_index(&self, name: &str) -> Option<usize> {
        self.unit
            .uniforms
            .iter()
            .position(|uniform| uniform.name == name)
    }

    fn input_index(&self, name: &str) -> Option<usize> {
        self.unit.inputs.iter().position(|input| input.name == name)
    }

    fn output_index(&self, name: &str) -> Option<usize> {
        self.unit
            .outputs
            .iter()
            .position(|output| output.name == name)
    }

    fn compile_scoped(&mut self, statements: &[Stmt]) -> Result<(), GlslError> {
        let base = self.bindings.len();
        for statement in statements {
            self.statement(statement)?;
        }
        self.bindings.truncate(base);
        Ok(())
    }

    fn compile_statements(&mut self, statements: &[Stmt]) -> Result<(), GlslError> {
        for statement in statements {
            self.statement(statement)?;
        }
        Ok(())
    }

    fn statement(&mut self, statement: &Stmt) -> Result<(), GlslError> {
        match statement {
            Stmt::Block(statements) => self.compile_scoped(statements),
            Stmt::Decl {
                ty,
                is_const,
                declarators,
                span,
            } => {
                let _ = span;
                for decl in declarators {
                    self.declaration(ty, *is_const, decl)?;
                }
                Ok(())
            }
            Stmt::Assign {
                target,
                value,
                span,
            } => self.assignment(target, value, *span),
            Stmt::If {
                condition,
                then_branch,
                else_branch,
                span,
            } => {
                let (ty, condition) = self.expression(condition)?;
                if ty != Type::Bool {
                    return Err(self.error(*span, "if condition must be bool"));
                }
                let mut then_ir = Vec::new();
                core::mem::swap(&mut self.body, &mut then_ir);
                self.compile_scoped(then_branch)?;
                let then_body = core::mem::take(&mut self.body);
                self.compile_scoped(else_branch)?;
                let else_body = core::mem::take(&mut self.body);
                self.body = then_ir;
                self.body.push(IrStmt::If(condition, then_body, else_body));
                Ok(())
            }
            Stmt::For {
                init,
                condition,
                step,
                body,
                span,
            } => {
                let base = self.bindings.len();
                self.compile_statements(init)?;
                let condition = match condition {
                    Some(condition) => {
                        let (ty, ir) = self.expression(condition)?;
                        if ty != Type::Bool {
                            return Err(self.error(*span, "for condition must be bool"));
                        }
                        ir
                    }
                    None => IrExpr::Const(Value::Bool(true)),
                };
                let mut body_ir = Vec::new();
                core::mem::swap(&mut self.body, &mut body_ir);
                self.loop_depth += 1;
                self.compile_scoped(body)?;
                let compiled_body = core::mem::take(&mut self.body);
                self.compile_statements(step)?;
                self.loop_depth -= 1;
                let compiled_step = core::mem::take(&mut self.body);
                self.body = body_ir;
                self.body.push(IrStmt::While {
                    condition,
                    body: compiled_body,
                    step: compiled_step,
                });
                self.bindings.truncate(base);
                Ok(())
            }
            Stmt::While {
                condition,
                body,
                span,
            } => {
                let (ty, condition) = self.expression(condition)?;
                if ty != Type::Bool {
                    return Err(self.error(*span, "while condition must be bool"));
                }
                let mut body_ir = Vec::new();
                core::mem::swap(&mut self.body, &mut body_ir);
                self.loop_depth += 1;
                self.compile_scoped(body)?;
                self.loop_depth -= 1;
                let compiled_body = core::mem::take(&mut self.body);
                self.body = body_ir;
                self.body.push(IrStmt::While {
                    condition,
                    body: compiled_body,
                    step: Vec::new(),
                });
                Ok(())
            }
            Stmt::Switch {
                selector,
                cases,
                span,
            } => self.switch_statement(selector, cases, *span),
            Stmt::Break { span } => {
                if self.loop_depth == 0 && self.switch_depth == 0 {
                    return Err(
                        self.error(*span, "`break` is only allowed inside a loop or switch")
                    );
                }
                self.body.push(IrStmt::Break);
                Ok(())
            }
            Stmt::Continue { span } => {
                if self.loop_depth == 0 {
                    return Err(self.error(*span, "`continue` is only allowed inside a loop"));
                }
                self.body.push(IrStmt::Continue);
                Ok(())
            }
            Stmt::Return { value, span } => {
                let value = match value {
                    Some(value) => {
                        let (value_ty, ir) = self.expression(value)?;
                        if !self.in_function {
                            return Err(self.error(*span, "`main` must return without a value"));
                        }
                        match self.current_return {
                            Some(expected) if value_ty == expected => {}
                            Some(_) => {
                                return Err(
                                    self.error(*span, "return type does not match the function")
                                );
                            }
                            None => {
                                return Err(
                                    self.error(*span, "this function must return without a value")
                                );
                            }
                        }
                        Some(ir)
                    }
                    None => {
                        if self.in_function && self.current_return.is_some() {
                            return Err(self.error(*span, "this function must return a value"));
                        }
                        None
                    }
                };
                self.body.push(IrStmt::Return(value));
                Ok(())
            }
            Stmt::Discard { span } => {
                if self.stage == ShaderStage::Vertex {
                    return Err(self.error(*span, "`discard` is only allowed in fragment shaders"));
                }
                self.body.push(IrStmt::Discard);
                Ok(())
            }
        }
    }

    fn switch_statement(
        &mut self,
        selector: &Expr,
        cases: &[super::ast::SwitchCase],
        span: Span,
    ) -> Result<(), GlslError> {
        let (selector_ty, selector) = self.expression(selector)?;
        if selector_ty != Type::Int {
            return Err(self.error(span, "switch selector must be int"));
        }
        let mut compiled_cases: Vec<IrCase> = Vec::new();
        let mut default = None;
        self.switch_depth += 1;
        for case in cases {
            let base = self.bindings.len();
            let mut saved = Vec::new();
            core::mem::swap(&mut self.body, &mut saved);
            self.compile_statements(&case.statements)?;
            let body = core::mem::take(&mut self.body);
            self.body = saved;
            self.bindings.truncate(base);
            match &case.label {
                Some(label) => {
                    let (label_ty, expr) = self.expression(label)?;
                    if label_ty != Type::Int {
                        return Err(self.error(case.span, "case labels must be int constants"));
                    }
                    let value = self.const_eval(&expr, case.span)?;
                    let label = value.int_components()[0];
                    if compiled_cases.iter().any(|case| case.label == label) {
                        return Err(self.error(case.span, "duplicate case label"));
                    }
                    compiled_cases.push(IrCase { label, body });
                }
                None => {
                    if default.is_some() {
                        return Err(self.error(case.span, "duplicate `default` label"));
                    }
                    default = Some(body);
                }
            }
        }
        self.switch_depth -= 1;
        self.body.push(IrStmt::Switch {
            selector,
            cases: compiled_cases,
            default,
        });
        Ok(())
    }

    fn declaration(
        &mut self,
        ty: &AstType,
        is_const: bool,
        decl: &Declarator,
    ) -> Result<(), GlslError> {
        if self.find_binding(&decl.name).is_some() {
            return Err(self.error(decl.span, "duplicate local declaration"));
        }
        if self.uniform_index(&decl.name).is_some()
            || self.input_index(&decl.name).is_some()
            || self.output_index(&decl.name).is_some()
        {
            return Err(self.error(decl.span, "name shadows an interface variable or uniform"));
        }
        let declared = if let Some(len) = decl.array_len {
            AstType::Array(Box::new(ty.clone()), len)
        } else {
            ty.clone()
        };
        if is_const && !matches!(declared, AstType::Scalar(_)) {
            return Err(self.error(decl.span, "const arrays and structs are not supported"));
        }
        match &declared {
            AstType::Scalar(scalar) => {
                if *scalar == Type::Sampler2D {
                    return Err(self.error(decl.span, "sampler locals are not supported"));
                }
                let mut known = None;
                let mut initializer = None;
                if let Some(init) = &decl.init {
                    let (init_ty, expr) = self.expression(init)?;
                    if init_ty != *scalar {
                        return Err(
                            self.error(init.span, "initializer type does not match declaration")
                        );
                    }
                    if is_const {
                        let value = self.const_eval(&expr, init.span)?;
                        known = Some(value);
                        initializer = Some(IrExpr::Const(value));
                    } else {
                        initializer = Some(expr);
                    }
                } else if is_const {
                    return Err(self.error(decl.span, "const declarations require an initializer"));
                }
                let index = self.allocate(*scalar);
                self.push_binding(
                    decl.name.clone(),
                    LocalInfo {
                        local_index: index,
                        storage: Storage::Scalar(*scalar),
                        known,
                        is_const,
                    },
                );
                if let Some(expr) = initializer {
                    self.body.push(IrStmt::StoreLocal(index, expr));
                }
            }
            AstType::Array(inner, len) => {
                let Some(elem) = inner.as_scalar() else {
                    return Err(self.error(
                        decl.span,
                        "arrays of structs and nested arrays are not supported",
                    ));
                };
                if elem == Type::Sampler2D {
                    return Err(self.error(decl.span, "sampler arrays are not supported"));
                }
                let base = self.local_types.len() as u16;
                let mut stores = Vec::new();
                if let Some(init) = &decl.init {
                    let ExprKind::ArrayConstruct(init_base, size, arguments) = &init.kind else {
                        return Err(self.error(
                            init.span,
                            "array initializers must use a `type[N](...)` constructor",
                        ));
                    };
                    if init_base.as_scalar() != Some(elem) {
                        return Err(self.error(
                            init.span,
                            "array constructor element type does not match the declaration",
                        ));
                    }
                    if *size != *len || arguments.len() != *len as usize {
                        return Err(self.error(
                            init.span,
                            "array constructor size does not match the declaration",
                        ));
                    }
                    for (index, argument) in arguments.iter().enumerate() {
                        let (arg_ty, expr) = self.expression(argument)?;
                        if arg_ty != elem {
                            return Err(self.error(
                                argument.span,
                                "array element initializer type does not match",
                            ));
                        }
                        stores.push(IrStmt::StoreLocal(base + index as u16, expr));
                    }
                }
                for _ in 0..*len {
                    self.local_types.push(elem);
                }
                self.push_binding(
                    decl.name.clone(),
                    LocalInfo {
                        local_index: base,
                        storage: Storage::Array {
                            base,
                            elem,
                            len: *len,
                        },
                        known: None,
                        is_const: false,
                    },
                );
                self.body.extend(stores);
            }
            AstType::Struct(name) => {
                let Some(def) = self.structs.iter().position(|layout| &layout.name == name) else {
                    return Err(self.error(decl.span, "unknown struct type"));
                };
                let fields = self.structs[def].fields.clone();
                let base = self.local_types.len() as u16;
                let mut stores = Vec::new();
                if let Some(init) = &decl.init {
                    let ExprKind::StructConstruct(constructor, arguments) = &init.kind else {
                        return Err(self.error(
                            init.span,
                            "struct initializers must use a `Struct(...)` constructor",
                        ));
                    };
                    if constructor != name || arguments.len() != fields.len() {
                        return Err(self.error(
                            init.span,
                            "struct constructor does not match the declaration",
                        ));
                    }
                    for (index, (argument, (_, field_ty))) in
                        arguments.iter().zip(fields.iter()).enumerate()
                    {
                        let (arg_ty, expr) = self.expression(argument)?;
                        if arg_ty != *field_ty {
                            return Err(self.error(
                                argument.span,
                                "struct field initializer type does not match",
                            ));
                        }
                        stores.push(IrStmt::StoreLocal(base + index as u16, expr));
                    }
                }
                for (_, field_ty) in &fields {
                    self.local_types.push(*field_ty);
                }
                self.push_binding(
                    decl.name.clone(),
                    LocalInfo {
                        local_index: base,
                        storage: Storage::Struct { base, def },
                        known: None,
                        is_const: false,
                    },
                );
                self.body.extend(stores);
            }
        }
        Ok(())
    }

    fn assignment(&mut self, target: &LValue, value: &Expr, span: Span) -> Result<(), GlslError> {
        if let LValueKind::Ident(name) = &target.kind {
            if self.stage == ShaderStage::Vertex && name == "gl_Position" {
                let (value_ty, expr) = self.expression(value)?;
                if value_ty != Type::Vec4 {
                    return Err(self.error(span, "`gl_Position` requires a vec4"));
                }
                self.position_assigned = true;
                self.body.push(IrStmt::StorePosition(expr));
                return Ok(());
            }
            if self.stage == ShaderStage::Vertex {
                if let Some(index) = self.output_index(name) {
                    let output_ty = self.unit.outputs[index].ty;
                    let (value_ty, expr) = self.expression(value)?;
                    if value_ty != output_ty {
                        return Err(self.error(span, "varying assignment type mismatch"));
                    }
                    self.body.push(IrStmt::StoreVarying(index as u8, expr));
                    return Ok(());
                }
            } else if let Some(index) = self.output_index(name) {
                let (value_ty, expr) = self.expression(value)?;
                if value_ty != Type::Vec4 {
                    return Err(self.error(span, "fragment colour output requires a vec4"));
                }
                self.output_assigned = true;
                self.body.push(IrStmt::StoreOutput(index as u8, expr));
                return Ok(());
            }
        }
        let place = self.place_from_lvalue(target)?;
        match place {
            Place::Direct { index, ty } => {
                let (value_ty, expr) = self.expression(value)?;
                if value_ty != ty {
                    return Err(self.error(span, "assignment type does not match declaration"));
                }
                self.body.push(IrStmt::StoreLocal(index, expr));
            }
            Place::Dynamic {
                base,
                stride,
                len,
                ty,
                index,
            } => {
                let (value_ty, expr) = self.expression(value)?;
                if value_ty != ty {
                    return Err(
                        self.error(span, "assignment type does not match the array element")
                    );
                }
                self.body.push(IrStmt::StoreLocalIndex {
                    base,
                    stride,
                    len,
                    index,
                    value: expr,
                });
            }
            Place::Array { base, elem, len } => {
                let ExprKind::ArrayConstruct(init_base, size, arguments) = &value.kind else {
                    return Err(self.error(
                        span,
                        "whole-array assignment requires a `type[N](...)` constructor",
                    ));
                };
                if init_base.as_scalar() != Some(elem) {
                    return Err(self.error(span, "array element type does not match"));
                }
                if *size != len || arguments.len() != len as usize {
                    return Err(self.error(span, "array constructor size does not match"));
                }
                for (index, argument) in arguments.iter().enumerate() {
                    let (arg_ty, expr) = self.expression(argument)?;
                    if arg_ty != elem {
                        return Err(self.error(argument.span, "array element type does not match"));
                    }
                    self.body
                        .push(IrStmt::StoreLocal(base + index as u16, expr));
                }
            }
            Place::Struct { base, def } => {
                let fields = self.structs[def].fields.clone();
                let ExprKind::StructConstruct(_, arguments) = &value.kind else {
                    return Err(self.error(
                        span,
                        "whole-struct assignment requires a `Struct(...)` constructor",
                    ));
                };
                if arguments.len() != fields.len() {
                    return Err(
                        self.error(span, "struct constructor argument count does not match")
                    );
                }
                for (index, (argument, (_, field_ty))) in
                    arguments.iter().zip(fields.iter()).enumerate()
                {
                    let (arg_ty, expr) = self.expression(argument)?;
                    if arg_ty != *field_ty {
                        return Err(self.error(argument.span, "struct field type does not match"));
                    }
                    self.body
                        .push(IrStmt::StoreLocal(base + index as u16, expr));
                }
            }
        }
        Ok(())
    }

    fn place_from_lvalue(&mut self, target: &LValue) -> Result<Place, GlslError> {
        match &target.kind {
            LValueKind::Ident(name) => {
                let Some(index) = self.find_binding_index(name) else {
                    return Err(self.error(
                        target.span,
                        "assignment to an unknown or read-only variable",
                    ));
                };
                let info = &self.local_infos[index];
                if info.is_const {
                    return Err(self.error(target.span, "cannot assign to a const variable"));
                }
                match info.storage {
                    Storage::Scalar(ty) => Ok(Place::Direct {
                        index: info.local_index,
                        ty,
                    }),
                    Storage::Array { base, elem, len } => Ok(Place::Array { base, elem, len }),
                    Storage::Struct { base, def } => Ok(Place::Struct { base, def }),
                }
            }
            LValueKind::Field(inner, field) => {
                let place = self.place_from_lvalue(inner)?;
                match place {
                    Place::Struct { base, def } => {
                        let Some(index) = self.structs[def]
                            .fields
                            .iter()
                            .position(|(name, _)| name == field)
                        else {
                            return Err(self.error(target.span, "unknown struct field"));
                        };
                        let ty = self.structs[def].fields[index].1;
                        Ok(Place::Direct {
                            index: base + index as u16,
                            ty,
                        })
                    }
                    Place::Direct { ty, .. } if ty.is_vector() => {
                        Err(self.error(target.span, "swizzle assignment is not supported"))
                    }
                    _ => Err(self.error(target.span, "field selection requires a struct value")),
                }
            }
            LValueKind::Index(inner, index) => {
                let place = self.place_from_lvalue(inner)?;
                let Place::Array { base, elem, len } = place else {
                    return Err(
                        self.error(target.span, "indexing is only supported on local arrays")
                    );
                };
                let index = self.index_expression(index)?;
                if let Some(constant) = self.const_index(&index) {
                    if constant < 0 || constant as u32 >= len {
                        return Err(self.error(target.span, "array index is out of range"));
                    }
                    return Ok(Place::Direct {
                        index: base + constant as u16,
                        ty: elem,
                    });
                }
                Ok(Place::Dynamic {
                    base,
                    stride: 1,
                    len,
                    ty: elem,
                    index,
                })
            }
        }
    }

    fn index_expression(&mut self, expr: &Expr) -> Result<IrExpr, GlslError> {
        let (ty, ir) = self.expression(expr)?;
        if ty != Type::Int {
            return Err(self.error(expr.span, "array indices must be int"));
        }
        Ok(ir)
    }

    fn const_index(&self, expr: &IrExpr) -> Option<i32> {
        match expr {
            IrExpr::Const(Value::Int(value)) => Some(*value),
            _ => None,
        }
    }

    fn expression(&mut self, expr: &Expr) -> Result<(Type, IrExpr), GlslError> {
        match &expr.kind {
            ExprKind::Float(value) => Ok((Type::Float, IrExpr::Const(Value::Float(*value)))),
            ExprKind::Int(value) => Ok((Type::Int, IrExpr::Const(Value::Int(*value)))),
            ExprKind::Bool(value) => Ok((Type::Bool, IrExpr::Const(Value::Bool(*value)))),
            ExprKind::Ident(name) => self.identifier(name, expr.span),
            ExprKind::Unary(op, operand) => {
                let (ty, operand) = self.expression(operand)?;
                let result = match op {
                    UnOp::Neg => {
                        if !(ty.is_float_based() || ty.is_int_based()) || ty == Type::Sampler2D {
                            return Err(self.error(
                                expr.span,
                                "unary `-` requires a numeric scalar, vector or matrix",
                            ));
                        }
                        ty
                    }
                    UnOp::Not => {
                        if ty != Type::Bool {
                            return Err(self.error(expr.span, "unary `!` requires bool"));
                        }
                        Type::Bool
                    }
                };
                Ok((result, IrExpr::Unary(*op, Box::new(operand))))
            }
            ExprKind::Binary(op, left, right) => {
                let (left_ty, left) = self.expression(left)?;
                let (right_ty, right) = self.expression(right)?;
                self.binary(*op, left_ty, left, right_ty, right, expr.span)
            }
            ExprKind::Logical { and, left, right } => {
                let (left_ty, left) = self.expression(left)?;
                let (right_ty, right) = self.expression(right)?;
                if left_ty != Type::Bool || right_ty != Type::Bool {
                    return Err(self.error(expr.span, "logical operators require bool operands"));
                }
                Ok((
                    Type::Bool,
                    IrExpr::Logical {
                        and: *and,
                        left: Box::new(left),
                        right: Box::new(right),
                    },
                ))
            }
            ExprKind::Member(inner, field) => {
                if self.is_local_path(inner) {
                    match self.place_from_expr(inner)? {
                        Place::Struct { base, def } => {
                            let Some(index) = self.structs[def]
                                .fields
                                .iter()
                                .position(|(name, _)| name == field)
                            else {
                                return Err(self.error(expr.span, "unknown struct field"));
                            };
                            let ty = self.structs[def].fields[index].1;
                            return Ok((ty, IrExpr::Local(base + index as u16)));
                        }
                        Place::Direct { index, ty } if ty.is_vector() => {
                            return self.swizzle(expr.span, ty, IrExpr::Local(index), field);
                        }
                        _ => {}
                    }
                }
                let (source_ty, source) = self.expression(inner)?;
                if !source_ty.is_vector() {
                    return Err(self.error(
                        expr.span,
                        "member selection requires a vector swizzle or a struct field",
                    ));
                }
                self.swizzle(expr.span, source_ty, source, field)
            }
            ExprKind::Index(inner, index) => {
                if !self.is_local_path(inner) {
                    return Err(self.error(
                        expr.span,
                        "indexing is only supported on local arrays",
                    ));
                }
                let place = self.place_from_expr(inner)?;
                match place {
                    Place::Array { base, elem, len } => {
                        let index = self.index_expression(index)?;
                        if let Some(constant) = self.const_index(&index) {
                            if constant < 0 || constant as u32 >= len {
                                return Err(self.error(expr.span, "array index is out of range"));
                            }
                            return Ok((elem, IrExpr::Local(base + constant as u16)));
                        }
                        Ok((
                            elem,
                            IrExpr::LocalIndex {
                                base,
                                stride: 1,
                                len,
                                index: Box::new(index),
                            },
                        ))
                    }
                    Place::Direct { ty, .. } if ty.is_vector() => Err(self.error(
                        expr.span,
                        "dynamic indexing of vectors is not supported",
                    )),
                    _ => Err(self.error(expr.span, "indexing requires an array value")),
                }
            }
            ExprKind::Construct(ty, arguments) => {
                let mut compiled = Vec::with_capacity(arguments.len());
                for argument in arguments {
                    compiled.push(self.expression(argument)?);
                }
                self.constructor(*ty, &compiled, expr.span)?;
                Ok((
                    *ty,
                    IrExpr::Construct(*ty, compiled.into_iter().map(|(_, expr)| expr).collect()),
                ))
            }
            ExprKind::StructConstruct(_, _) | ExprKind::ArrayConstruct(_, _, _) => Err(self.error(
                expr.span,
                "array and struct constructors are only supported in declarations and whole-value assignments",
            )),
            ExprKind::Texture(sampler, coord) => {
                if self.stage == ShaderStage::Vertex {
                    return Err(
                        self.error(expr.span, "texture() is only supported in fragment shaders")
                    );
                }
                let (sampler_ty, sampler_expr) = self.expression(sampler)?;
                if sampler_ty != Type::Sampler2D {
                    return Err(self.error(expr.span, "texture() needs a sampler2D"));
                }
                let IrExpr::Uniform(sampler_index) = sampler_expr else {
                    return Err(
                        self.error(expr.span, "texture() sampler must be a uniform sampler2D")
                    );
                };
                let (coord_ty, coord) = self.expression(coord)?;
                if coord_ty != Type::Vec2 {
                    return Err(self.error(expr.span, "texture() coordinate must be vec2"));
                }
                Ok((
                    Type::Vec4,
                    IrExpr::Sample {
                        sampler: sampler_index,
                        coord: Box::new(coord),
                    },
                ))
            }
            ExprKind::Call(name, arguments) => self.call(name, arguments, expr.span),
        }
    }

    fn is_local_path(&self, expr: &Expr) -> bool {
        match &expr.kind {
            ExprKind::Ident(name) => self.find_binding(name).is_some(),
            ExprKind::Member(inner, _) | ExprKind::Index(inner, _) => self.is_local_path(inner),
            _ => false,
        }
    }

    fn place_from_expr(&mut self, expr: &Expr) -> Result<Place, GlslError> {
        match &expr.kind {
            ExprKind::Ident(name) => {
                let Some(info) = self.find_binding(name) else {
                    return Err(self.error(expr.span, "unknown identifier"));
                };
                match info.storage {
                    Storage::Scalar(ty) => Ok(Place::Direct {
                        index: info.local_index,
                        ty,
                    }),
                    Storage::Array { base, elem, len } => Ok(Place::Array { base, elem, len }),
                    Storage::Struct { base, def } => Ok(Place::Struct { base, def }),
                }
            }
            ExprKind::Member(inner, field) => {
                let place = self.place_from_expr(inner)?;
                let Place::Struct { base, def } = place else {
                    return Err(self.error(expr.span, "field selection requires a struct value"));
                };
                let Some(index) = self.structs[def]
                    .fields
                    .iter()
                    .position(|(name, _)| name == field)
                else {
                    return Err(self.error(expr.span, "unknown struct field"));
                };
                let ty = self.structs[def].fields[index].1;
                Ok(Place::Direct {
                    index: base + index as u16,
                    ty,
                })
            }
            ExprKind::Index(inner, index) => {
                let place = self.place_from_expr(inner)?;
                let Place::Array { base, elem, len } = place else {
                    return Err(self.error(expr.span, "indexing requires an array value"));
                };
                let index = self.index_expression(index)?;
                if let Some(constant) = self.const_index(&index) {
                    if constant < 0 || constant as u32 >= len {
                        return Err(self.error(expr.span, "array index is out of range"));
                    }
                    return Ok(Place::Direct {
                        index: base + constant as u16,
                        ty: elem,
                    });
                }
                Ok(Place::Dynamic {
                    base,
                    stride: 1,
                    len,
                    ty: elem,
                    index,
                })
            }
            _ => Err(self.error(expr.span, "expression is not an assignable place")),
        }
    }

    fn swizzle(
        &self,
        span: Span,
        source: Type,
        inner: IrExpr,
        name: &str,
    ) -> Result<(Type, IrExpr), GlslError> {
        let Some(swizzle) = parse_swizzle(name) else {
            return Err(self.error(span, "invalid swizzle selector"));
        };
        let available = source.components();
        if swizzle
            .components
            .iter()
            .take(swizzle.len as usize)
            .any(|&component| component as usize >= available)
        {
            return Err(self.error(span, "swizzle component is out of range"));
        }
        let result = swizzle
            .result_type(source)
            .ok_or_else(|| self.error(span, "invalid swizzle"))?;
        Ok((result, IrExpr::Swizzle(Box::new(inner), swizzle)))
    }

    fn identifier(&mut self, name: &str, span: Span) -> Result<(Type, IrExpr), GlslError> {
        if let Some(info) = self.find_binding(name) {
            match info.storage {
                Storage::Scalar(ty) => {
                    return Ok((ty, IrExpr::Local(info.local_index)));
                }
                Storage::Array { .. } | Storage::Struct { .. } => {
                    return Err(self.error(
                        span,
                        "arrays and structs must be indexed or have a field selected",
                    ));
                }
            }
        }
        if let Some(index) = self.uniform_index(name) {
            let ty = self.unit.uniforms[index].ty;
            return Ok((ty, IrExpr::Uniform(index as u16)));
        }
        if let Some(index) = self.input_index(name) {
            let ty = self.unit.inputs[index].ty;
            if self.stage == ShaderStage::Vertex {
                let location = attribute_location(name, ty).unwrap_or(0);
                return Ok((ty, IrExpr::Attribute(location, ty)));
            }
            return Ok((ty, IrExpr::Varying(index as u8, ty)));
        }
        if name == "gl_FragCoord" {
            if self.stage != ShaderStage::Fragment {
                return Err(
                    self.error(span, "`gl_FragCoord` is only available in fragment shaders")
                );
            }
            return Ok((Type::Vec4, IrExpr::FragCoord));
        }
        if name == "gl_Position" {
            return Err(self.error(span, "`gl_Position` is write-only in the vertex shader"));
        }
        Err(self.error(span, "unknown identifier"))
    }

    fn call(
        &mut self,
        name: &str,
        arguments: &[Expr],
        span: Span,
    ) -> Result<(Type, IrExpr), GlslError> {
        if let Some(op) = BuiltinFn::from_name(name) {
            let mut compiled = Vec::with_capacity(arguments.len());
            let mut types = Vec::with_capacity(arguments.len());
            for argument in arguments {
                let (ty, expr) = self.expression(argument)?;
                types.push(ty);
                compiled.push(expr);
            }
            let result = self.builtin_type(op, &types, span)?;
            return Ok((result, IrExpr::Builtin(op, compiled)));
        }
        let Some(function) = self
            .signatures
            .iter()
            .position(|signature| signature.name == name)
        else {
            return Err(self.error(span, "unknown function"));
        };
        let signature = &self.signatures[function];
        if arguments.len() != signature.params.len() {
            return Err(self.error(span, "function argument count does not match"));
        }
        let Some(return_ty) = signature.return_ty else {
            return Err(self.error(
                span,
                "void function calls are not supported; use a return value",
            ));
        };
        let expected = signature.params.clone();
        let mut compiled = Vec::with_capacity(arguments.len());
        for (argument, expected) in arguments.iter().zip(expected) {
            let (ty, expr) = self.expression(argument)?;
            if ty != expected {
                return Err(self.error(argument.span, "function argument type does not match"));
            }
            compiled.push(expr);
        }
        if let Some(active) = self.active_functions.last() {
            if !self.call_edges[*active].contains(&function) {
                self.call_edges[*active].push(function);
            }
        }
        Ok((
            return_ty,
            IrExpr::Call {
                function: function as u16,
                arguments: compiled,
            },
        ))
    }

    fn builtin_type(&self, op: BuiltinFn, types: &[Type], span: Span) -> Result<Type, GlslError> {
        let float_like = |ty: Type| ty.is_float_based() && !ty.is_matrix();
        let require = |expected: usize| -> Result<(), GlslError> {
            if types.len() != expected {
                Err(self.error(span, "wrong number of arguments for this built-in"))
            } else {
                Ok(())
            }
        };
        match op {
            BuiltinFn::Abs
            | BuiltinFn::Floor
            | BuiltinFn::Ceil
            | BuiltinFn::Fract
            | BuiltinFn::Sqrt => {
                require(1)?;
                if !float_like(types[0]) {
                    return Err(self.error(span, "built-in expects a float scalar or vector"));
                }
                Ok(types[0])
            }
            BuiltinFn::Min | BuiltinFn::Max | BuiltinFn::Pow => {
                require(2)?;
                if types[0] != types[1] || !float_like(types[0]) {
                    return Err(self.error(span, "built-in operands must have the same float type"));
                }
                Ok(types[0])
            }
            BuiltinFn::Clamp => {
                require(3)?;
                if types[0] != types[1] || types[0] != types[2] || !float_like(types[0]) {
                    return Err(self.error(span, "clamp operands must have the same float type"));
                }
                Ok(types[0])
            }
            BuiltinFn::Mix => {
                require(3)?;
                if types[0] != types[1] || !float_like(types[0]) {
                    return Err(self.error(span, "mix values must have the same float type"));
                }
                if types[2] != Type::Float && types[2] != types[0] {
                    return Err(
                        self.error(span, "mix factor must be float or match the value type")
                    );
                }
                Ok(types[0])
            }
            BuiltinFn::Step => {
                require(2)?;
                if types[0] == Type::Float && float_like(types[1]) {
                    return Ok(types[1]);
                }
                if types[0] != types[1] || !float_like(types[0]) {
                    return Err(self.error(
                        span,
                        "step operands must be float or a float edge with a vector",
                    ));
                }
                Ok(types[0])
            }
            BuiltinFn::SmoothStep => {
                require(3)?;
                if types[0] != Type::Float || types[1] != Type::Float || !float_like(types[2]) {
                    return Err(self.error(span, "smoothstep edges must be float"));
                }
                Ok(types[2])
            }
            BuiltinFn::Dot => {
                require(2)?;
                if types[0] != types[1] || !types[0].is_float_vector() {
                    return Err(self.error(span, "dot expects two matching float vectors"));
                }
                Ok(Type::Float)
            }
            BuiltinFn::Length => {
                require(1)?;
                if !types[0].is_float_vector() {
                    return Err(self.error(span, "length expects a float vector"));
                }
                Ok(Type::Float)
            }
            BuiltinFn::Normalize => {
                require(1)?;
                if !types[0].is_float_vector() {
                    return Err(self.error(span, "normalize expects a float vector"));
                }
                Ok(types[0])
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn binary(
        &self,
        op: BinOp,
        left_ty: Type,
        left: IrExpr,
        right_ty: Type,
        right: IrExpr,
        span: Span,
    ) -> Result<(Type, IrExpr), GlslError> {
        if op.is_comparison() {
            if left_ty == right_ty {
                let scalar_ok =
                    left_ty.is_float_scalar() || left_ty.is_int_scalar() || left_ty == Type::Bool;
                let aggregate_ok = matches!(op, BinOp::Eq | BinOp::Ne)
                    && (left_ty.is_vector() || left_ty.is_matrix());
                if scalar_ok || aggregate_ok {
                    return Ok((
                        Type::Bool,
                        IrExpr::Binary(op, Box::new(left), Box::new(right)),
                    ));
                }
            }
            return Err(self.error(span, "comparison operands have incompatible types"));
        }

        if left_ty.is_matrix() && right_ty == matrix_vector(left_ty) && op == BinOp::Mul {
            return Ok((
                right_ty,
                IrExpr::MatrixMul {
                    ty: left_ty,
                    matrix: Box::new(left),
                    vector: Box::new(right),
                },
            ));
        }
        if left_ty.is_matrix()
            && right_ty.is_matrix()
            && left_ty == right_ty
            && (matches!(op, BinOp::Add | BinOp::Sub) || (op == BinOp::Mul && left_ty == right_ty))
        {
            return Ok((left_ty, IrExpr::Binary(op, Box::new(left), Box::new(right))));
        }
        if left_ty.is_matrix() && right_ty == Type::Float && matches!(op, BinOp::Mul | BinOp::Div) {
            return Ok((left_ty, IrExpr::Binary(op, Box::new(left), Box::new(right))));
        }
        if left_ty == Type::Float && right_ty.is_matrix() && op == BinOp::Mul {
            return Ok((
                right_ty,
                IrExpr::Binary(op, Box::new(left), Box::new(right)),
            ));
        }
        if left_ty == right_ty
            && (left_ty.is_float_vector()
                || left_ty.is_int_vector()
                || left_ty.is_float_scalar()
                || left_ty.is_int_scalar())
        {
            return Ok((left_ty, IrExpr::Binary(op, Box::new(left), Box::new(right))));
        }
        if left_ty == Type::Float && right_ty.is_float_vector() {
            let lowered = broadcast(left, right, op, right_ty, true);
            return Ok((right_ty, lowered));
        }
        if left_ty.is_float_vector() && right_ty == Type::Float {
            let lowered = broadcast(right, left, op, left_ty, false);
            return Ok((left_ty, lowered));
        }
        if left_ty == Type::Int && right_ty.is_int_vector() {
            let lowered = broadcast(left, right, op, right_ty, true);
            return Ok((right_ty, lowered));
        }
        if left_ty.is_int_vector() && right_ty == Type::Int {
            let lowered = broadcast(right, left, op, left_ty, false);
            return Ok((left_ty, lowered));
        }
        Err(self.error(span, "unsupported operand types for this operator"))
    }

    fn constructor(
        &self,
        ty: Type,
        arguments: &[(Type, IrExpr)],
        span: Span,
    ) -> Result<(), GlslError> {
        if ty == Type::Sampler2D {
            return Err(self.error(span, "sampler types cannot be constructed"));
        }
        if arguments.is_empty() {
            return Err(self.error(span, "constructors require at least one argument"));
        }
        match ty {
            Type::Float | Type::Int | Type::Bool => {
                if arguments.len() != 1 {
                    return Err(self.error(span, "scalar constructors take exactly one argument"));
                }
                if arguments[0].0.is_matrix() || arguments[0].0 == Type::Sampler2D {
                    return Err(self.error(span, "cannot convert this argument type"));
                }
                Ok(())
            }
            Type::Vec2 | Type::Vec3 | Type::Vec4 => {
                let wanted = ty.components();
                if arguments.len() == 1 && arguments[0].0 == Type::Float {
                    return Ok(());
                }
                let mut total = 0usize;
                for (argument_ty, _) in arguments {
                    if !(argument_ty.is_float_scalar() || argument_ty.is_float_vector()) {
                        return Err(self.error(
                            span,
                            "float vector constructors accept float scalars and vectors only",
                        ));
                    }
                    total += argument_ty.components();
                }
                if total != wanted {
                    return Err(self.error(
                        span,
                        "vector constructor argument count does not match the target type",
                    ));
                }
                Ok(())
            }
            Type::Ivec2 | Type::Ivec3 | Type::Ivec4 => {
                let wanted = ty.components();
                if arguments.len() == 1
                    && matches!(arguments[0].0, Type::Int | Type::Float | Type::Bool)
                {
                    return Ok(());
                }
                let mut total = 0usize;
                for (argument_ty, _) in arguments {
                    let valid = argument_ty.is_int_scalar()
                        || argument_ty.is_float_scalar()
                        || *argument_ty == Type::Bool
                        || argument_ty.is_int_vector();
                    if !valid {
                        return Err(self.error(
                            span,
                            "integer vector constructors accept int, float, bool, ivec and bvec components",
                        ));
                    }
                    total += argument_ty.components();
                }
                if total != wanted {
                    return Err(self.error(
                        span,
                        "vector constructor argument count does not match the target type",
                    ));
                }
                Ok(())
            }
            Type::Bvec2 | Type::Bvec3 | Type::Bvec4 => {
                let wanted = ty.components();
                if arguments.len() == 1
                    && matches!(arguments[0].0, Type::Bool | Type::Int | Type::Float)
                {
                    return Ok(());
                }
                let mut total = 0usize;
                for (argument_ty, _) in arguments {
                    let valid = *argument_ty == Type::Bool
                        || argument_ty.is_int_scalar()
                        || argument_ty.is_float_scalar()
                        || argument_ty.is_bool_vector()
                        || argument_ty.is_int_vector();
                    if !valid {
                        return Err(self.error(
                            span,
                            "boolean vector constructors accept bool, int, float, bvec and ivec components",
                        ));
                    }
                    total += argument_ty.components();
                }
                if total != wanted {
                    return Err(self.error(
                        span,
                        "vector constructor argument count does not match the target type",
                    ));
                }
                Ok(())
            }
            Type::Mat2 | Type::Mat3 | Type::Mat4 => {
                let wanted = ty.components();
                if arguments.len() == 1 && arguments[0].0 == ty {
                    return Ok(());
                }
                if arguments.len() == 1 && arguments[0].0.is_scalar() {
                    return Ok(());
                }
                let mut total = 0usize;
                for (argument_ty, _) in arguments {
                    if *argument_ty == Type::Sampler2D {
                        return Err(self.error(span, "cannot build a matrix from a sampler"));
                    }
                    if !(argument_ty.is_float_based() || argument_ty.is_int_scalar()) {
                        return Err(self.error(span, "matrix components must be float values"));
                    }
                    total += argument_ty.components();
                }
                if total != wanted {
                    return Err(self.error(span, "matrix constructor needs n*n scalar components"));
                }
                Ok(())
            }
            Type::Sampler2D => unreachable!(),
        }
    }

    fn const_eval(&self, expr: &IrExpr, span: Span) -> Result<Value, GlslError> {
        let known: Vec<Option<Value>> = self.local_infos.iter().map(|local| local.known).collect();
        const_eval(expr, &known)
            .ok_or_else(|| self.error(span, "initializer must be a constant expression"))
    }
}

fn matrix_vector(ty: Type) -> Type {
    match ty {
        Type::Mat2 => Type::Vec2,
        Type::Mat3 => Type::Vec3,
        _ => Type::Vec4,
    }
}

/// Lower `scalar op vector` (or the reverse) into per-component binary
/// operations joined by an explicit vector constructor.
fn broadcast(
    scalar: IrExpr,
    vector: IrExpr,
    op: BinOp,
    vector_ty: Type,
    scalar_on_left: bool,
) -> IrExpr {
    let mut components = Vec::with_capacity(vector_ty.components());
    for component in 0..vector_ty.components() as u8 {
        let swizzle = Swizzle {
            components: [component, 0, 0, 0],
            len: 1,
        };
        let selected = IrExpr::Swizzle(Box::new(vector.clone()), swizzle);
        let (left, right) = if scalar_on_left {
            (scalar.clone(), selected)
        } else {
            (selected, scalar.clone())
        };
        components.push(IrExpr::Binary(op, Box::new(left), Box::new(right)));
    }
    IrExpr::Construct(vector_ty, components)
}

/// Constant-fold a lowered expression. Only expressions that do not depend on
/// attributes, varyings, uniforms or texture data can succeed.
fn const_eval(expr: &IrExpr, known: &[Option<Value>]) -> Option<Value> {
    match expr {
        IrExpr::Const(value) => Some(*value),
        IrExpr::Local(index) => known.get(*index as usize).copied().flatten(),
        IrExpr::Unary(op, operand) => Some(eval_unary(*op, const_eval(operand, known)?)),
        IrExpr::Binary(op, left, right) => Some(eval_binary(
            *op,
            const_eval(left, known)?,
            const_eval(right, known)?,
        )),
        IrExpr::Logical { and, left, right } => {
            let left = const_eval(left, known)?.as_bool();
            if (*and && !left) || (!*and && left) {
                Some(Value::Bool(!*and))
            } else {
                Some(Value::Bool(const_eval(right, known)?.as_bool()))
            }
        }
        IrExpr::MatrixMul { ty, matrix, vector } => Some(matrix_mul_vector(
            *ty,
            const_eval(matrix, known)?,
            const_eval(vector, known)?,
        )),
        IrExpr::Swizzle(inner, swizzle) => {
            let value = const_eval(inner, known)?;
            let source_components = value.components();
            let source_int = value.int_components();
            let source_bool = value.bool_components();
            let result_ty = swizzle.result_type(value.ty())?;
            let mut floats = [0.0f32; 4];
            let mut ints = [0i32; 4];
            let mut bools = [false; 4];
            for index in 0..swizzle.len as usize {
                let source = swizzle.components[index] as usize;
                floats[index] = source_components[source];
                ints[index] = source_int[source];
                bools[index] = source_bool[source];
            }
            Some(match result_ty {
                Type::Int => Value::Int(ints[0]),
                Type::Ivec2 => Value::Ivec2([ints[0], ints[1]]),
                Type::Ivec3 => Value::Ivec3([ints[0], ints[1], ints[2]]),
                Type::Ivec4 => Value::Ivec4(ints),
                Type::Bool => Value::Bool(bools[0]),
                Type::Bvec2 => Value::Bvec2([bools[0], bools[1]]),
                Type::Bvec3 => Value::Bvec3([bools[0], bools[1], bools[2]]),
                Type::Bvec4 => Value::Bvec4(bools),
                _ => Value::from_components(result_ty, floats),
            })
        }
        IrExpr::Construct(ty, arguments) => {
            let mut values = Vec::with_capacity(arguments.len());
            for argument in arguments {
                values.push(const_eval(argument, known)?);
            }
            construct_value(*ty, &values)
        }
        IrExpr::Builtin(op, arguments) => {
            let mut values = Vec::with_capacity(arguments.len());
            for argument in arguments {
                values.push(const_eval(argument, known)?);
            }
            Some(eval_builtin(*op, &values))
        }
        IrExpr::Attribute(..)
        | IrExpr::Varying(..)
        | IrExpr::Uniform(_)
        | IrExpr::LocalIndex { .. }
        | IrExpr::FragCoord
        | IrExpr::Sample { .. }
        | IrExpr::Call { .. } => None,
    }
}

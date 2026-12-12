//! Recursive-descent parser for the GLSL subset.
//!
//! The grammar is documented in `docs/gles-glsl.md`. Parsing only builds
//! syntax; type rules and stage rules live in `compile.rs`.

use alloc::boxed::Box;
use alloc::string::String;
use alloc::vec::Vec;

use super::ast::{
    AstType, ConstDecl, Declarator, Expr, ExprKind, FunctionDecl, GlobalDecl, LValue, LValueKind,
    Param, Span, Stmt, StructDecl, SwitchCase, TranslationUnit,
};
use super::error::GlslError;
use super::lexer::{Lexer, Token, TokenKind};
use super::types::{BinOp, ShaderStage, Swizzle, Type, UnOp};

pub(crate) fn parse(source: &str, stage: ShaderStage) -> Result<TranslationUnit, GlslError> {
    let tokens = Lexer::new(source, stage).tokenize()?;
    Parser {
        tokens,
        index: 0,
        stage,
        struct_names: Vec::new(),
    }
    .translation_unit()
}

struct Parser {
    tokens: Vec<Token>,
    index: usize,
    stage: ShaderStage,
    struct_names: Vec<String>,
}

impl Parser {
    fn peek(&self) -> &Token {
        &self.tokens[self.index.min(self.tokens.len() - 1)]
    }

    fn peek_kind(&self) -> &TokenKind {
        &self.peek().kind
    }

    fn peek_ahead(&self, ahead: usize) -> Option<&TokenKind> {
        self.tokens.get(self.index + ahead).map(|token| &token.kind)
    }

    fn advance(&mut self) -> Token {
        let token = self.peek().clone();
        if self.index + 1 < self.tokens.len() {
            self.index += 1;
        }
        token
    }

    fn span(&self) -> Span {
        Span {
            line: self.peek().line,
            column: self.peek().column,
        }
    }

    fn error(&self, message: &str) -> GlslError {
        let token = self.peek();
        GlslError::new(self.stage, token.line, token.column, message)
    }

    fn error_at(&self, span: Span, message: &str) -> GlslError {
        GlslError::new(self.stage, span.line, span.column, message)
    }

    fn eat(&mut self, kind: &TokenKind) -> bool {
        if core::mem::discriminant(self.peek_kind()) == core::mem::discriminant(kind) {
            self.advance();
            true
        } else {
            false
        }
    }

    fn expect(&mut self, kind: &TokenKind, message: &str) -> Result<Token, GlslError> {
        if core::mem::discriminant(self.peek_kind()) == core::mem::discriminant(kind) {
            Ok(self.advance())
        } else {
            Err(self.error(message))
        }
    }

    fn expect_ident(&mut self, message: &str) -> Result<(String, Span), GlslError> {
        let span = self.span();
        match self.peek_kind() {
            TokenKind::Ident(name) => {
                let name = name.clone();
                self.advance();
                Ok((name, span))
            }
            _ => Err(self.error(message)),
        }
    }

    fn is_ident(&self, expected: &str) -> bool {
        matches!(self.peek_kind(), TokenKind::Ident(name) if name == expected)
    }

    fn struct_index(&self, name: &str) -> Option<usize> {
        self.struct_names.iter().position(|entry| entry == name)
    }

    fn is_type_start(&self) -> bool {
        match self.peek_kind() {
            TokenKind::Ident(name) => {
                Type::from_name(name).is_some() || self.struct_index(name).is_some()
            }
            _ => false,
        }
    }

    fn translation_unit(&mut self) -> Result<TranslationUnit, GlslError> {
        let mut unit = TranslationUnit::default();
        if matches!(self.peek_kind(), TokenKind::Version) {
            self.advance();
        }
        loop {
            if matches!(self.peek_kind(), TokenKind::Eof) {
                break;
            }
            if self.is_ident("precision") {
                self.advance();
                self.precision_statement()?;
                continue;
            }
            if self.is_ident("struct") {
                let decl = self.struct_declaration()?;
                if self.struct_index(&decl.name).is_some() {
                    return Err(self.error_at(decl.span, "duplicate struct declaration"));
                }
                unit.structs.push(decl.clone());
                self.struct_names.push(decl.name);
                continue;
            }
            if self.is_ident("uniform") {
                self.advance();
                if matches!(self.peek_kind(), TokenKind::Ident(name) if self.struct_index(name).is_some())
                {
                    return Err(self.error("uniform blocks and struct uniforms are not supported"));
                }
                if matches!(self.peek_ahead(1), Some(TokenKind::LBrace)) {
                    return Err(self.error("uniform blocks are not supported"));
                }
                let ty = self.type_specifier()?;
                loop {
                    let (name, span) = self.expect_ident("expected a uniform name")?;
                    if self.eat(&TokenKind::Assign) {
                        return Err(self.error("uniform initializers are not supported"));
                    }
                    if self.eat(&TokenKind::LBracket) {
                        return Err(self.error("uniform arrays are not supported"));
                    }
                    unit.uniforms.push(GlobalDecl { ty, name, span });
                    if !self.eat(&TokenKind::Comma) {
                        break;
                    }
                }
                self.expect(&TokenKind::Semi, "expected `;` after uniform declaration")?;
                continue;
            }
            if self.is_ident("const") {
                self.advance();
                let ty = self.type_specifier()?;
                loop {
                    let (name, span) = self.expect_ident("expected a constant name")?;
                    if self.eat(&TokenKind::LBracket) {
                        return Err(self.error("global constant arrays are not supported"));
                    }
                    self.expect(
                        &TokenKind::Assign,
                        "global constants require an initializer",
                    )?;
                    let init = self.expression()?;
                    unit.consts.push(ConstDecl {
                        ty,
                        name,
                        init,
                        span,
                    });
                    if !self.eat(&TokenKind::Comma) {
                        break;
                    }
                }
                self.expect(&TokenKind::Semi, "expected `;` after constant declaration")?;
                continue;
            }
            if self.is_ident("in") || self.is_ident("out") {
                let is_in = self.is_ident("in");
                self.advance();
                let ty = self.type_specifier()?;
                loop {
                    let (name, span) = self.expect_ident("expected an interface variable name")?;
                    if self.eat(&TokenKind::Assign) {
                        return Err(self.error("interface variables cannot have initializers"));
                    }
                    if self.eat(&TokenKind::LBracket) {
                        return Err(self.error("interface arrays are not supported"));
                    }
                    let decl = GlobalDecl { ty, name, span };
                    if is_in {
                        unit.inputs.push(decl);
                    } else {
                        unit.outputs.push(decl);
                    }
                    if !self.eat(&TokenKind::Comma) {
                        break;
                    }
                }
                self.expect(&TokenKind::Semi, "expected `;` after interface declaration")?;
                continue;
            }
            // Function definition, including `void main()`.
            let start = self.span();
            let return_ty = if self.is_ident("void") {
                self.advance();
                None
            } else if self.is_type_start() {
                Some(self.type_specifier_ast()?)
            } else {
                return Err(self.error(
                    "unsupported top-level declaration; expected precision, struct, in/out, uniform, const or a function definition",
                ));
            };
            let (name, name_span) = self.expect_ident("expected a function name")?;
            self.expect(&TokenKind::LParen, "expected `(` after the function name")?;
            let mut params = Vec::new();
            if !matches!(self.peek_kind(), TokenKind::RParen) {
                loop {
                    let param_ty = self.type_specifier_ast()?;
                    let (param_name, param_span) =
                        self.expect_ident("expected a parameter name")?;
                    params.push(Param {
                        name: param_name,
                        ty: param_ty,
                        span: param_span,
                    });
                    if !self.eat(&TokenKind::Comma) {
                        break;
                    }
                }
            }
            self.expect(&TokenKind::RParen, "expected `)` after parameters")?;
            if name == "main" {
                if return_ty.is_some() {
                    return Err(self.error_at(name_span, "`main` must return void"));
                }
                if !params.is_empty() {
                    return Err(self.error_at(name_span, "`main` takes no parameters"));
                }
                if unit.main_span.is_some() {
                    return Err(self.error_at(name_span, "duplicate `main` definition"));
                }
                unit.main_span = Some(name_span);
                unit.main = self.block()?;
            } else {
                let body = self.block()?;
                unit.functions.push(FunctionDecl {
                    name,
                    return_ty,
                    params,
                    body,
                    span: start,
                });
            }
        }
        if unit.main_span.is_none() {
            let span = self.span();
            return Err(self.error_at(span, "missing `void main()`"));
        }
        Ok(unit)
    }

    fn precision_statement(&mut self) -> Result<(), GlslError> {
        if !matches!(
            self.peek_kind(),
            TokenKind::Ident(name) if name == "highp" || name == "mediump" || name == "lowp"
        ) {
            return Err(self.error("expected a precision qualifier"));
        }
        self.advance();
        let (name, span) = self.expect_ident("expected a precision type")?;
        if Type::from_name(&name).is_none() {
            return Err(self.error_at(span, "unknown precision type"));
        }
        self.expect(&TokenKind::Semi, "expected `;` after precision statement")
            .map(|_| ())
    }

    fn type_specifier(&mut self) -> Result<Type, GlslError> {
        let (name, span) = self.expect_ident("expected a type name")?;
        Type::from_name(&name).ok_or_else(|| {
            self.error_at(
                span,
                "unsupported type; expected float, int, bool, vec2/3/4, ivec2/3/4, bvec2/3/4, mat2/3/4 or sampler2D",
            )
        })
    }

    fn type_specifier_ast(&mut self) -> Result<AstType, GlslError> {
        let (name, span) = self.expect_ident("expected a type name")?;
        let mut ty = if let Some(ty) = Type::from_name(&name) {
            AstType::Scalar(ty)
        } else if self.struct_names.iter().any(|entry| entry == &name) {
            AstType::Struct(name)
        } else {
            return Err(self.error_at(
                span,
                "unsupported type; expected a built-in type or a previously declared struct",
            ));
        };
        while self.eat(&TokenKind::LBracket) {
            let size = self.array_size()?;
            ty = AstType::Array(Box::new(ty), size);
        }
        Ok(ty)
    }

    fn array_size(&mut self) -> Result<u32, GlslError> {
        let span = self.span();
        let value = match self.peek_kind().clone() {
            TokenKind::Int(value) if value > 0 => {
                self.advance();
                value as u32
            }
            _ => return Err(self.error_at(span, "array size must be a positive integer literal")),
        };
        self.expect(&TokenKind::RBracket, "expected `]` after array size")?;
        Ok(value)
    }

    fn struct_declaration(&mut self) -> Result<StructDecl, GlslError> {
        let span = self.span();
        self.advance(); // struct
        let (name, _) = self.expect_ident("expected a struct name")?;
        self.expect(&TokenKind::LBrace, "expected `{` after the struct name")?;
        let mut fields = Vec::new();
        loop {
            if self.eat(&TokenKind::RBrace) {
                break;
            }
            if matches!(self.peek_kind(), TokenKind::Eof) {
                return Err(self.error("unterminated struct declaration"));
            }
            let field_ty = self.type_specifier()?;
            loop {
                let (field_name, _) = self.expect_ident("expected a field name")?;
                if self.eat(&TokenKind::LBracket) {
                    return Err(self.error("struct array fields are not supported"));
                }
                if fields.iter().any(|(entry, _)| entry == &field_name) {
                    return Err(self.error("duplicate struct field"));
                }
                fields.push((field_name, field_ty));
                if !self.eat(&TokenKind::Comma) {
                    break;
                }
            }
            self.expect(&TokenKind::Semi, "expected `;` after a struct field")?;
        }
        self.expect(
            &TokenKind::Semi,
            "expected `;` after the struct declaration",
        )?;
        if fields.is_empty() {
            return Err(self.error_at(span, "struct declarations need at least one field"));
        }
        Ok(StructDecl { name, fields, span })
    }

    fn block(&mut self) -> Result<Vec<Stmt>, GlslError> {
        self.expect(&TokenKind::LBrace, "expected `{`")?;
        let mut statements = Vec::new();
        loop {
            if self.eat(&TokenKind::RBrace) {
                break;
            }
            if matches!(self.peek_kind(), TokenKind::Eof) {
                return Err(self.error("unterminated block"));
            }
            statements.push(self.statement()?);
        }
        Ok(statements)
    }

    fn branch(&mut self) -> Result<Vec<Stmt>, GlslError> {
        if matches!(self.peek_kind(), TokenKind::LBrace) {
            self.block()
        } else {
            Ok(alloc::vec![self.statement()?])
        }
    }

    fn statement(&mut self) -> Result<Stmt, GlslError> {
        let span = self.span();
        if matches!(self.peek_kind(), TokenKind::LBrace) {
            return Ok(Stmt::Block(self.block()?));
        }
        if self.is_ident("if") {
            self.advance();
            self.expect(&TokenKind::LParen, "expected `(` after `if`")?;
            let condition = self.expression()?;
            self.expect(&TokenKind::RParen, "expected `)` after the if condition")?;
            let then_branch = self.branch()?;
            let else_branch = if self.is_ident("else") {
                self.advance();
                self.branch()?
            } else {
                Vec::new()
            };
            return Ok(Stmt::If {
                condition,
                then_branch,
                else_branch,
                span,
            });
        }
        if self.is_ident("for") {
            return self.for_statement(span);
        }
        if self.is_ident("while") {
            self.advance();
            self.expect(&TokenKind::LParen, "expected `(` after `while`")?;
            let condition = self.expression()?;
            self.expect(&TokenKind::RParen, "expected `)` after the while condition")?;
            let body = self.branch()?;
            return Ok(Stmt::While {
                condition,
                body,
                span,
            });
        }
        if self.is_ident("switch") {
            return self.switch_statement(span);
        }
        if self.is_ident("break") {
            self.advance();
            self.expect(&TokenKind::Semi, "expected `;` after `break`")?;
            return Ok(Stmt::Break { span });
        }
        if self.is_ident("continue") {
            self.advance();
            self.expect(&TokenKind::Semi, "expected `;` after `continue`")?;
            return Ok(Stmt::Continue { span });
        }
        if self.is_ident("return") {
            self.advance();
            let value = if matches!(self.peek_kind(), TokenKind::Semi) {
                None
            } else {
                Some(self.expression()?)
            };
            self.expect(&TokenKind::Semi, "expected `;` after return")?;
            return Ok(Stmt::Return { value, span });
        }
        if self.is_ident("discard") {
            self.advance();
            self.expect(&TokenKind::Semi, "expected `;` after `discard`")?;
            return Ok(Stmt::Discard { span });
        }
        if self.is_ident("const") {
            self.advance();
            let ty = self.type_specifier_ast()?;
            let declarators = self.declarators()?;
            self.expect(&TokenKind::Semi, "expected `;` after declaration")?;
            return Ok(Stmt::Decl {
                ty,
                is_const: true,
                declarators,
                span,
            });
        }
        if self.is_type_start() {
            let ty = self.type_specifier_ast()?;
            let declarators = self.declarators()?;
            self.expect(&TokenKind::Semi, "expected `;` after declaration")?;
            return Ok(Stmt::Decl {
                ty,
                is_const: false,
                declarators,
                span,
            });
        }
        if matches!(self.peek_kind(), TokenKind::Ident(_)) {
            let checkpoint = self.index;
            let target = self.lvalue()?;
            if self.eat(&TokenKind::Assign) {
                let value = self.expression()?;
                self.expect(&TokenKind::Semi, "expected `;` after assignment")?;
                return Ok(Stmt::Assign {
                    target,
                    value,
                    span,
                });
            }
            self.index = checkpoint;
        }
        Err(self.error(
            "unsupported statement; expected a declaration, assignment, if, loop, switch, return, break, continue or discard",
        ))
    }

    fn for_statement(&mut self, span: Span) -> Result<Stmt, GlslError> {
        self.advance(); // for
        self.expect(&TokenKind::LParen, "expected `(` after `for`")?;
        let mut init = Vec::new();
        if !self.eat(&TokenKind::Semi) {
            let init_span = self.span();
            if self.is_type_start() {
                let ty = self.type_specifier_ast()?;
                let declarators = self.declarators()?;
                init.push(Stmt::Decl {
                    ty,
                    is_const: false,
                    declarators,
                    span: init_span,
                });
            } else {
                let target = self.lvalue()?;
                self.expect(&TokenKind::Assign, "expected `=` in the for initializer")?;
                let value = self.expression()?;
                init.push(Stmt::Assign {
                    target,
                    value,
                    span: init_span,
                });
            }
            self.expect(&TokenKind::Semi, "expected `;` after the for initializer")?;
        }
        let condition = if matches!(self.peek_kind(), TokenKind::Semi) {
            None
        } else {
            Some(self.expression()?)
        };
        self.expect(&TokenKind::Semi, "expected `;` after the for condition")?;
        let mut step = Vec::new();
        if !matches!(self.peek_kind(), TokenKind::RParen) {
            let step_span = self.span();
            let target = self.lvalue()?;
            self.expect(&TokenKind::Assign, "expected `=` in the for step")?;
            let value = self.expression()?;
            step.push(Stmt::Assign {
                target,
                value,
                span: step_span,
            });
        }
        self.expect(&TokenKind::RParen, "expected `)` after the for header")?;
        let body = self.branch()?;
        Ok(Stmt::For {
            init,
            condition,
            step,
            body,
            span,
        })
    }

    fn switch_statement(&mut self, span: Span) -> Result<Stmt, GlslError> {
        self.advance(); // switch
        self.expect(&TokenKind::LParen, "expected `(` after `switch`")?;
        let selector = self.expression()?;
        self.expect(&TokenKind::RParen, "expected `)` after the switch selector")?;
        self.expect(&TokenKind::LBrace, "expected `{` after the switch selector")?;
        let mut cases: Vec<SwitchCase> = Vec::new();
        loop {
            if self.eat(&TokenKind::RBrace) {
                break;
            }
            if matches!(self.peek_kind(), TokenKind::Eof) {
                return Err(self.error("unterminated switch statement"));
            }
            let case_span = self.span();
            if self.is_ident("case") {
                self.advance();
                let label = self.expression()?;
                self.expect(&TokenKind::Colon, "expected `:` after a case label")?;
                cases.push(SwitchCase {
                    label: Some(label),
                    statements: Vec::new(),
                    span: case_span,
                });
            } else if self.is_ident("default") {
                self.advance();
                self.expect(&TokenKind::Colon, "expected `:` after `default`")?;
                if cases.iter().any(|case| case.label.is_none()) {
                    return Err(self.error_at(case_span, "duplicate `default` label"));
                }
                cases.push(SwitchCase {
                    label: None,
                    statements: Vec::new(),
                    span: case_span,
                });
            } else {
                let Some(case) = cases.last_mut() else {
                    return Err(self.error("statements must follow a case or default label"));
                };
                case.statements.push(self.statement()?);
            }
        }
        Ok(Stmt::Switch {
            selector,
            cases,
            span,
        })
    }

    fn lvalue(&mut self) -> Result<LValue, GlslError> {
        let (name, span) = self.expect_ident("expected a variable name")?;
        let mut value = LValue {
            span,
            kind: LValueKind::Ident(name),
        };
        loop {
            if self.eat(&TokenKind::Dot) {
                let (field, field_span) = self.expect_ident("expected a field name after `.`")?;
                value = LValue {
                    span: field_span,
                    kind: LValueKind::Field(Box::new(value), field),
                };
            } else if self.eat(&TokenKind::LBracket) {
                let index = self.expression()?;
                self.expect(&TokenKind::RBracket, "expected `]` after an index")?;
                value = LValue {
                    span,
                    kind: LValueKind::Index(Box::new(value), Box::new(index)),
                };
            } else {
                break;
            }
        }
        Ok(value)
    }

    fn declarators(&mut self) -> Result<Vec<Declarator>, GlslError> {
        let mut declarators = Vec::new();
        loop {
            let (name, span) = self.expect_ident("expected a variable name")?;
            let mut array_len = None;
            if self.eat(&TokenKind::LBracket) {
                array_len = Some(self.array_size()?);
            }
            let init = if self.eat(&TokenKind::Assign) {
                Some(self.expression()?)
            } else {
                None
            };
            declarators.push(Declarator {
                name,
                array_len,
                init,
                span,
            });
            if !self.eat(&TokenKind::Comma) {
                break;
            }
        }
        Ok(declarators)
    }

    fn expression(&mut self) -> Result<Expr, GlslError> {
        self.logical_or()
    }

    fn logical_or(&mut self) -> Result<Expr, GlslError> {
        let mut left = self.logical_and()?;
        while matches!(self.peek_kind(), TokenKind::OrOr) {
            let span = self.span();
            self.advance();
            let right = self.logical_and()?;
            left = Expr {
                span,
                kind: ExprKind::Logical {
                    and: false,
                    left: Box::new(left),
                    right: Box::new(right),
                },
            };
        }
        Ok(left)
    }

    fn logical_and(&mut self) -> Result<Expr, GlslError> {
        let mut left = self.comparison()?;
        while matches!(self.peek_kind(), TokenKind::AndAnd) {
            let span = self.span();
            self.advance();
            let right = self.comparison()?;
            left = Expr {
                span,
                kind: ExprKind::Logical {
                    and: true,
                    left: Box::new(left),
                    right: Box::new(right),
                },
            };
        }
        Ok(left)
    }

    fn comparison(&mut self) -> Result<Expr, GlslError> {
        let mut left = self.additive()?;
        loop {
            let op = match self.peek_kind() {
                TokenKind::Lt => BinOp::Lt,
                TokenKind::Le => BinOp::Le,
                TokenKind::Gt => BinOp::Gt,
                TokenKind::Ge => BinOp::Ge,
                TokenKind::EqEq => BinOp::Eq,
                TokenKind::NotEq => BinOp::Ne,
                _ => break,
            };
            let span = self.span();
            self.advance();
            let right = self.additive()?;
            left = Expr {
                span,
                kind: ExprKind::Binary(op, Box::new(left), Box::new(right)),
            };
        }
        Ok(left)
    }

    fn additive(&mut self) -> Result<Expr, GlslError> {
        let mut left = self.multiplicative()?;
        loop {
            let op = match self.peek_kind() {
                TokenKind::Plus => BinOp::Add,
                TokenKind::Minus => BinOp::Sub,
                _ => break,
            };
            let span = self.span();
            self.advance();
            let right = self.multiplicative()?;
            left = Expr {
                span,
                kind: ExprKind::Binary(op, Box::new(left), Box::new(right)),
            };
        }
        Ok(left)
    }

    fn multiplicative(&mut self) -> Result<Expr, GlslError> {
        let mut left = self.unary()?;
        loop {
            let op = match self.peek_kind() {
                TokenKind::Star => BinOp::Mul,
                TokenKind::Slash => BinOp::Div,
                _ => break,
            };
            let span = self.span();
            self.advance();
            let right = self.unary()?;
            left = Expr {
                span,
                kind: ExprKind::Binary(op, Box::new(left), Box::new(right)),
            };
        }
        Ok(left)
    }

    fn unary(&mut self) -> Result<Expr, GlslError> {
        let span = self.span();
        let op = match self.peek_kind() {
            TokenKind::Minus => Some(UnOp::Neg),
            TokenKind::Plus => None,
            TokenKind::Not => Some(UnOp::Not),
            _ => return self.postfix(),
        };
        self.advance();
        let operand = self.unary()?;
        match op {
            Some(op) => Ok(Expr {
                span,
                kind: ExprKind::Unary(op, Box::new(operand)),
            }),
            // Unary plus is accepted and is a no-op.
            None => Ok(operand),
        }
    }

    fn postfix(&mut self) -> Result<Expr, GlslError> {
        let mut expr = self.primary()?;
        loop {
            if self.eat(&TokenKind::Dot) {
                let span = self.span();
                let (name, _) = self.expect_ident("expected a member after `.`")?;
                expr = Expr {
                    span,
                    kind: ExprKind::Member(Box::new(expr), name),
                };
            } else if self.eat(&TokenKind::LBracket) {
                let span = self.span();
                let index = self.expression()?;
                self.expect(&TokenKind::RBracket, "expected `]` after an index")?;
                expr = Expr {
                    span,
                    kind: ExprKind::Index(Box::new(expr), Box::new(index)),
                };
            } else {
                break;
            }
        }
        Ok(expr)
    }

    fn arguments(&mut self) -> Result<Vec<Expr>, GlslError> {
        self.expect(&TokenKind::LParen, "expected `(`")?;
        let mut arguments = Vec::new();
        if !matches!(self.peek_kind(), TokenKind::RParen) {
            loop {
                arguments.push(self.expression()?);
                if !self.eat(&TokenKind::Comma) {
                    break;
                }
            }
        }
        self.expect(&TokenKind::RParen, "expected `)` after arguments")?;
        Ok(arguments)
    }

    fn primary(&mut self) -> Result<Expr, GlslError> {
        let span = self.span();
        match self.peek_kind().clone() {
            TokenKind::Float(value) => {
                self.advance();
                Ok(Expr {
                    span,
                    kind: ExprKind::Float(value),
                })
            }
            TokenKind::Int(value) => {
                self.advance();
                Ok(Expr {
                    span,
                    kind: ExprKind::Int(value),
                })
            }
            TokenKind::LParen => {
                self.advance();
                let expr = self.expression()?;
                self.expect(&TokenKind::RParen, "expected `)`")?;
                Ok(expr)
            }
            TokenKind::Ident(name) => {
                self.advance();
                if name == "true" || name == "false" {
                    return Ok(Expr {
                        span,
                        kind: ExprKind::Bool(name == "true"),
                    });
                }
                if matches!(self.peek_kind(), TokenKind::LParen) {
                    let arguments = self.arguments()?;
                    if name == "texture" {
                        if arguments.len() != 2 {
                            return Err(self.error_at(
                                span,
                                "texture() takes a sampler and a vec2 coordinate",
                            ));
                        }
                        let mut arguments = arguments;
                        let coord = arguments.pop().unwrap_or_else(|| self.dummy_expr(span));
                        let sampler = arguments.pop().unwrap_or_else(|| self.dummy_expr(span));
                        return Ok(Expr {
                            span,
                            kind: ExprKind::Texture(Box::new(sampler), Box::new(coord)),
                        });
                    }
                    if let Some(ty) = Type::from_name(&name) {
                        if ty == Type::Sampler2D {
                            return Err(self.error_at(span, "sampler types cannot be constructed"));
                        }
                        return Ok(Expr {
                            span,
                            kind: ExprKind::Construct(ty, arguments),
                        });
                    }
                    if self.struct_index(&name).is_some() {
                        return Ok(Expr {
                            span,
                            kind: ExprKind::StructConstruct(name, arguments),
                        });
                    }
                    return Ok(Expr {
                        span,
                        kind: ExprKind::Call(name, arguments),
                    });
                }
                if matches!(self.peek_kind(), TokenKind::LBracket)
                    && (Type::from_name(&name).is_some() || self.struct_index(&name).is_some())
                {
                    let base = if let Some(ty) = Type::from_name(&name) {
                        AstType::Scalar(ty)
                    } else {
                        AstType::Struct(name)
                    };
                    self.advance();
                    let size = self.array_size()?;
                    let arguments = self.arguments()?;
                    return Ok(Expr {
                        span,
                        kind: ExprKind::ArrayConstruct(base, size, arguments),
                    });
                }
                Ok(Expr {
                    span,
                    kind: ExprKind::Ident(name),
                })
            }
            _ => Err(self.error("expected an expression")),
        }
    }

    fn dummy_expr(&self, span: Span) -> Expr {
        Expr {
            span,
            kind: ExprKind::Float(0.0),
        }
    }
}

/// Parse one selector of a swizzle (used after confirming the source is a
/// vector). Returns `None` for a non-swizzle member name.
pub(crate) fn parse_swizzle(name: &str) -> Option<Swizzle> {
    let bytes = name.as_bytes();
    if bytes.is_empty() || bytes.len() > 4 {
        return None;
    }
    let mut components = [0u8; 4];
    let mut seen_xyzw = false;
    let mut seen_rgba = false;
    for (index, byte) in bytes.iter().enumerate() {
        let component = match byte {
            b'x' => {
                seen_xyzw = true;
                0
            }
            b'y' => {
                seen_xyzw = true;
                1
            }
            b'z' => {
                seen_xyzw = true;
                2
            }
            b'w' => {
                seen_xyzw = true;
                3
            }
            b'r' => {
                seen_rgba = true;
                0
            }
            b'g' => {
                seen_rgba = true;
                1
            }
            b'b' => {
                seen_rgba = true;
                2
            }
            b'a' => {
                seen_rgba = true;
                3
            }
            _ => return None,
        };
        if seen_xyzw && seen_rgba {
            return None;
        }
        components[index] = component;
    }
    Some(Swizzle {
        components,
        len: bytes.len() as u8,
    })
}

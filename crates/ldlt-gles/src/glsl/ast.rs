//! Typed syntax tree for the restricted GLSL subset.

use alloc::boxed::Box;
use alloc::string::String;
use alloc::vec::Vec;

use super::types::{BinOp, Type, UnOp};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Span {
    pub(crate) line: u32,
    pub(crate) column: u32,
}

/// A declaration type as written. Arrays and structs are resolved by the
/// compiler into flattened local storage; only scalar/vector/matrix types
/// survive into the runtime IR.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum AstType {
    Scalar(Type),
    Struct(String),
    Array(Box<AstType>, u32),
}

impl AstType {
    pub(crate) fn base(&self) -> &AstType {
        match self {
            AstType::Array(inner, _) => inner.base(),
            other => other,
        }
    }

    pub(crate) fn as_scalar(&self) -> Option<Type> {
        match self.base() {
            AstType::Scalar(ty) => Some(*ty),
            _ => None,
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) struct Expr {
    pub(crate) span: Span,
    pub(crate) kind: ExprKind,
}

#[derive(Debug, Clone)]
pub(crate) enum ExprKind {
    Float(f32),
    Int(i32),
    Bool(bool),
    Ident(String),
    Unary(UnOp, Box<Expr>),
    Binary(BinOp, Box<Expr>, Box<Expr>),
    Logical {
        and: bool,
        left: Box<Expr>,
        right: Box<Expr>,
    },
    /// `.name`; the compiler decides whether it is a swizzle or struct field.
    Member(Box<Expr>, String),
    Index(Box<Expr>, Box<Expr>),
    Construct(Type, Vec<Expr>),
    StructConstruct(String, Vec<Expr>),
    ArrayConstruct(AstType, u32, Vec<Expr>),
    Texture(Box<Expr>, Box<Expr>),
    Call(String, Vec<Expr>),
}

#[derive(Debug, Clone)]
pub(crate) struct Declarator {
    pub(crate) name: String,
    pub(crate) array_len: Option<u32>,
    pub(crate) init: Option<Expr>,
    pub(crate) span: Span,
}

#[derive(Debug, Clone)]
pub(crate) struct LValue {
    pub(crate) span: Span,
    pub(crate) kind: LValueKind,
}

#[derive(Debug, Clone)]
pub(crate) enum LValueKind {
    Ident(String),
    Index(Box<LValue>, Box<Expr>),
    Field(Box<LValue>, String),
}

#[derive(Debug, Clone)]
pub(crate) struct SwitchCase {
    /// `None` is the `default` label.
    pub(crate) label: Option<Expr>,
    pub(crate) statements: Vec<Stmt>,
    pub(crate) span: Span,
}

#[derive(Debug, Clone)]
pub(crate) enum Stmt {
    Decl {
        ty: AstType,
        is_const: bool,
        declarators: Vec<Declarator>,
        span: Span,
    },
    Assign {
        target: LValue,
        value: Expr,
        span: Span,
    },
    If {
        condition: Expr,
        then_branch: Vec<Stmt>,
        else_branch: Vec<Stmt>,
        span: Span,
    },
    For {
        init: Vec<Stmt>,
        condition: Option<Expr>,
        step: Vec<Stmt>,
        body: Vec<Stmt>,
        span: Span,
    },
    While {
        condition: Expr,
        body: Vec<Stmt>,
        span: Span,
    },
    Switch {
        selector: Expr,
        cases: Vec<SwitchCase>,
        span: Span,
    },
    Break {
        span: Span,
    },
    Continue {
        span: Span,
    },
    Return {
        value: Option<Expr>,
        span: Span,
    },
    Discard {
        span: Span,
    },
    Block(Vec<Stmt>),
}

#[derive(Debug, Clone)]
pub(crate) struct GlobalDecl {
    pub(crate) ty: Type,
    pub(crate) name: String,
    pub(crate) span: Span,
}

#[derive(Debug, Clone)]
pub(crate) struct ConstDecl {
    pub(crate) ty: Type,
    pub(crate) name: String,
    pub(crate) init: Expr,
    pub(crate) span: Span,
}

#[derive(Debug, Clone)]
pub(crate) struct StructDecl {
    pub(crate) name: String,
    pub(crate) fields: Vec<(String, Type)>,
    pub(crate) span: Span,
}

#[derive(Debug, Clone)]
pub(crate) struct Param {
    pub(crate) name: String,
    pub(crate) ty: AstType,
    pub(crate) span: Span,
}

#[derive(Debug, Clone)]
pub(crate) struct FunctionDecl {
    pub(crate) name: String,
    pub(crate) return_ty: Option<AstType>,
    pub(crate) params: Vec<Param>,
    pub(crate) body: Vec<Stmt>,
    pub(crate) span: Span,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct TranslationUnit {
    pub(crate) inputs: Vec<GlobalDecl>,
    pub(crate) outputs: Vec<GlobalDecl>,
    pub(crate) uniforms: Vec<GlobalDecl>,
    pub(crate) consts: Vec<ConstDecl>,
    pub(crate) structs: Vec<StructDecl>,
    pub(crate) functions: Vec<FunctionDecl>,
    pub(crate) main: Vec<Stmt>,
    pub(crate) main_span: Option<Span>,
}

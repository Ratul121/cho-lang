//! Type system, C-ABI struct layout, defer (`shesh`) lowering & semantic checker for cho-lang.

use std::collections::HashMap;

use crate::ast::*;
use crate::diag::{Diagnostic, Span};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Type {
    I8,
    I16,
    I32,
    I64,
    U8,
    U16,
    U32,
    U64,
    Usize,
    Bool,
    Void,
    NullPtr,
    Str,
    Pointer(Box<Type>),
    Array { elem: Box<Type>, len: usize },
    Struct(String),
    Enum(String),
}

impl Type {
    pub fn is_integer(&self) -> bool {
        matches!(
            self,
            Type::I8
                | Type::I16
                | Type::I32
                | Type::I64
                | Type::U8
                | Type::U16
                | Type::U32
                | Type::U64
                | Type::Usize
                | Type::Enum(_)
        )
    }

    pub fn is_signed_int(&self) -> bool {
        matches!(self, Type::I8 | Type::I16 | Type::I32 | Type::I64 | Type::Enum(_))
    }

    pub fn is_pointer(&self) -> bool {
        matches!(self, Type::Pointer(_) | Type::NullPtr | Type::Str)
    }

    pub fn is_aggregate(&self) -> bool {
        matches!(self, Type::Struct(_) | Type::Array { .. })
    }

    pub fn size_bytes_with(&self, structs: &HashMap<String, StructLayout>) -> usize {
        match self {
            Type::I8 | Type::U8 | Type::Bool => 1,
            Type::I16 | Type::U16 => 2,
            Type::I32 | Type::U32 => 4,
            Type::I64
            | Type::U64
            | Type::Usize
            | Type::Enum(_)
            | Type::Pointer(_)
            | Type::NullPtr
            | Type::Str => 8,
            Type::Void => 0,
            Type::Array { elem, len } => elem.size_bytes_with(structs) * (*len),
            Type::Struct(name) => structs.get(name).map(|s| s.size).unwrap_or(0),
        }
    }

    pub fn align_bytes_with(&self, structs: &HashMap<String, StructLayout>) -> usize {
        match self {
            Type::I8 | Type::U8 | Type::Bool => 1,
            Type::I16 | Type::U16 => 2,
            Type::I32 | Type::U32 => 4,
            Type::I64
            | Type::U64
            | Type::Usize
            | Type::Enum(_)
            | Type::Pointer(_)
            | Type::NullPtr
            | Type::Str => 8,
            Type::Void => 1,
            Type::Array { elem, .. } => elem.align_bytes_with(structs),
            Type::Struct(name) => structs.get(name).map(|s| s.align).unwrap_or(1),
        }
    }

    /// Scalar size helper for non-aggregate types.
    pub fn size_bytes(&self) -> usize {
        match self {
            Type::I8 | Type::U8 | Type::Bool => 1,
            Type::I16 | Type::U16 => 2,
            Type::I32 | Type::U32 => 4,
            Type::I64
            | Type::U64
            | Type::Usize
            | Type::Enum(_)
            | Type::Pointer(_)
            | Type::NullPtr
            | Type::Str => 8,
            Type::Void => 0,
            Type::Array { .. } | Type::Struct(_) => 8,
        }
    }

    pub fn mangle_key(&self) -> String {
        match self {
            Type::Pointer(inner) => format!("p_{}", inner.mangle_key()),
            Type::Array { elem, len } => format!("a{}_{}", len, elem.mangle_key()),
            other => other.display_name(),
        }
    }

    pub fn display_name(&self) -> String {
        match self {
            Type::I8 => "i8".into(),
            Type::I16 => "i16".into(),
            Type::I32 => "i32".into(),
            Type::I64 => "i64".into(),
            Type::U8 => "u8".into(),
            Type::U16 => "u16".into(),
            Type::U32 => "u32".into(),
            Type::U64 => "u64".into(),
            Type::Usize => "usize".into(),
            Type::Bool => "bool".into(),
            Type::Void | Type::NullPtr => "nai".into(),
            Type::Str => "str".into(),
            Type::Pointer(inner) => format!("*{}", inner.display_name()),
            Type::Array { elem, len } => format!("[{}; {}]", elem.display_name(), len),
            Type::Struct(name) | Type::Enum(name) => name.clone(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct FieldLayout {
    pub name: String,
    pub ty: Type,
    pub offset: usize,
}

#[derive(Debug, Clone)]
pub struct StructLayout {
    pub name: String,
    pub fields: Vec<FieldLayout>,
    pub size: usize,
    pub align: usize,
}

impl StructLayout {
    pub fn field(&self, name: &str) -> Option<&FieldLayout> {
        self.fields.iter().find(|f| f.name == name)
    }
}

#[derive(Debug, Clone)]
pub struct LocalInfo {
    pub offset: i32,
    pub ty: Type,
    pub addr_taken: bool,
}

#[derive(Debug, Clone)]
pub struct TypedProgram {
    pub structs: HashMap<String, StructLayout>,
    pub externs: Vec<TypedExtern>,
    pub functions: Vec<TypedFunction>,
}

#[derive(Debug, Clone)]
pub struct TypedExtern {
    pub name: String,
    pub link_name: String,
    pub params: Vec<Type>,
    pub variadic: bool,
    pub ret_type: Type,
}

#[derive(Debug, Clone)]
pub struct TypedFunction {
    pub name: String,
    pub params: Vec<(usize, Type)>,
    pub ret_type: Type,
    pub returns_struct: bool,
    pub locals: Vec<LocalInfo>,
    pub frame_size: usize,
    pub stmts: Vec<TypedStmt>,
}

#[derive(Debug, Clone)]
pub enum TypedStmt {
    VarDecl {
        local: usize,
        value: TypedExpr,
    },
    Assign {
        local: usize,
        value: TypedExpr,
    },
    ZeroLocal {
        local: usize,
        size: usize,
    },
    ZeroMem {
        addr: TypedExpr,
        size: usize,
    },
    CopyMem {
        dst_addr: TypedExpr,
        src_addr: TypedExpr,
        size: usize,
    },
    StorePtr {
        addr: TypedExpr,
        value: TypedExpr,
        elem_ty: Type,
    },
    If {
        cond: TypedExpr,
        then_stmts: Vec<TypedStmt>,
        else_stmts: Option<Vec<TypedStmt>>,
    },
    While {
        cond: TypedExpr,
        body: Vec<TypedStmt>,
    },
    Loop {
        body: Vec<TypedStmt>,
    },
    Break,
    Continue,
    Block(Vec<TypedStmt>),
    Return(Option<TypedExpr>),
    Expr(TypedExpr),
}

#[derive(Debug, Clone)]
pub struct TypedExpr {
    pub kind: TypedExprKind,
    pub ty: Type,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub enum TypedExprKind {
    IntLit(i64),
    BoolLit(bool),
    StringLit(String),
    NullPtr,
    TargetOs,
    StrConcat {
        lhs: Box<TypedExpr>,
        rhs: Box<TypedExpr>,
    },
    StrEq {
        lhs: Box<TypedExpr>,
        rhs: Box<TypedExpr>,
        negated: bool,
    },
    PrintVal {
        expr: Box<TypedExpr>,
        newline: bool,
    },
    Var(usize),
    AddrOfLocal(usize),
    AddrOfFunc(String),
    AtomicAdd {
        ptr: Box<TypedExpr>,
        delta: Box<TypedExpr>,
    },
    Deref {
        ptr: Box<TypedExpr>,
        elem_ty: Type,
    },
    PtrOffset {
        ptr: Box<TypedExpr>,
        index: Box<TypedExpr>,
        elem_size: usize,
        subtract: bool,
    },
    ByteOffset {
        base: Box<TypedExpr>,
        offset: usize,
    },
    Cast {
        expr: Box<TypedExpr>,
        target_ty: Type,
    },
    Call {
        callee: String,
        args: Vec<TypedExpr>,
        is_extern: bool,
        is_variadic: bool,
    },
    Unary {
        op: UnaryOp,
        expr: Box<TypedExpr>,
    },
    Binary {
        op: BinaryOp,
        lhs: Box<TypedExpr>,
        rhs: Box<TypedExpr>,
    },
}

#[derive(Debug, Clone)]
struct VarInfo {
    local: usize,
    ty: Type,
    mutable: bool,
}

#[derive(Debug, Clone)]
struct FnSig {
    params: Vec<Type>,
    ret_type: Type,
    returns_struct: bool,
}

pub fn check(program: &Program) -> Result<TypedProgram, Vec<Diagnostic>> {
    let mut checker = TypeChecker {
        errors: Vec::new(),
        structs: HashMap::new(),
        enums: HashMap::new(),
        functions: HashMap::new(),
        generic_fns: HashMap::new(),
        specialized_fns: HashMap::new(),
        specialized_out: Vec::new(),
        extern_fns: HashMap::new(),
        scopes: Vec::new(),
        locals: Vec::new(),
        local_bytes: 0,
        defer_scopes: Vec::new(),
        loop_scope_depths: Vec::new(),
        sret_local: None,
        cur_ret_type: Type::Void,
        infer_ret_type: None,
    };
    let typed = checker.check_program(program);
    if checker.errors.is_empty() {
        Ok(typed)
    } else {
        Err(checker.errors)
    }
}

struct TypeChecker {
    errors: Vec<Diagnostic>,
    structs: HashMap<String, StructLayout>,
    enums: HashMap<String, HashMap<String, i64>>,
    functions: HashMap<String, FnSig>,
    generic_fns: HashMap<String, Function>,
    specialized_fns: HashMap<String, FnSig>,
    specialized_out: Vec<TypedFunction>,
    extern_fns: HashMap<String, (Vec<Type>, bool, Type, String)>,
    scopes: Vec<HashMap<String, VarInfo>>,
    locals: Vec<LocalInfo>,
    local_bytes: usize,
    defer_scopes: Vec<Vec<Vec<TypedStmt>>>,
    loop_scope_depths: Vec<usize>,
    sret_local: Option<usize>,
    cur_ret_type: Type,
    infer_ret_type: Option<Option<Type>>,
}

impl TypeChecker {
    fn push_scope(&mut self) {
        self.scopes.push(HashMap::new());
        self.defer_scopes.push(Vec::new());
    }

    fn pop_scope(&mut self) -> Vec<Vec<TypedStmt>> {
        self.scopes.pop();
        self.defer_scopes.pop().unwrap_or_default()
    }

    fn alloc_local(&mut self, ty: Type, addr_taken: bool) -> usize {
        let size = ty.size_bytes_with(&self.structs).max(8);
        let align = ty.align_bytes_with(&self.structs).max(8);
        let start = align_up(self.local_bytes, align) + size;
        self.local_bytes = start;
        let offset = -(start as i32);
        let id = self.locals.len();
        self.locals.push(LocalInfo {
            offset,
            ty,
            addr_taken: addr_taken || size > 8,
        });
        id
    }

    fn define_var(&mut self, name: String, ty: Type, mutable: bool) -> usize {
        let is_agg = ty.is_aggregate();
        let local = self.alloc_local(ty.clone(), is_agg);
        if let Some(scope) = self.scopes.last_mut() {
            scope.insert(
                name,
                VarInfo {
                    local,
                    ty,
                    mutable,
                },
            );
        }
        local
    }

    fn lookup_var(&self, name: &str) -> Option<&VarInfo> {
        for scope in self.scopes.iter().rev() {
            if let Some(info) = scope.get(name) {
                return Some(info);
            }
        }
        None
    }

    fn collect_defers_from(&self, min_depth: usize) -> Vec<TypedStmt> {
        let mut out = Vec::new();
        for scope_defers in self.defer_scopes[min_depth..].iter().rev() {
            for deferred in scope_defers.iter().rev() {
                out.extend(deferred.iter().cloned());
            }
        }
        out
    }

    fn check_program(&mut self, program: &Program) -> TypedProgram {
        // Pass 0a: register enum names & variants
        for item in &program.items {
            if let Item::Enum(en) = item {
                if self.enums.contains_key(&en.name) {
                    self.errors.push(Diagnostic::error(
                        "E0200",
                        Some(en.name_span),
                        format!("'{}' enum agei declare korso!", en.name),
                        format!("duplicate enum '{}'", en.name),
                    ));
                    continue;
                }
                let mut variants = HashMap::new();
                let mut next_val = 0i64;
                for v in &en.variants {
                    let val = v.value.unwrap_or(next_val);
                    variants.insert(v.name.clone(), val);
                    next_val = val + 1;
                }
                self.enums.insert(en.name.clone(), variants);
            }
        }

        // Pass 0b: register struct names (placeholder so self-referential `*Node` works!)
        let mut struct_defs = Vec::new();
        for item in &program.items {
            if let Item::Struct(st) = item {
                if self.structs.contains_key(&st.name) || self.enums.contains_key(&st.name) {
                    self.errors.push(Diagnostic::error(
                        "E0200",
                        Some(st.name_span),
                        format!("'{}' type agei declare korso!", st.name),
                        format!("duplicate type '{}'", st.name),
                    ));
                    continue;
                }
                self.structs.insert(
                    st.name.clone(),
                    StructLayout {
                        name: st.name.clone(),
                        fields: Vec::new(),
                        size: 0,
                        align: 1,
                    },
                );
                struct_defs.push(st);
            }
        }

        // Pass 0c: compute struct field layouts (handles nested value structs cleanly)
        for _ in 0..struct_defs.len().max(1) {
            for st in &struct_defs {
                let mut cur = 0usize;
                let mut max_align = 1usize;
                let mut fields = Vec::with_capacity(st.fields.len());
                for f in &st.fields {
                    let fty = self.resolve_type(&f.ty);
                    let falign = fty.align_bytes_with(&self.structs).max(1);
                    let fsize = fty.size_bytes_with(&self.structs);
                    cur = align_up(cur, falign);
                    fields.push(FieldLayout {
                        name: f.name.clone(),
                        ty: fty,
                        offset: cur,
                    });
                    cur += fsize;
                    max_align = max_align.max(falign);
                }
                let size = align_up(cur, max_align).max(0);
                self.structs.insert(
                    st.name.clone(),
                    StructLayout {
                        name: st.name.clone(),
                        fields,
                        size,
                        align: max_align,
                    },
                );
            }
        }

        // Pass 1: register all function & extern signatures
        let mut typed_externs = Vec::new();
        for item in &program.items {
            match item {
                Item::Function(func) => {
                    if self.functions.contains_key(&func.name)
                        || self.generic_fns.contains_key(&func.name)
                        || self.extern_fns.contains_key(&func.name)
                    {
                        self.errors.push(Diagnostic::error(
                            "E0200",
                            Some(func.name_span),
                            format!("'{}' namer function agei ekbar lekhso!", func.name),
                            format!("duplicate function declaration '{}'", func.name),
                        ));
                        continue;
                    }
                    let has_untyped_param = func.params.iter().any(|p| p.ty.is_none());
                    if has_untyped_param {
                        self.generic_fns.insert(func.name.clone(), func.clone());
                        continue;
                    }
                    let param_types: Vec<Type> = func
                        .params
                        .iter()
                        .map(|p| self.resolve_type(p.ty.as_ref().unwrap()))
                        .collect();
                    let ret_type = func
                        .ret_type
                        .as_ref()
                        .map(|t| self.resolve_type(t))
                        .unwrap_or_else(|| {
                            if func.name == "shuru" {
                                Type::I32
                            } else {
                                Type::Void
                            }
                        });
                    let returns_struct = matches!(ret_type, Type::Struct(_));
                    self.functions.insert(
                        func.name.clone(),
                        FnSig {
                            params: param_types,
                            ret_type,
                            returns_struct,
                        },
                    );
                }
                Item::ExternFunction(ext) => {
                    // Allow user/stdlib declarations of `dekhao` to be superseded by the smart built-in
                    if matches!(ext.name.as_str(), "dekhao" | "দেখাও") {
                        continue;
                    }
                    if self.functions.contains_key(&ext.name)
                        || self.extern_fns.contains_key(&ext.name)
                    {
                        self.errors.push(Diagnostic::error(
                            "E0200",
                            Some(ext.name_span),
                            format!("'{}' namer function agei ekbar lekhso!", ext.name),
                            format!("duplicate function declaration '{}'", ext.name),
                        ));
                        continue;
                    }
                    let param_types: Vec<Type> = ext
                        .params
                        .iter()
                        .map(|p| self.resolve_type(p.ty.as_ref().unwrap()))
                        .collect();
                    let ret_type = ext
                        .ret_type
                        .as_ref()
                        .map(|t| self.resolve_type(t))
                        .unwrap_or(Type::Void);
                    self.extern_fns.insert(
                        ext.name.clone(),
                        (
                            param_types.clone(),
                            ext.variadic,
                            ret_type.clone(),
                            ext.link_name.clone(),
                        ),
                    );
                    typed_externs.push(TypedExtern {
                        name: ext.name.clone(),
                        link_name: ext.link_name.clone(),
                        params: param_types,
                        variadic: ext.variadic,
                        ret_type,
                    });
                }
                Item::Import { .. } | Item::Link { .. } | Item::Struct(_) | Item::Enum(_) => {}
            }
        }

        // Check entry point `shuru`
        match self.functions.get("shuru") {
            None => {
                self.errors.push(
                    Diagnostic::error(
                        "E0205",
                        None,
                        "'kaj shuru()' function ta koi? Program shuru korbo kemne?",
                        "missing entry point function 'shuru'",
                    )
                    .with_hint("Add `kaj shuru() -> i32 { dao 0 }`"),
                );
            }
            Some(sig) => {
                if !sig.params.is_empty() {
                    self.errors.push(Diagnostic::error(
                        "E0206",
                        None,
                        "'shuru()' function e ekhon kono parameter deya jabe na.",
                        "'shuru' entry point must not take parameters",
                    ));
                }
                if !matches!(sig.ret_type, Type::I32 | Type::I64 | Type::Void) {
                    self.errors.push(Diagnostic::error(
                        "E0207",
                        None,
                        format!(
                            "'shuru()' er return type 'i32', 'i64' ba 'nai' hote hobe, '{}' noy!",
                            sig.ret_type.display_name()
                        ),
                        format!(
                            "invalid return type '{}' for 'shuru'",
                            sig.ret_type.display_name()
                        ),
                    ));
                }
            }
        }

        // Pass 2: check concrete function bodies
        let mut typed_functions = Vec::new();
        for item in &program.items {
            let Item::Function(func) = item else {
                continue;
            };
            if self.generic_fns.contains_key(&func.name) {
                continue;
            }
            let sig = self
                .functions
                .get(&func.name)
                .cloned()
                .unwrap_or(FnSig {
                    params: Vec::new(),
                    ret_type: Type::Void,
                    returns_struct: false,
                });

            self.scopes.clear();
            self.locals.clear();
            self.local_bytes = 0;
            self.defer_scopes.clear();
            self.loop_scope_depths.clear();
            self.cur_ret_type = sig.ret_type.clone();
            self.infer_ret_type = None;
            self.sret_local = None;
            self.push_scope();

            let mut typed_params = Vec::new();
            if sig.returns_struct {
                let sret_ty = Type::Pointer(Box::new(sig.ret_type.clone()));
                let sret_id = self.alloc_local(sret_ty.clone(), false);
                self.sret_local = Some(sret_id);
                typed_params.push((sret_id, sret_ty));
            }

            for (param, ty) in func.params.iter().zip(sig.params.into_iter()) {
                let local = self.define_var(param.name.clone(), ty.clone(), false);
                typed_params.push((local, ty));
            }

            let mut stmts = self.check_stmts(&func.body.stmts, &sig.ret_type);
            let root_defers = self.pop_scope();
            if !stmts_always_terminate(&stmts) {
                for deferred in root_defers.into_iter().rev() {
                    stmts.extend(deferred);
                }
            }

            let frame_size = align_up(self.local_bytes, 16);
            let locals = std::mem::take(&mut self.locals);

            typed_functions.push(TypedFunction {
                name: func.name.clone(),
                params: typed_params,
                ret_type: sig.ret_type,
                returns_struct: sig.returns_struct,
                locals,
                frame_size,
                stmts,
            });
        }

        // Append any specialized polymorphic functions instantiated during Pass 2
        typed_functions.extend(std::mem::take(&mut self.specialized_out));

        TypedProgram {
            structs: self.structs.clone(),
            externs: typed_externs,
            functions: typed_functions,
        }
    }

    fn specialize_generic(&mut self, func: &Function, arg_types: &[Type], call_span: Span) -> (String, Type, bool) {
        let spec_name = format!(
            "{}__{}",
            func.name,
            arg_types
                .iter()
                .map(|t| t.mangle_key())
                .collect::<Vec<_>>()
                .join("__")
        );
        if let Some(sig) = self.specialized_fns.get(&spec_name).cloned() {
            return (spec_name, sig.ret_type, sig.returns_struct);
        }

        if arg_types.len() != func.params.len() {
            self.errors.push(Diagnostic::error(
                "E0311",
                Some(call_span),
                format!(
                    "'{}' e {} ta argument lagbe, tumi {} ta diso!",
                    func.name,
                    func.params.len(),
                    arg_types.len()
                ),
                format!(
                    "function '{}' expects {} argument(s), found {}",
                    func.name,
                    func.params.len(),
                    arg_types.len()
                ),
            ));
            return (spec_name, Type::I64, false);
        }

        // Save caller state & pre-register provisional signature for recursive calls
        let explicit_ret = func.ret_type.as_ref().map(|t| self.resolve_type(t));
        let provisional_params: Vec<(String, Type)> = func
            .params
            .iter()
            .zip(arg_types.iter())
            .map(|(p, t)| (p.name.clone(), t.clone()))
            .collect();
        let provisional_ret = explicit_ret
            .clone()
            .unwrap_or_else(|| guess_provisional_ret(&func.body.stmts, &provisional_params));
        self.specialized_fns.insert(
            spec_name.clone(),
            FnSig {
                params: arg_types.to_vec(),
                ret_type: provisional_ret.clone(),
                returns_struct: matches!(provisional_ret, Type::Struct(_)),
            },
        );
        let saved_scopes = std::mem::take(&mut self.scopes);
        let saved_locals = std::mem::take(&mut self.locals);
        let saved_local_bytes = self.local_bytes;
        let saved_defers = std::mem::take(&mut self.defer_scopes);
        let saved_loops = std::mem::take(&mut self.loop_scope_depths);
        let saved_sret = self.sret_local.take();
        let saved_ret = std::mem::replace(&mut self.cur_ret_type, Type::Void);
        let saved_infer = self.infer_ret_type.take();

        self.local_bytes = 0;
        self.push_scope();

        let mut typed_params = Vec::new();
        for (p, aty) in func.params.iter().zip(arg_types.iter()) {
            let pty = match &p.ty {
                Some(te) => {
                    let resolved = self.resolve_type(te);
                    if !types_compatible(aty, &resolved) {
                        self.errors.push(Diagnostic::error(
                            "E0312",
                            Some(call_span),
                            format!(
                                "'{}' er parameter '{}' e '{}' lagbe, tumi '{}' diso!",
                                func.name,
                                p.name,
                                resolved.display_name(),
                                aty.display_name()
                            ),
                            format!(
                                "argument for '{}' expects '{}', found '{}'",
                                p.name,
                                resolved.display_name(),
                                aty.display_name()
                            ),
                        ));
                    }
                    resolved
                }
                None => aty.clone(),
            };
            let local = self.define_var(p.name.clone(), pty.clone(), false);
            typed_params.push((local, pty));
        }

        let target_ret = if let Some(ref er) = explicit_ret {
            self.cur_ret_type = er.clone();
            self.infer_ret_type = None;
            er.clone()
        } else {
            self.infer_ret_type = Some(None);
            Type::Void
        };

        let mut stmts = self.check_stmts(&func.body.stmts, &target_ret);
        let root_defers = self.pop_scope();
        if !stmts_always_terminate(&stmts) {
            for deferred in root_defers.into_iter().rev() {
                stmts.extend(deferred);
            }
        }

        let ret_type = explicit_ret.unwrap_or_else(|| {
            self.infer_ret_type
                .take()
                .flatten()
                .unwrap_or(Type::Void)
        });
        let frame_size = align_up(self.local_bytes, 16);
        let locals = std::mem::take(&mut self.locals);

        // Restore caller state
        self.scopes = saved_scopes;
        self.locals = saved_locals;
        self.local_bytes = saved_local_bytes;
        self.defer_scopes = saved_defers;
        self.loop_scope_depths = saved_loops;
        self.sret_local = saved_sret;
        self.cur_ret_type = saved_ret;
        self.infer_ret_type = saved_infer;

        self.specialized_fns.insert(
            spec_name.clone(),
            FnSig {
                params: arg_types.to_vec(),
                ret_type: ret_type.clone(),
                returns_struct: matches!(ret_type, Type::Struct(_)),
            },
        );
        self.specialized_out.push(TypedFunction {
            name: spec_name.clone(),
            params: typed_params,
            ret_type: ret_type.clone(),
            returns_struct: matches!(ret_type, Type::Struct(_)),
            locals,
            frame_size,
            stmts,
        });

        let is_struct = matches!(ret_type, Type::Struct(_));
        (spec_name, ret_type, is_struct)
    }

    fn resolve_type(&mut self, ty: &TypeExpr) -> Type {
        match &ty.kind {
            TypeExprKind::Named(name) => match name.as_str() {
                "i8" => Type::I8,
                "i16" => Type::I16,
                "i32" => Type::I32,
                "i64" => Type::I64,
                "u8" => Type::U8,
                "u16" => Type::U16,
                "u32" => Type::U32,
                "u64" => Type::U64,
                "usize" => Type::Usize,
                "num" => Type::I64,
                "bool" => Type::Bool,
                "nai" => Type::Void,
                "str" => Type::Str,
                "cstr" => Type::Pointer(Box::new(Type::U8)),
                other => {
                    if self.structs.contains_key(other) {
                        Type::Struct(other.to_string())
                    } else if self.enums.contains_key(other) {
                        Type::Enum(other.to_string())
                    } else {
                        self.errors.push(Diagnostic::error(
                            "E0301",
                            Some(ty.span),
                            format!("Ei '{}' type ta ki? Chini na to!", other),
                            format!("unknown type '{}'", other),
                        ));
                        Type::I64
                    }
                }
            },
            TypeExprKind::Pointer(inner) => Type::Pointer(Box::new(self.resolve_type(inner))),
            TypeExprKind::Array { elem, len } => Type::Array {
                elem: Box::new(self.resolve_type(elem)),
                len: *len,
            },
        }
    }

    fn check_block_scoped(&mut self, block: &Block, expected_ret: &Type) -> Vec<TypedStmt> {
        self.push_scope();
        let mut stmts = self.check_stmts(&block.stmts, expected_ret);
        let defers = self.pop_scope();
        if !defers.is_empty() && !stmts_always_terminate(&stmts) {
            for deferred in defers.into_iter().rev() {
                stmts.extend(deferred);
            }
        }
        stmts
    }

    fn is_zero_init_expr(expr: &Expr) -> bool {
        match &expr.kind {
            ExprKind::IntLit(0) | ExprKind::BoolLit(false) | ExprKind::NullLit => true,
            ExprKind::ArrayRepeat { value, .. } => Self::is_zero_init_expr(value),
            ExprKind::ArrayLit { elements } => elements.iter().all(Self::is_zero_init_expr),
            _ => false,
        }
    }

    fn infer_array_type(&mut self, expr: &Expr) -> Type {
        match &expr.kind {
            ExprKind::ArrayRepeat { value, count } => {
                let elem = self.infer_array_elem_type(value);
                Type::Array {
                    elem: Box::new(elem),
                    len: *count,
                }
            }
            ExprKind::ArrayLit { elements } => {
                let elem = elements
                    .first()
                    .map(|e| self.infer_array_elem_type(e))
                    .unwrap_or(Type::I64);
                Type::Array {
                    elem: Box::new(elem),
                    len: elements.len(),
                }
            }
            _ => Type::Array {
                elem: Box::new(Type::I64),
                len: 0,
            },
        }
    }

    fn infer_array_elem_type(&mut self, expr: &Expr) -> Type {
        match &expr.kind {
            ExprKind::ArrayLit { .. } | ExprKind::ArrayRepeat { .. } => self.infer_array_type(expr),
            ExprKind::StructLit { name, .. } => Type::Struct(name.clone()),
            ExprKind::StringLit(_) => Type::Str,
            ExprKind::BoolLit(_) => Type::Bool,
            ExprKind::IntLit(_) => Type::I64,
            _ => {
                let mut scratch = Vec::new();
                let ty = self.check_expr(expr, None, &mut scratch).ty;
                if matches!(ty, Type::Void) {
                    Type::I64
                } else {
                    ty
                }
            }
        }
    }

    fn emit_array_into_addr(
        &mut self,
        dst_addr: TypedExpr,
        expr: &Expr,
        elem_ty: &Type,
        out: &mut Vec<TypedStmt>,
    ) {
        let elem_size = elem_ty.size_bytes_with(&self.structs);
        match &expr.kind {
            ExprKind::ArrayLit { elements } => {
                for (i, el) in elements.iter().enumerate() {
                    let elem_addr = if i == 0 {
                        TypedExpr {
                            kind: dst_addr.kind.clone(),
                            ty: Type::Pointer(Box::new(elem_ty.clone())),
                            span: el.span,
                        }
                    } else {
                        TypedExpr {
                            kind: TypedExprKind::ByteOffset {
                                base: Box::new(dst_addr.clone()),
                                offset: i * elem_size,
                            },
                            ty: Type::Pointer(Box::new(elem_ty.clone())),
                            span: el.span,
                        }
                    };
                    match &el.kind {
                        ExprKind::ArrayLit { .. } | ExprKind::ArrayRepeat { .. } => {
                            let inner_elem = match elem_ty {
                                Type::Array { elem, .. } => elem.as_ref().clone(),
                                _ => Type::I64,
                            };
                            self.emit_array_into_addr(elem_addr, el, &inner_elem, out);
                        }
                        ExprKind::StructLit {
                            name: sname,
                            name_span: s_span,
                            fields,
                        } => {
                            self.emit_struct_lit_into_addr(
                                elem_addr, sname, *s_span, fields, out,
                            );
                        }
                        _ => {
                            let tval = self.check_expr(el, Some(elem_ty), out);
                            if elem_ty.is_aggregate() {
                                let src_addr = self.expr_to_addr(tval);
                                out.push(TypedStmt::CopyMem {
                                    dst_addr: elem_addr,
                                    src_addr,
                                    size: elem_size,
                                });
                            } else {
                                if !types_compatible(&tval.ty, elem_ty) {
                                    self.errors.push(Diagnostic::error(
                                        "E0304",
                                        Some(tval.span),
                                        format!(
                                            "Array er element type '{}', kintu tumi '{}' diso!",
                                            elem_ty.display_name(),
                                            tval.ty.display_name()
                                        ),
                                        format!(
                                            "mismatched array element type: expected '{}', found '{}'",
                                            elem_ty.display_name(),
                                            tval.ty.display_name()
                                        ),
                                    ));
                                }
                                out.push(TypedStmt::StorePtr {
                                    addr: elem_addr,
                                    value: tval,
                                    elem_ty: elem_ty.clone(),
                                });
                            }
                        }
                    }
                }
            }
            ExprKind::ArrayRepeat { value, count } => {
                let total_size = (*count) * elem_size;
                if Self::is_zero_init_expr(value) {
                    out.push(TypedStmt::ZeroMem {
                        addr: dst_addr,
                        size: total_size,
                    });
                    return;
                }
                // For non-zero repeat-fill, evaluate the fill value once into a temp local
                // (or materialize a nested array/struct into a temp), then loop 0..count.
                let is_nested = matches!(
                    &value.kind,
                    ExprKind::ArrayLit { .. }
                        | ExprKind::ArrayRepeat { .. }
                        | ExprKind::StructLit { .. }
                );
                let fill_local = if is_nested {
                    let tmp = self.alloc_local(elem_ty.clone(), true);
                    let tmp_addr = TypedExpr {
                        kind: TypedExprKind::AddrOfLocal(tmp),
                        ty: Type::Pointer(Box::new(elem_ty.clone())),
                        span: value.span,
                    };
                    match &value.kind {
                        ExprKind::StructLit {
                            name: sname,
                            name_span: s_span,
                            fields,
                        } => {
                            self.emit_struct_lit_into_addr(tmp_addr, sname, *s_span, fields, out);
                        }
                        _ => {
                            let inner_elem = match elem_ty {
                                Type::Array { elem, .. } => elem.as_ref().clone(),
                                _ => Type::I64,
                            };
                            self.emit_array_into_addr(tmp_addr, value, &inner_elem, out);
                        }
                    }
                    tmp
                } else {
                    let tval = self.check_expr(value, Some(elem_ty), out);
                    let tmp = self.alloc_local(elem_ty.clone(), true);
                    if elem_ty.is_aggregate() {
                        let tmp_addr = TypedExpr {
                            kind: TypedExprKind::AddrOfLocal(tmp),
                            ty: Type::Pointer(Box::new(elem_ty.clone())),
                            span: value.span,
                        };
                        let src_addr = self.expr_to_addr(tval);
                        out.push(TypedStmt::CopyMem {
                            dst_addr: tmp_addr,
                            src_addr,
                            size: elem_size,
                        });
                    } else {
                        if !types_compatible(&tval.ty, elem_ty) {
                            self.errors.push(Diagnostic::error(
                                "E0304",
                                Some(tval.span),
                                format!(
                                    "Array er element type '{}', kintu tumi '{}' diso!",
                                    elem_ty.display_name(),
                                    tval.ty.display_name()
                                ),
                                format!(
                                    "mismatched array element type: expected '{}', found '{}'",
                                    elem_ty.display_name(),
                                    tval.ty.display_name()
                                ),
                            ));
                        }
                        out.push(TypedStmt::VarDecl {
                            local: tmp,
                            value: tval,
                        });
                    }
                    tmp
                };

                let idx_local = self.alloc_local(Type::I64, true);
                out.push(TypedStmt::VarDecl {
                    local: idx_local,
                    value: TypedExpr {
                        kind: TypedExprKind::IntLit(0),
                        ty: Type::I64,
                        span: expr.span,
                    },
                });
                let cond = TypedExpr {
                    kind: TypedExprKind::Binary {
                        op: BinaryOp::Lt,
                        lhs: Box::new(TypedExpr {
                            kind: TypedExprKind::Var(idx_local),
                            ty: Type::I64,
                            span: expr.span,
                        }),
                        rhs: Box::new(TypedExpr {
                            kind: TypedExprKind::IntLit(*count as i64),
                            ty: Type::I64,
                            span: expr.span,
                        }),
                    },
                    ty: Type::Bool,
                    span: expr.span,
                };
                let elem_addr = TypedExpr {
                    kind: TypedExprKind::PtrOffset {
                        ptr: Box::new(dst_addr),
                        index: Box::new(TypedExpr {
                            kind: TypedExprKind::Var(idx_local),
                            ty: Type::I64,
                            span: expr.span,
                        }),
                        elem_size,
                        subtract: false,
                    },
                    ty: Type::Pointer(Box::new(elem_ty.clone())),
                    span: expr.span,
                };
                let copy_stmt = if elem_ty.is_aggregate() {
                    self.locals[fill_local].addr_taken = true;
                    TypedStmt::CopyMem {
                        dst_addr: elem_addr,
                        src_addr: TypedExpr {
                            kind: TypedExprKind::AddrOfLocal(fill_local),
                            ty: Type::Pointer(Box::new(elem_ty.clone())),
                            span: value.span,
                        },
                        size: elem_size,
                    }
                } else {
                    TypedStmt::StorePtr {
                        addr: elem_addr,
                        value: TypedExpr {
                            kind: TypedExprKind::Var(fill_local),
                            ty: elem_ty.clone(),
                            span: value.span,
                        },
                        elem_ty: elem_ty.clone(),
                    }
                };
                let inc_stmt = TypedStmt::Assign {
                    local: idx_local,
                    value: TypedExpr {
                        kind: TypedExprKind::Binary {
                            op: BinaryOp::Add,
                            lhs: Box::new(TypedExpr {
                                kind: TypedExprKind::Var(idx_local),
                                ty: Type::I64,
                                span: expr.span,
                            }),
                            rhs: Box::new(TypedExpr {
                                kind: TypedExprKind::IntLit(1),
                                ty: Type::I64,
                                span: expr.span,
                            }),
                        },
                        ty: Type::I64,
                        span: expr.span,
                    },
                };
                out.push(TypedStmt::While {
                    cond,
                    body: vec![copy_stmt, inc_stmt],
                });
            }
            _ => {}
        }
    }

    fn emit_struct_lit_into(
        &mut self,
        dst_local: usize,
        struct_name: &str,
        name_span: Span,
        fields: &[(String, Span, Expr)],
        out: &mut Vec<TypedStmt>,
    ) {
        self.locals[dst_local].addr_taken = true;
        let dst_addr = TypedExpr {
            kind: TypedExprKind::AddrOfLocal(dst_local),
            ty: Type::Pointer(Box::new(Type::Struct(struct_name.to_string()))),
            span: name_span,
        };
        self.emit_struct_lit_into_addr(dst_addr, struct_name, name_span, fields, out);
    }

    fn emit_struct_lit_into_addr(
        &mut self,
        dst_addr: TypedExpr,
        struct_name: &str,
        name_span: Span,
        fields: &[(String, Span, Expr)],
        out: &mut Vec<TypedStmt>,
    ) {
        let Some(layout) = self.structs.get(struct_name).cloned() else {
            self.errors.push(Diagnostic::error(
                "E0301",
                Some(name_span),
                format!("Ei '{}' struct ta chini na!", struct_name),
                format!("unknown struct '{}'", struct_name),
            ));
            return;
        };

        out.push(TypedStmt::ZeroMem {
            addr: dst_addr.clone(),
            size: layout.size,
        });

        for (fname, fspan, fexpr) in fields {
            let Some(fl) = layout.field(fname).cloned() else {
                self.errors.push(Diagnostic::error(
                    "E0317",
                    Some(*fspan),
                    format!("'{}' struct e '{}' namer field nai!", struct_name, fname),
                    format!("struct '{}' has no field '{}'", struct_name, fname),
                ));
                let _ = self.check_expr(fexpr, None, out);
                continue;
            };
            let field_addr = TypedExpr {
                kind: TypedExprKind::ByteOffset {
                    base: Box::new(dst_addr.clone()),
                    offset: fl.offset,
                },
                ty: Type::Pointer(Box::new(fl.ty.clone())),
                span: *fspan,
            };
            if let Type::Struct(ref inner_name) = fl.ty {
                if let ExprKind::StructLit {
                    name: ref lit_name,
                    name_span: lit_span,
                    fields: ref lit_fields,
                } = fexpr.kind
                {
                    let tmp = self.alloc_local(fl.ty.clone(), true);
                    self.emit_struct_lit_into(tmp, lit_name, lit_span, lit_fields, out);
                    let src_addr = TypedExpr {
                        kind: TypedExprKind::AddrOfLocal(tmp),
                        ty: Type::Pointer(Box::new(Type::Struct(inner_name.clone()))),
                        span: fexpr.span,
                    };
                    let sz = fl.ty.size_bytes_with(&self.structs);
                    out.push(TypedStmt::CopyMem {
                        dst_addr: field_addr,
                        src_addr,
                        size: sz,
                    });
                    continue;
                }
                let tval = self.check_expr(fexpr, Some(&fl.ty), out);
                let src_addr = self.expr_to_addr(tval);
                let sz = fl.ty.size_bytes_with(&self.structs);
                out.push(TypedStmt::CopyMem {
                    dst_addr: field_addr,
                    src_addr,
                    size: sz,
                });
            } else {
                let mut tval = self.check_expr(fexpr, Some(&fl.ty), out);
                if let Type::Array { elem, .. } = &tval.ty {
                    if matches!(&fl.ty, Type::Pointer(_)) {
                        let elem = elem.clone();
                        let addr = self.expr_to_addr(tval);
                        tval = TypedExpr {
                            kind: addr.kind,
                            ty: Type::Pointer(elem),
                            span: addr.span,
                        };
                    }
                }
                if !types_compatible(&tval.ty, &fl.ty) {
                    self.errors.push(Diagnostic::error(
                        "E0304",
                        Some(tval.span),
                        format!(
                            "'{}.{}' er type '{}', tumi '{}' diso!",
                            struct_name,
                            fname,
                            fl.ty.display_name(),
                            tval.ty.display_name()
                        ),
                        format!(
                            "mismatched type for field '{}.{}': expected '{}', found '{}'",
                            struct_name,
                            fname,
                            fl.ty.display_name(),
                            tval.ty.display_name()
                        ),
                    ));
                }
                out.push(TypedStmt::StorePtr {
                    addr: field_addr,
                    value: tval,
                    elem_ty: fl.ty,
                });
            }
        }
    }

    fn expr_to_addr(&mut self, expr: TypedExpr) -> TypedExpr {
        let span = expr.span;
        let ptr_ty = Type::Pointer(Box::new(expr.ty.clone()));
        match expr.kind {
            TypedExprKind::Deref { ptr, .. } => *ptr,
            TypedExprKind::Var(local) => {
                self.locals[local].addr_taken = true;
                TypedExpr {
                    kind: TypedExprKind::AddrOfLocal(local),
                    ty: ptr_ty,
                    span,
                }
            }
            TypedExprKind::AddrOfLocal(_) | TypedExprKind::ByteOffset { .. } => expr,
            _ => expr,
        }
    }

    fn check_lvalue_addr(&mut self, expr: &Expr, out: &mut Vec<TypedStmt>) -> Option<(TypedExpr, Type)> {
        match &expr.kind {
            ExprKind::Ident(name) => match self.lookup_var(name).cloned() {
                Some(info) => {
                    self.locals[info.local].addr_taken = true;
                    Some((
                        TypedExpr {
                            kind: TypedExprKind::AddrOfLocal(info.local),
                            ty: Type::Pointer(Box::new(info.ty.clone())),
                            span: expr.span,
                        },
                        info.ty,
                    ))
                }
                None => {
                    self.errors.push(Diagnostic::error(
                        "E0201",
                        Some(expr.span),
                        format!("Ei '{}' ta ke? Chini na to.", name),
                        format!("undefined variable '{}'", name),
                    ));
                    None
                }
            },
            ExprKind::Unary {
                op: UnaryOp::Deref,
                expr: inner,
            } => {
                let tptr = self.check_expr(inner, None, out);
                match &tptr.ty {
                    Type::Pointer(elem) => {
                        let ety = elem.as_ref().clone();
                        Some((tptr, ety))
                    }
                    other => {
                        self.errors.push(Diagnostic::error(
                            "E0315",
                            Some(tptr.span),
                            format!(
                                "'{}' pointer noy! Eke '*' diye dereference kora jabe na.",
                                other.display_name()
                            ),
                            format!(
                                "cannot dereference non-pointer type '{}'",
                                other.display_name()
                            ),
                        ));
                        None
                    }
                }
            }
            ExprKind::Index { base, index } => {
                let (base_addr, elem_ty) = self.check_index_base(base, out)?;
                let tidx = self.check_expr(index, Some(&Type::I64), out);
                if !tidx.ty.is_integer() {
                    self.errors.push(Diagnostic::error(
                        "E0307",
                        Some(tidx.span),
                        format!(
                            "Index obosshoi integer hote hobe, '{}' noy!",
                            tidx.ty.display_name()
                        ),
                        format!(
                            "index expression must be an integer, found '{}'",
                            tidx.ty.display_name()
                        ),
                    ));
                }
                let elem_size = elem_ty.size_bytes_with(&self.structs);
                let addr = TypedExpr {
                    kind: TypedExprKind::PtrOffset {
                        ptr: Box::new(base_addr),
                        index: Box::new(tidx),
                        elem_size,
                        subtract: false,
                    },
                    ty: Type::Pointer(Box::new(elem_ty.clone())),
                    span: expr.span,
                };
                Some((addr, elem_ty))
            }
            ExprKind::FieldAccess {
                base,
                field,
                field_span,
            } => {
                let (struct_ptr, struct_name) = self.check_struct_base_ptr(base, out)?;
                let layout = self.structs.get(&struct_name).cloned()?;
                let Some(fl) = layout.field(field).cloned() else {
                    self.errors.push(Diagnostic::error(
                        "E0317",
                        Some(*field_span),
                        format!("'{}' struct e '{}' namer field nai!", struct_name, field),
                        format!("struct '{}' has no field '{}'", struct_name, field),
                    ));
                    return None;
                };
                let addr = TypedExpr {
                    kind: TypedExprKind::ByteOffset {
                        base: Box::new(struct_ptr),
                        offset: fl.offset,
                    },
                    ty: Type::Pointer(Box::new(fl.ty.clone())),
                    span: expr.span,
                };
                Some((addr, fl.ty))
            }
            _ => {
                self.errors.push(Diagnostic::error(
                    "E0314",
                    Some(expr.span),
                    "Shudhu variable, field ba array element er address neya jabe!",
                    "cannot take address of a non-lvalue expression",
                ));
                None
            }
        }
    }

    fn check_index_base(
        &mut self,
        base: &Expr,
        out: &mut Vec<TypedStmt>,
    ) -> Option<(TypedExpr, Type)> {
        let tbase = self.check_expr(base, None, out);
        match &tbase.ty {
            Type::Pointer(elem) => {
                let ety = elem.as_ref().clone();
                Some((tbase, ety))
            }
            Type::Array { elem, .. } => {
                let ety = elem.as_ref().clone();
                let addr = self.expr_to_addr(tbase);
                Some((
                    TypedExpr {
                        kind: addr.kind,
                        ty: Type::Pointer(Box::new(ety.clone())),
                        span: addr.span,
                    },
                    ety,
                ))
            }
            Type::Str => Some((tbase, Type::U8)),
            other => {
                self.errors.push(Diagnostic::error(
                    "E0315",
                    Some(tbase.span),
                    format!(
                        "'{}' pointer ba array noy! Ete '[index]' kora jabe na.",
                        other.display_name()
                    ),
                    format!("cannot index non-pointer type '{}'", other.display_name()),
                ));
                None
            }
        }
    }

    fn check_struct_base_ptr(
        &mut self,
        base: &Expr,
        out: &mut Vec<TypedStmt>,
    ) -> Option<(TypedExpr, String)> {
        let tbase = self.check_expr(base, None, out);
        match &tbase.ty {
            Type::Pointer(inner) => match inner.as_ref() {
                Type::Struct(name) => Some((tbase.clone(), name.clone())),
                other => {
                    self.errors.push(Diagnostic::error(
                        "E0317",
                        Some(tbase.span),
                        format!("'*{}' struct pointer noy!", other.display_name()),
                        format!("cannot access field on type '*{}'", other.display_name()),
                    ));
                    None
                }
            },
            Type::Struct(name) => {
                let name = name.clone();
                let addr = self.expr_to_addr(tbase);
                Some((addr, name))
            }
            other => {
                self.errors.push(Diagnostic::error(
                    "E0317",
                    Some(tbase.span),
                    format!("'{}' struct noy!", other.display_name()),
                    format!("cannot access field on non-struct type '{}'", other.display_name()),
                ));
                None
            }
        }
    }

    fn check_stmts(&mut self, stmts: &[Stmt], expected_ret: &Type) -> Vec<TypedStmt> {
        let mut out = Vec::new();
        for stmt in stmts {
            match stmt {
                Stmt::Defer(inner, _) => {
                    let mut deferred_stmts = self.check_stmts(&[inner.as_ref().clone()], expected_ret);
                    // Avoid polluting `out`; push into current scope's defer list
                    if let Some(scope_defers) = self.defer_scopes.last_mut() {
                        scope_defers.push(std::mem::take(&mut deferred_stmts));
                    }
                }
                Stmt::VarDecl {
                    mutable,
                    name,
                    ty,
                    value,
                    ..
                } => {
                    let annotated = ty.as_ref().map(|t| self.resolve_type(t));
                    match value {
                        None => {
                            let var_ty = annotated.unwrap_or(Type::I64);
                            let sz = var_ty.size_bytes_with(&self.structs);
                            let is_agg = var_ty.is_aggregate();
                            let local = self.define_var(name.clone(), var_ty.clone(), *mutable);
                            if is_agg {
                                out.push(TypedStmt::ZeroLocal { local, size: sz });
                            } else {
                                let kind = if var_ty == Type::Bool {
                                    TypedExprKind::BoolLit(false)
                                } else {
                                    TypedExprKind::IntLit(0)
                                };
                                out.push(TypedStmt::VarDecl {
                                    local,
                                    value: TypedExpr {
                                        kind,
                                        ty: var_ty,
                                        span: Span::new(0, 0),
                                    },
                                });
                            }
                        }
                        Some(Expr {
                            kind:
                                ExprKind::StructLit {
                                    name: sname,
                                    name_span,
                                    fields,
                                },
                            ..
                        }) => {
                            let var_ty = Type::Struct(sname.clone());
                            let local = self.define_var(name.clone(), var_ty, *mutable);
                            self.emit_struct_lit_into(local, sname, *name_span, fields, &mut out);
                        }
                        Some(
                            arr_expr @ Expr {
                                kind: ExprKind::ArrayLit { .. } | ExprKind::ArrayRepeat { .. },
                                ..
                            },
                        ) => {
                            let var_ty = annotated.unwrap_or_else(|| self.infer_array_type(arr_expr));
                            let elem_ty = match &var_ty {
                                Type::Array { elem, .. } => elem.as_ref().clone(),
                                _ => Type::I64,
                            };
                            let local = self.define_var(name.clone(), var_ty.clone(), *mutable);
                            self.locals[local].addr_taken = true;
                            let dst_addr = TypedExpr {
                                kind: TypedExprKind::AddrOfLocal(local),
                                ty: Type::Pointer(Box::new(var_ty)),
                                span: arr_expr.span,
                            };
                            self.emit_array_into_addr(dst_addr, arr_expr, &elem_ty, &mut out);
                        }
                        Some(val_expr) => {
                            let typed_val = self.check_expr(val_expr, annotated.as_ref(), &mut out);
                            let var_ty = if let Some(exp) = annotated {
                                if !types_compatible(&typed_val.ty, &exp) {
                                    self.errors.push(Diagnostic::error(
                                        "E0304",
                                        Some(typed_val.span),
                                        format!(
                                            "'{}' er type '{}', kintu tumi '{}' dhorai diso!",
                                            name,
                                            exp.display_name(),
                                            typed_val.ty.display_name()
                                        ),
                                        format!(
                                            "mismatched type for '{}': expected '{}', found '{}'",
                                            name,
                                            exp.display_name(),
                                            typed_val.ty.display_name()
                                        ),
                                    ));
                                }
                                exp
                            } else {
                                typed_val.ty.clone()
                            };
                            let local = self.define_var(name.clone(), var_ty.clone(), *mutable);
                            if var_ty.is_aggregate() {
                                let sz = var_ty.size_bytes_with(&self.structs);
                                let dst_addr = TypedExpr {
                                    kind: TypedExprKind::AddrOfLocal(local),
                                    ty: Type::Pointer(Box::new(var_ty)),
                                    span: typed_val.span,
                                };
                                let src_addr = self.expr_to_addr(typed_val);
                                out.push(TypedStmt::CopyMem {
                                    dst_addr,
                                    src_addr,
                                    size: sz,
                                });
                            } else {
                                out.push(TypedStmt::VarDecl {
                                    local,
                                    value: typed_val,
                                });
                            }
                        }
                    }
                }
                Stmt::Assign {
                    name,
                    name_span,
                    op,
                    value,
                    span,
                } => {
                    let info = self.lookup_var(name).cloned();
                    match info {
                        None if op.is_none() => {
                            // Python-style auto-declaration on first assignment!
                            if let ExprKind::StructLit {
                                name: sname,
                                name_span: s_span,
                                fields,
                            } = &value.kind
                            {
                                let var_ty = Type::Struct(sname.clone());
                                let local = self.define_var(name.clone(), var_ty, true);
                                self.emit_struct_lit_into(local, sname, *s_span, fields, &mut out);
                                continue;
                            }
                            if matches!(
                                &value.kind,
                                ExprKind::ArrayLit { .. } | ExprKind::ArrayRepeat { .. }
                            ) {
                                let var_ty = self.infer_array_type(value);
                                let elem_ty = match &var_ty {
                                    Type::Array { elem, .. } => elem.as_ref().clone(),
                                    _ => Type::I64,
                                };
                                let local = self.define_var(name.clone(), var_ty.clone(), true);
                                self.locals[local].addr_taken = true;
                                let dst_addr = TypedExpr {
                                    kind: TypedExprKind::AddrOfLocal(local),
                                    ty: Type::Pointer(Box::new(var_ty)),
                                    span: value.span,
                                };
                                self.emit_array_into_addr(dst_addr, value, &elem_ty, &mut out);
                                continue;
                            }
                            let typed_val = self.check_expr(value, None, &mut out);
                            let var_ty = typed_val.ty.clone();
                            let local = self.define_var(name.clone(), var_ty.clone(), true);
                            if var_ty.is_aggregate() {
                                let sz = var_ty.size_bytes_with(&self.structs);
                                let dst_addr = TypedExpr {
                                    kind: TypedExprKind::AddrOfLocal(local),
                                    ty: Type::Pointer(Box::new(var_ty)),
                                    span: *name_span,
                                };
                                let src_addr = self.expr_to_addr(typed_val);
                                out.push(TypedStmt::CopyMem {
                                    dst_addr,
                                    src_addr,
                                    size: sz,
                                });
                            } else {
                                out.push(TypedStmt::VarDecl {
                                    local,
                                    value: typed_val,
                                });
                            }
                        }
                        None => {
                            self.errors.push(Diagnostic::error(
                                "E0201",
                                Some(*name_span),
                                format!("Ei '{}' ta ke? Chini na to.", name),
                                format!("undefined variable '{}'", name),
                            ));
                            let _ = self.check_expr(value, None, &mut out);
                        }
                        Some(var) => {
                            if !var.mutable {
                                self.errors.push(
                                    Diagnostic::error(
                                        "E0202",
                                        Some(*name_span),
                                        format!(
                                            "'{}' ta 'fix' (constant)! Etar man bodlano jabe na.",
                                            name
                                        ),
                                        format!("cannot assign to immutable variable '{}'", name),
                                    )
                                    .with_hint(format!(
                                        "Declare it with `dhor {} = ...` to make it mutable.",
                                        name
                                    )),
                                );
                            }
                            if let ExprKind::StructLit {
                                name: sname,
                                name_span: s_span,
                                fields,
                            } = &value.kind
                            {
                                self.emit_struct_lit_into(var.local, sname, *s_span, fields, &mut out);
                                continue;
                            }
                            if op.is_none()
                                && matches!(
                                    &value.kind,
                                    ExprKind::ArrayLit { .. } | ExprKind::ArrayRepeat { .. }
                                )
                            {
                                let elem_ty = match &var.ty {
                                    Type::Array { elem, .. } => elem.as_ref().clone(),
                                    _ => Type::I64,
                                };
                                self.locals[var.local].addr_taken = true;
                                let dst_addr = TypedExpr {
                                    kind: TypedExprKind::AddrOfLocal(var.local),
                                    ty: Type::Pointer(Box::new(var.ty)),
                                    span: value.span,
                                };
                                self.emit_array_into_addr(dst_addr, value, &elem_ty, &mut out);
                                continue;
                            }
                            let typed_val = self.check_expr(value, Some(&var.ty), &mut out);
                            if let Some(bin_op) = op {
                                if !var.ty.is_integer() || !typed_val.ty.is_integer() {
                                    self.errors.push(Diagnostic::error(
                                        "E0307",
                                        Some(*span),
                                        format!(
                                            "'{}' ar '{}' diye compound math kora jabe na!",
                                            var.ty.display_name(),
                                            typed_val.ty.display_name()
                                        ),
                                        format!(
                                            "compound assignment requires integer operands, found '{}' and '{}'",
                                            var.ty.display_name(),
                                            typed_val.ty.display_name()
                                        ),
                                    ));
                                }
                                let rhs_val = TypedExpr {
                                    kind: TypedExprKind::Binary {
                                        op: *bin_op,
                                        lhs: Box::new(TypedExpr {
                                            kind: TypedExprKind::Var(var.local),
                                            ty: var.ty.clone(),
                                            span: *name_span,
                                        }),
                                        rhs: Box::new(typed_val),
                                    },
                                    ty: var.ty,
                                    span: *span,
                                };
                                out.push(TypedStmt::Assign {
                                    local: var.local,
                                    value: rhs_val,
                                });
                            } else if var.ty.is_aggregate() {
                                let sz = var.ty.size_bytes_with(&self.structs);
                                self.locals[var.local].addr_taken = true;
                                let dst_addr = TypedExpr {
                                    kind: TypedExprKind::AddrOfLocal(var.local),
                                    ty: Type::Pointer(Box::new(var.ty)),
                                    span: *name_span,
                                };
                                let src_addr = self.expr_to_addr(typed_val);
                                out.push(TypedStmt::CopyMem {
                                    dst_addr,
                                    src_addr,
                                    size: sz,
                                });
                            } else {
                                if !types_compatible(&typed_val.ty, &var.ty) {
                                    self.errors.push(Diagnostic::error(
                                        "E0304",
                                        Some(typed_val.span),
                                        format!(
                                            "'{}' er type '{}', kintu tumi '{}' dhorai diso!",
                                            name,
                                            var.ty.display_name(),
                                            typed_val.ty.display_name()
                                        ),
                                        format!(
                                            "mismatched assignment type for '{}': expected '{}', found '{}'",
                                            name,
                                            var.ty.display_name(),
                                            typed_val.ty.display_name()
                                        ),
                                    ));
                                }
                                out.push(TypedStmt::Assign {
                                    local: var.local,
                                    value: typed_val,
                                });
                            }
                        }
                    }
                }
                Stmt::DerefAssign {
                    target,
                    op,
                    value,
                    span,
                } => {
                    let Some((addr_expr, elem_ty)) = self.check_lvalue_addr(target, &mut out)
                    else {
                        let _ = self.check_expr(value, None, &mut out);
                        continue;
                    };
                    let tval = self.check_expr(value, Some(&elem_ty), &mut out);
                    if let Some(bin_op) = op {
                        // Store address into a temp local to avoid evaluating side effects twice
                        let ptr_tmp = self.alloc_local(addr_expr.ty.clone(), false);
                        out.push(TypedStmt::VarDecl {
                            local: ptr_tmp,
                            value: addr_expr.clone(),
                        });
                        let loaded = TypedExpr {
                            kind: TypedExprKind::Deref {
                                ptr: Box::new(TypedExpr {
                                    kind: TypedExprKind::Var(ptr_tmp),
                                    ty: addr_expr.ty.clone(),
                                    span: target.span,
                                }),
                                elem_ty: elem_ty.clone(),
                            },
                            ty: elem_ty.clone(),
                            span: target.span,
                        };
                        let combined = TypedExpr {
                            kind: TypedExprKind::Binary {
                                op: *bin_op,
                                lhs: Box::new(loaded),
                                rhs: Box::new(tval),
                            },
                            ty: elem_ty.clone(),
                            span: *span,
                        };
                        out.push(TypedStmt::StorePtr {
                            addr: TypedExpr {
                                kind: TypedExprKind::Var(ptr_tmp),
                                ty: addr_expr.ty,
                                span: target.span,
                            },
                            value: combined,
                            elem_ty,
                        });
                    } else if elem_ty.is_aggregate() {
                        let sz = elem_ty.size_bytes_with(&self.structs);
                        let src_addr = self.expr_to_addr(tval);
                        out.push(TypedStmt::CopyMem {
                            dst_addr: addr_expr,
                            src_addr,
                            size: sz,
                        });
                    } else {
                        if !types_compatible(&tval.ty, &elem_ty) {
                            self.errors.push(Diagnostic::error(
                                "E0304",
                                Some(tval.span),
                                format!(
                                    "Ekhane '{}' rakhte hobe, tumi '{}' dhorai diso!",
                                    elem_ty.display_name(),
                                    tval.ty.display_name()
                                ),
                                format!(
                                    "mismatched store type: expected '{}', found '{}'",
                                    elem_ty.display_name(),
                                    tval.ty.display_name()
                                ),
                            ));
                        }
                        out.push(TypedStmt::StorePtr {
                            addr: addr_expr,
                            value: tval,
                            elem_ty,
                        });
                    }
                }
                Stmt::If {
                    cond,
                    then_block,
                    else_branch,
                    ..
                } => {
                    let typed_cond = self.check_expr(cond, Some(&Type::Bool), &mut out);
                    if typed_cond.ty != Type::Bool {
                        self.errors.push(Diagnostic::error(
                            "E0313",
                            Some(typed_cond.span),
                            format!(
                                "'jodi' er condition 'bool' hote hobe, '{}' noy!",
                                typed_cond.ty.display_name()
                            ),
                            format!(
                                "'jodi' condition must be 'bool', found '{}'",
                                typed_cond.ty.display_name()
                            ),
                        ));
                    }
                    let then_stmts = self.check_block_scoped(then_block, expected_ret);
                    let else_stmts = else_branch.as_ref().map(|eb| match eb {
                        ElseBranch::Block(b) => self.check_block_scoped(b, expected_ret),
                        ElseBranch::If(nested_if) => {
                            self.check_stmts(&[nested_if.as_ref().clone()], expected_ret)
                        }
                    });
                    out.push(TypedStmt::If {
                        cond: typed_cond,
                        then_stmts,
                        else_stmts,
                    });
                }
                Stmt::While { cond, body, .. } => {
                    let typed_cond = self.check_expr(cond, Some(&Type::Bool), &mut out);
                    if typed_cond.ty != Type::Bool {
                        self.errors.push(Diagnostic::error(
                            "E0313",
                            Some(typed_cond.span),
                            format!(
                                "'joto' er condition 'bool' hote hobe, '{}' noy!",
                                typed_cond.ty.display_name()
                            ),
                            format!(
                                "'joto' condition must be 'bool', found '{}'",
                                typed_cond.ty.display_name()
                            ),
                        ));
                    }
                    self.loop_scope_depths.push(self.defer_scopes.len());
                    let body_stmts = self.check_block_scoped(body, expected_ret);
                    self.loop_scope_depths.pop();
                    out.push(TypedStmt::While {
                        cond: typed_cond,
                        body: body_stmts,
                    });
                }
                Stmt::Loop { body, .. } => {
                    self.loop_scope_depths.push(self.defer_scopes.len());
                    let body_stmts = self.check_block_scoped(body, expected_ret);
                    self.loop_scope_depths.pop();
                    out.push(TypedStmt::Loop { body: body_stmts });
                }
                Stmt::Break(span) => {
                    if let Some(&depth) = self.loop_scope_depths.last() {
                        let defers = self.collect_defers_from(depth);
                        out.extend(defers);
                    } else {
                        self.errors.push(Diagnostic::error(
                            "E0203",
                            Some(*span),
                            "Loop er baire 'tham' lekha jabe na!",
                            "'tham' (break) used outside of a loop",
                        ));
                    }
                    out.push(TypedStmt::Break);
                }
                Stmt::Continue(span) => {
                    if let Some(&depth) = self.loop_scope_depths.last() {
                        let defers = self.collect_defers_from(depth);
                        out.extend(defers);
                    } else {
                        self.errors.push(Diagnostic::error(
                            "E0203",
                            Some(*span),
                            "Loop er baire 'cholo' lekha jabe na!",
                            "'cholo' (continue) used outside of a loop",
                        ));
                    }
                    out.push(TypedStmt::Continue);
                }
                Stmt::Block(block) => {
                    let stmts = self.check_block_scoped(block, expected_ret);
                    out.push(TypedStmt::Block(stmts));
                }
                Stmt::Return { value, span } => {
                    let defers = self.collect_defers_from(0);
                    match value {
                        Some(expr) => {
                            if let Some(sret_id) = self.sret_local {
                                let sz = expected_ret.size_bytes_with(&self.structs);
                                let dst_addr = TypedExpr {
                                    kind: TypedExprKind::Var(sret_id),
                                    ty: Type::Pointer(Box::new(expected_ret.clone())),
                                    span: *span,
                                };
                                if let ExprKind::StructLit {
                                    name: sname,
                                    name_span,
                                    fields,
                                } = &expr.kind
                                {
                                    let tmp = self.alloc_local(expected_ret.clone(), true);
                                    self.emit_struct_lit_into(tmp, sname, *name_span, fields, &mut out);
                                    let src_addr = TypedExpr {
                                        kind: TypedExprKind::AddrOfLocal(tmp),
                                        ty: Type::Pointer(Box::new(expected_ret.clone())),
                                        span: expr.span,
                                    };
                                    out.push(TypedStmt::CopyMem {
                                        dst_addr,
                                        src_addr,
                                        size: sz,
                                    });
                                } else {
                                    let typed = self.check_expr(expr, Some(expected_ret), &mut out);
                                    let src_addr = self.expr_to_addr(typed);
                                    out.push(TypedStmt::CopyMem {
                                        dst_addr,
                                        src_addr,
                                        size: sz,
                                    });
                                }
                                out.extend(defers);
                                out.push(TypedStmt::Return(Some(TypedExpr {
                                    kind: TypedExprKind::Var(sret_id),
                                    ty: Type::Pointer(Box::new(expected_ret.clone())),
                                    span: *span,
                                })));
                            } else if self.infer_ret_type.is_some() {
                                let typed = self.check_expr(expr, None, &mut out);
                                if let Some(slot) = self.infer_ret_type.as_mut() {
                                    if slot.is_none() {
                                        *slot = Some(typed.ty.clone());
                                    }
                                }
                                if defers.is_empty() {
                                    out.push(TypedStmt::Return(Some(typed)));
                                } else {
                                    let ret_tmp = self.alloc_local(typed.ty.clone(), false);
                                    let ret_ty = typed.ty.clone();
                                    out.push(TypedStmt::VarDecl {
                                        local: ret_tmp,
                                        value: typed,
                                    });
                                    out.extend(defers);
                                    out.push(TypedStmt::Return(Some(TypedExpr {
                                        kind: TypedExprKind::Var(ret_tmp),
                                        ty: ret_ty,
                                        span: *span,
                                    })));
                                }
                            } else {
                                let typed = self.check_expr(expr, Some(expected_ret), &mut out);
                                if *expected_ret == Type::Void {
                                    self.errors.push(Diagnostic::error(
                                        "E0302",
                                        Some(*span),
                                        "Ei function kichu dao dey na ('nai'), tumi value pathaiso!",
                                        "cannot return a value from a void ('nai') function",
                                    ));
                                } else if !types_compatible(&typed.ty, expected_ret) {
                                    self.errors.push(Diagnostic::error(
                                        "E0304",
                                        Some(typed.span),
                                        format!(
                                            "Ekhane '{}' lagbe, tumi '{}' diso!",
                                            expected_ret.display_name(),
                                            typed.ty.display_name()
                                        ),
                                        format!(
                                            "mismatched return type: expected '{}', found '{}'",
                                            expected_ret.display_name(),
                                            typed.ty.display_name()
                                        ),
                                    ));
                                }
                                if defers.is_empty() {
                                    out.push(TypedStmt::Return(Some(typed)));
                                } else {
                                    let ret_tmp = self.alloc_local(typed.ty.clone(), false);
                                    let ret_ty = typed.ty.clone();
                                    out.push(TypedStmt::VarDecl {
                                        local: ret_tmp,
                                        value: typed,
                                    });
                                    out.extend(defers);
                                    out.push(TypedStmt::Return(Some(TypedExpr {
                                        kind: TypedExprKind::Var(ret_tmp),
                                        ty: ret_ty,
                                        span: *span,
                                    })));
                                }
                            }
                        }
                        None => {
                            if *expected_ret != Type::Void {
                                self.errors.push(Diagnostic::error(
                                    "E0303",
                                    Some(*span),
                                    format!(
                                        "Faka hate 'dao' kora jabe na—ekta '{}' value dao!",
                                        expected_ret.display_name()
                                    ),
                                    format!(
                                        "missing return value of type '{}'",
                                        expected_ret.display_name()
                                    ),
                                ));
                            }
                            out.extend(defers);
                            out.push(TypedStmt::Return(None));
                        }
                    }
                }
                Stmt::Expr { expr, .. } => {
                    let typed = self.check_expr(expr, None, &mut out);
                    out.push(TypedStmt::Expr(typed));
                }
            }
        }
        out
    }

    fn check_expr(
        &mut self,
        expr: &Expr,
        expected: Option<&Type>,
        out: &mut Vec<TypedStmt>,
    ) -> TypedExpr {
        match &expr.kind {
            ExprKind::IntLit(v) => {
                let ty = match expected {
                    Some(t) if t.is_integer() => t.clone(),
                    _ => Type::I64,
                };
                TypedExpr {
                    kind: TypedExprKind::IntLit(*v),
                    ty,
                    span: expr.span,
                }
            }
            ExprKind::BoolLit(b) => TypedExpr {
                kind: TypedExprKind::BoolLit(*b),
                ty: Type::Bool,
                span: expr.span,
            },
            ExprKind::StringLit(s) => TypedExpr {
                kind: TypedExprKind::StringLit(s.clone()),
                ty: Type::Str,
                span: expr.span,
            },
            ExprKind::NullLit => {
                let ty = match expected {
                    Some(Type::Pointer(inner)) => Type::Pointer(inner.clone()),
                    _ => Type::NullPtr,
                };
                TypedExpr {
                    kind: TypedExprKind::NullPtr,
                    ty,
                    span: expr.span,
                }
            }
            ExprKind::SizeOf(ty_expr) => {
                let resolved = self.resolve_type(ty_expr);
                let sz = resolved.size_bytes_with(&self.structs) as i64;
                TypedExpr {
                    kind: TypedExprKind::IntLit(sz),
                    ty: Type::Usize,
                    span: expr.span,
                }
            }
            ExprKind::Ident(name) => {
                if name == "__CHO_OS__" {
                    return TypedExpr {
                        kind: TypedExprKind::TargetOs,
                        ty: Type::I64,
                        span: expr.span,
                    };
                }
                match self.lookup_var(name).cloned() {
                    Some(info) => TypedExpr {
                        kind: TypedExprKind::Var(info.local),
                        ty: info.ty,
                        span: expr.span,
                    },
                    None => {
                        self.errors.push(Diagnostic::error(
                            "E0201",
                            Some(expr.span),
                            format!("Ei '{}' ta ke? Chini na to.", name),
                            format!("undefined variable '{}'", name),
                        ));
                        TypedExpr {
                            kind: TypedExprKind::IntLit(0),
                            ty: Type::I64,
                            span: expr.span,
                        }
                    }
                }
            }
            ExprKind::StructLit {
                name,
                name_span,
                fields,
            } => {
                let struct_ty = Type::Struct(name.clone());
                let tmp = self.alloc_local(struct_ty.clone(), true);
                self.emit_struct_lit_into(tmp, name, *name_span, fields, out);
                TypedExpr {
                    kind: TypedExprKind::Var(tmp),
                    ty: struct_ty,
                    span: expr.span,
                }
            }
            ExprKind::ArrayLit { .. } | ExprKind::ArrayRepeat { .. } => {
                let arr_ty = match expected {
                    Some(t @ Type::Array { .. }) => t.clone(),
                    _ => self.infer_array_type(expr),
                };
                let elem_ty = match &arr_ty {
                    Type::Array { elem, .. } => elem.as_ref().clone(),
                    _ => Type::I64,
                };
                let tmp = self.alloc_local(arr_ty.clone(), true);
                self.locals[tmp].addr_taken = true;
                let dst_addr = TypedExpr {
                    kind: TypedExprKind::AddrOfLocal(tmp),
                    ty: Type::Pointer(Box::new(arr_ty.clone())),
                    span: expr.span,
                };
                self.emit_array_into_addr(dst_addr, expr, &elem_ty, out);
                TypedExpr {
                    kind: TypedExprKind::Var(tmp),
                    ty: arr_ty,
                    span: expr.span,
                }
            }
            ExprKind::FieldAccess {
                base,
                field,
                field_span,
            } => {
                // Check enum variant: `EnumName.Variant`
                if let ExprKind::Ident(ref ename) = base.kind {
                    if self.lookup_var(ename).is_none() {
                        if let Some(variants) = self.enums.get(ename) {
                            if let Some(&val) = variants.get(field) {
                                return TypedExpr {
                                    kind: TypedExprKind::IntLit(val),
                                    ty: Type::Enum(ename.clone()),
                                    span: expr.span,
                                };
                            } else {
                                self.errors.push(Diagnostic::error(
                                    "E0317",
                                    Some(*field_span),
                                    format!("'{}' enum e '{}' namer variant nai!", ename, field),
                                    format!("enum '{}' has no variant '{}'", ename, field),
                                ));
                                return TypedExpr {
                                    kind: TypedExprKind::IntLit(0),
                                    ty: Type::Enum(ename.clone()),
                                    span: expr.span,
                                };
                            }
                        }
                    }
                }

                // Support `arr.len` for fixed-size arrays (and pointers to fixed-size arrays)
                if field == "len" {
                    let tbase = self.check_expr(base, None, out);
                    if let Type::Array { len, .. } = tbase.ty {
                        return TypedExpr {
                            kind: TypedExprKind::IntLit(len as i64),
                            ty: Type::I64,
                            span: expr.span,
                        };
                    }
                    if let Type::Pointer(ref inner) = tbase.ty {
                        if let Type::Array { len, .. } = inner.as_ref() {
                            return TypedExpr {
                                kind: TypedExprKind::IntLit(*len as i64),
                                ty: Type::I64,
                                span: expr.span,
                            };
                        }
                    }
                }

                let Some((struct_ptr, struct_name)) = self.check_struct_base_ptr(base, out) else {
                    return TypedExpr {
                        kind: TypedExprKind::IntLit(0),
                        ty: Type::I64,
                        span: expr.span,
                    };
                };
                let layout = self.structs.get(&struct_name).cloned().unwrap();
                let Some(fl) = layout.field(field).cloned() else {
                    self.errors.push(Diagnostic::error(
                        "E0317",
                        Some(*field_span),
                        format!("'{}' struct e '{}' namer field nai!", struct_name, field),
                        format!("struct '{}' has no field '{}'", struct_name, field),
                    ));
                    return TypedExpr {
                        kind: TypedExprKind::IntLit(0),
                        ty: Type::I64,
                        span: expr.span,
                    };
                };
                let addr = TypedExpr {
                    kind: TypedExprKind::ByteOffset {
                        base: Box::new(struct_ptr),
                        offset: fl.offset,
                    },
                    ty: Type::Pointer(Box::new(fl.ty.clone())),
                    span: expr.span,
                };
                if fl.ty.is_aggregate() {
                    TypedExpr {
                        kind: TypedExprKind::Deref {
                            ptr: Box::new(addr),
                            elem_ty: fl.ty.clone(),
                        },
                        ty: fl.ty,
                        span: expr.span,
                    }
                } else {
                    TypedExpr {
                        kind: TypedExprKind::Deref {
                            ptr: Box::new(addr),
                            elem_ty: fl.ty.clone(),
                        },
                        ty: fl.ty,
                        span: expr.span,
                    }
                }
            }
            ExprKind::Index { base, index } => {
                let Some((base_addr, elem_ty)) = self.check_index_base(base, out) else {
                    let _ = self.check_expr(index, Some(&Type::I64), out);
                    return TypedExpr {
                        kind: TypedExprKind::IntLit(0),
                        ty: Type::I64,
                        span: expr.span,
                    };
                };
                let tidx = self.check_expr(index, Some(&Type::I64), out);
                if !tidx.ty.is_integer() {
                    self.errors.push(Diagnostic::error(
                        "E0307",
                        Some(tidx.span),
                        format!(
                            "Index obosshoi integer hote hobe, '{}' noy!",
                            tidx.ty.display_name()
                        ),
                        format!(
                            "index expression must be an integer, found '{}'",
                            tidx.ty.display_name()
                        ),
                    ));
                }
                let elem_size = elem_ty.size_bytes_with(&self.structs);
                let addr = TypedExpr {
                    kind: TypedExprKind::PtrOffset {
                        ptr: Box::new(base_addr),
                        index: Box::new(tidx),
                        elem_size,
                        subtract: false,
                    },
                    ty: Type::Pointer(Box::new(elem_ty.clone())),
                    span: expr.span,
                };
                TypedExpr {
                    kind: TypedExprKind::Deref {
                        ptr: Box::new(addr),
                        elem_ty: elem_ty.clone(),
                    },
                    ty: elem_ty,
                    span: expr.span,
                }
            }
            ExprKind::Cast { expr: inner, ty } => {
                let target_ty = self.resolve_type(ty);
                let tinner = self.check_expr(inner, None, out);
                // Array decays to pointer when cast to a pointer type
                if matches!(tinner.ty, Type::Array { .. }) && target_ty.is_pointer() {
                    let addr = self.expr_to_addr(tinner);
                    return TypedExpr {
                        kind: addr.kind,
                        ty: target_ty,
                        span: expr.span,
                    };
                }
                let valid_src = tinner.ty.is_integer()
                    || tinner.ty.is_pointer()
                    || tinner.ty == Type::Bool;
                let valid_dst = target_ty.is_integer()
                    || target_ty.is_pointer()
                    || target_ty == Type::Bool;
                if !valid_src || !valid_dst {
                    self.errors.push(Diagnostic::error(
                        "E0316",
                        Some(expr.span),
                        format!(
                            "'{}' ke '{}' e cast kora jabe na!",
                            tinner.ty.display_name(),
                            target_ty.display_name()
                        ),
                        format!(
                            "cannot cast '{}' to '{}'",
                            tinner.ty.display_name(),
                            target_ty.display_name()
                        ),
                    ));
                }
                TypedExpr {
                    kind: TypedExprKind::Cast {
                        expr: Box::new(tinner),
                        target_ty: target_ty.clone(),
                    },
                    ty: target_ty,
                    span: expr.span,
                }
            }
            ExprKind::Call {
                callee,
                callee_span,
                args,
            } => {
                // Built-in hardware atomic fetch-and-add: `atomic_add(ptr: *i64, delta: i64) -> i64`
                if callee == "atomic_add"
                    && !self.functions.contains_key(callee)
                    && !self.generic_fns.contains_key(callee)
                {
                    if args.len() != 2 {
                        self.errors.push(Diagnostic::error(
                            "E0311",
                            Some(*callee_span),
                            format!(
                                "'atomic_add' e 2 ta argument lagbe, tumi {} ta diso!",
                                args.len()
                            ),
                            format!("'atomic_add' expects 2 arguments, got {}", args.len()),
                        ));
                        return TypedExpr {
                            kind: TypedExprKind::IntLit(0),
                            ty: Type::I64,
                            span: expr.span,
                        };
                    }
                    let tptr = self.check_expr(&args[0], None, out);
                    let tdelta = self.check_expr(&args[1], Some(&Type::I64), out);
                    if !matches!(&tptr.ty, Type::Pointer(inner) if matches!(inner.as_ref(), Type::I64 | Type::U64)) {
                        self.errors.push(Diagnostic::error(
                            "E0312",
                            Some(tptr.span),
                            format!(
                                "'atomic_add' er prothom argument '*i64' hote hobe, tumi '{}' diso!",
                                tptr.ty.display_name()
                            ),
                            format!(
                                "'atomic_add' first argument must be '*i64', found '{}'",
                                tptr.ty.display_name()
                            ),
                        ));
                    }
                    return TypedExpr {
                        kind: TypedExprKind::AtomicAdd {
                            ptr: Box::new(tptr),
                            delta: Box::new(tdelta),
                        },
                        ty: Type::I64,
                        span: expr.span,
                    };
                }

                // Smart built-in `dekhao` / `দেখাও` (with newline) and `lekho` / `লেখো` (inline):
                //   - 1 arg: auto-format and print (no format string needed!)
                //   - 2+ args on dekhao: variadic printf(...) for backwards compatibility
                if matches!(callee.as_str(), "dekhao" | "দেখাও" | "lekho" | "লেখো")
                    && !self.functions.contains_key(callee)
                    && !self.generic_fns.contains_key(callee)
                {
                    let newline = matches!(callee.as_str(), "dekhao" | "দেখাও");
                    if args.len() == 1 {
                        let ta = self.check_expr(&args[0], None, out);
                        return TypedExpr {
                            kind: TypedExprKind::PrintVal {
                                expr: Box::new(ta),
                                newline,
                            },
                            ty: Type::Void,
                            span: expr.span,
                        };
                    } else if args.len() >= 2 && newline {
                        let typed_args = args
                            .iter()
                            .map(|a| self.check_expr(a, None, out))
                            .collect();
                        return TypedExpr {
                            kind: TypedExprKind::Call {
                                callee: "printf".to_string(),
                                args: typed_args,
                                is_extern: true,
                                is_variadic: true,
                            },
                            ty: Type::I32,
                            span: expr.span,
                        };
                    }
                }

                // Auto-adopting polymorphic function specialization
                if let Some(gen_fn) = self.generic_fns.get(callee).cloned() {
                    let typed_args: Vec<TypedExpr> = args
                        .iter()
                        .map(|a| {
                            let ta = self.check_expr(a, None, out);
                            if let Type::Array { elem, .. } = &ta.ty {
                                let elem = elem.clone();
                                let addr = self.expr_to_addr(ta);
                                TypedExpr {
                                    kind: addr.kind,
                                    ty: Type::Pointer(elem),
                                    span: addr.span,
                                }
                            } else {
                                ta
                            }
                        })
                        .collect();
                    let arg_types: Vec<Type> = typed_args.iter().map(|a| a.ty.clone()).collect();
                    let (spec_name, ret_type, returns_struct) =
                        self.specialize_generic(&gen_fn, &arg_types, expr.span);
                    return TypedExpr {
                        kind: TypedExprKind::Call {
                            callee: spec_name,
                            args: typed_args,
                            is_extern: false,
                            is_variadic: false,
                        },
                        ty: if returns_struct {
                            Type::Pointer(Box::new(ret_type))
                        } else {
                            ret_type
                        },
                        span: expr.span,
                    };
                }

                let (is_extern, is_variadic, returns_struct, link_name, sig) =
                    if let Some(s) = self.functions.get(callee) {
                        (
                            false,
                            false,
                            s.returns_struct,
                            callee.clone(),
                            Some((s.params.clone(), s.ret_type.clone())),
                        )
                    } else if let Some((p, var, r, ln)) = self.extern_fns.get(callee) {
                        (true, *var, false, ln.clone(), Some((p.clone(), r.clone())))
                    } else {
                        (false, false, false, callee.clone(), None)
                    };

                match sig {
                    None => {
                        self.errors.push(Diagnostic::error(
                            "E0204",
                            Some(*callee_span),
                            format!("Ei '{}' function ta koi? Khuje pai nai!", callee),
                            format!("undefined function '{}'", callee),
                        ));
                        let typed_args = args
                            .iter()
                            .map(|a| self.check_expr(a, None, out))
                            .collect();
                        TypedExpr {
                            kind: TypedExprKind::Call {
                                callee: callee.clone(),
                                args: typed_args,
                                is_extern: false,
                                is_variadic: false,
                            },
                            ty: Type::I64,
                            span: expr.span,
                        }
                    }
                    Some((param_types, ret_type)) => {
                        let count_ok = if is_variadic {
                            args.len() >= param_types.len()
                        } else {
                            args.len() == param_types.len()
                        };
                        if !count_ok {
                            self.errors.push(Diagnostic::error(
                                "E0311",
                                Some(expr.span),
                                format!(
                                    "'{}' e {} ta argument lagbe, tumi {} ta diso!",
                                    callee,
                                    param_types.len(),
                                    args.len()
                                ),
                                format!(
                                    "function '{}' expects {} argument(s), found {}",
                                    callee,
                                    param_types.len(),
                                    args.len()
                                ),
                            ));
                        }
                        let mut typed_args = Vec::with_capacity(args.len() + usize::from(returns_struct));
                        let sret_tmp = if returns_struct {
                            let tmp = self.alloc_local(ret_type.clone(), true);
                            typed_args.push(TypedExpr {
                                kind: TypedExprKind::AddrOfLocal(tmp),
                                ty: Type::Pointer(Box::new(ret_type.clone())),
                                span: expr.span,
                            });
                            Some(tmp)
                        } else {
                            None
                        };
                        for (i, arg) in args.iter().enumerate() {
                            let exp_ty = param_types.get(i);
                            let mut ta = self.check_expr(arg, exp_ty, out);
                            // Auto-decay fixed arrays [T; N] -> *T when passed to functions
                            if let Type::Array { elem, .. } = &ta.ty {
                                if matches!(exp_ty, Some(Type::Pointer(_)) | Some(Type::Str) | None) {
                                    let elem = elem.clone();
                                    let addr = self.expr_to_addr(ta);
                                    ta = TypedExpr {
                                        kind: addr.kind,
                                        ty: Type::Pointer(elem),
                                        span: addr.span,
                                    };
                                }
                            }
                            if let Some(et) = exp_ty {
                                if !types_compatible(&ta.ty, et) {
                                    self.errors.push(Diagnostic::error(
                                        "E0312",
                                        Some(ta.span),
                                        format!(
                                            "'{}' er #{} argument e '{}' lagbe, tumi '{}' diso!",
                                            callee,
                                            i + 1,
                                            et.display_name(),
                                            ta.ty.display_name()
                                        ),
                                        format!(
                                            "argument #{} of '{}' expects '{}', found '{}'",
                                            i + 1,
                                            callee,
                                            et.display_name(),
                                            ta.ty.display_name()
                                        ),
                                    ));
                                }
                            }
                            typed_args.push(ta);
                        }
                        if let Some(tmp) = sret_tmp {
                            out.push(TypedStmt::Expr(TypedExpr {
                                kind: TypedExprKind::Call {
                                    callee: callee.clone(),
                                    args: typed_args,
                                    is_extern: false,
                                    is_variadic: false,
                                },
                                ty: Type::Pointer(Box::new(ret_type.clone())),
                                span: expr.span,
                            }));
                            TypedExpr {
                                kind: TypedExprKind::Var(tmp),
                                ty: ret_type,
                                span: expr.span,
                            }
                        } else {
                            TypedExpr {
                                kind: TypedExprKind::Call {
                                    callee: link_name,
                                    args: typed_args,
                                    is_extern,
                                    is_variadic,
                                },
                                ty: ret_type,
                                span: expr.span,
                            }
                        }
                    }
                }
            }
            ExprKind::Unary { op, expr: inner } => match op {
                UnaryOp::AddrOf => {
                    if let ExprKind::Ident(ref fname) = inner.kind {
                        if self.lookup_var(fname).is_none() && self.functions.contains_key(fname) {
                            return TypedExpr {
                                kind: TypedExprKind::AddrOfFunc(fname.clone()),
                                ty: Type::Pointer(Box::new(Type::U8)),
                                span: expr.span,
                            };
                        }
                    }
                    if let Some((addr, elem_ty)) = self.check_lvalue_addr(inner, out) {
                        TypedExpr {
                            kind: addr.kind,
                            ty: Type::Pointer(Box::new(elem_ty)),
                            span: expr.span,
                        }
                    } else {
                        TypedExpr {
                            kind: TypedExprKind::NullPtr,
                            ty: Type::Pointer(Box::new(Type::I64)),
                            span: expr.span,
                        }
                    }
                }
                UnaryOp::Deref => {
                    let tinner = self.check_expr(inner, None, out);
                    let elem_ty = match &tinner.ty {
                        Type::Pointer(elem) => elem.as_ref().clone(),
                        other => {
                            self.errors.push(Diagnostic::error(
                                "E0315",
                                Some(tinner.span),
                                format!(
                                    "'{}' pointer noy! Eke '*' diye dereference kora jabe na.",
                                    other.display_name()
                                ),
                                format!(
                                    "cannot dereference non-pointer type '{}'",
                                    other.display_name()
                                ),
                            ));
                            Type::I64
                        }
                    };
                    TypedExpr {
                        kind: TypedExprKind::Deref {
                            ptr: Box::new(tinner),
                            elem_ty: elem_ty.clone(),
                        },
                        ty: elem_ty,
                        span: expr.span,
                    }
                }
                UnaryOp::Neg | UnaryOp::BitNot => {
                    let typed_inner = self.check_expr(inner, expected, out);
                    if !typed_inner.ty.is_integer() {
                        self.errors.push(Diagnostic::error(
                            "E0305",
                            Some(expr.span),
                            format!(
                                "'{}' er upore ei operator boshano jay na!",
                                typed_inner.ty.display_name()
                            ),
                            format!(
                                "cannot apply unary operator to type '{}'",
                                typed_inner.ty.display_name()
                            ),
                        ));
                    }
                    let ty = typed_inner.ty.clone();
                    TypedExpr {
                        kind: TypedExprKind::Unary {
                            op: *op,
                            expr: Box::new(typed_inner),
                        },
                        ty,
                        span: expr.span,
                    }
                }
                UnaryOp::Not => {
                    let typed_inner = self.check_expr(inner, Some(&Type::Bool), out);
                    if typed_inner.ty != Type::Bool {
                        self.errors.push(Diagnostic::error(
                            "E0306",
                            Some(expr.span),
                            format!(
                                "'!' shudhu 'bool' er upore kaj kore, '{}' e noy!",
                                typed_inner.ty.display_name()
                            ),
                            format!(
                                "cannot apply unary '!' to type '{}'",
                                typed_inner.ty.display_name()
                            ),
                        ));
                    }
                    TypedExpr {
                        kind: TypedExprKind::Unary {
                            op: *op,
                            expr: Box::new(typed_inner),
                        },
                        ty: Type::Bool,
                        span: expr.span,
                    }
                }
            },
            ExprKind::Binary { op, lhs, rhs } => match op {
                BinaryOp::Add | BinaryOp::Sub => {
                    let tlhs = self.check_expr(lhs, expected, out);
                    // JS-style string concatenation: "hello " + x or x + " taka"
                    if *op == BinaryOp::Add && tlhs.ty == Type::Str {
                        let trhs = self.check_expr(rhs, None, out);
                        if trhs.ty == Type::Str || trhs.ty.is_integer() || trhs.ty == Type::Bool {
                            return TypedExpr {
                                kind: TypedExprKind::StrConcat {
                                    lhs: Box::new(tlhs),
                                    rhs: Box::new(trhs),
                                },
                                ty: Type::Str,
                                span: expr.span,
                            };
                        }
                    }
                    if let Type::Pointer(elem) = &tlhs.ty {
                        let trhs = self.check_expr(rhs, Some(&Type::I64), out);
                        if !trhs.ty.is_integer() {
                            self.errors.push(Diagnostic::error(
                                "E0307",
                                Some(expr.span),
                                format!(
                                    "Pointer er shathe '{}' jog/biyog kora jabe na!",
                                    trhs.ty.display_name()
                                ),
                                format!(
                                    "pointer arithmetic requires integer offset, found '{}'",
                                    trhs.ty.display_name()
                                ),
                            ));
                        }
                        let elem_size = elem.size_bytes_with(&self.structs);
                        let ptr_ty = tlhs.ty.clone();
                        return TypedExpr {
                            kind: TypedExprKind::PtrOffset {
                                ptr: Box::new(tlhs),
                                index: Box::new(trhs),
                                elem_size,
                                subtract: *op == BinaryOp::Sub,
                            },
                            ty: ptr_ty,
                            span: expr.span,
                        };
                    }
                    let trhs = self.check_expr(rhs, Some(&tlhs.ty), out);
                    if *op == BinaryOp::Add && trhs.ty == Type::Str {
                        if tlhs.ty.is_integer() || tlhs.ty == Type::Bool {
                            return TypedExpr {
                                kind: TypedExprKind::StrConcat {
                                    lhs: Box::new(tlhs),
                                    rhs: Box::new(trhs),
                                },
                                ty: Type::Str,
                                span: expr.span,
                            };
                        }
                    }
                    if !tlhs.ty.is_integer() || !trhs.ty.is_integer() {
                        self.errors.push(Diagnostic::error(
                            "E0307",
                            Some(expr.span),
                            format!(
                                "'{}' ar '{}' diye math kora jabe na!",
                                tlhs.ty.display_name(),
                                trhs.ty.display_name()
                            ),
                            format!(
                                "arithmetic operator requires integers, found '{}' and '{}'",
                                tlhs.ty.display_name(),
                                trhs.ty.display_name()
                            ),
                        ));
                    }
                    let ty = if expected.is_none()
                        && matches!(tlhs.ty, Type::I8 | Type::U8 | Type::I16 | Type::U16)
                    {
                        Type::I64
                    } else {
                        tlhs.ty.clone()
                    };
                    TypedExpr {
                        kind: TypedExprKind::Binary {
                            op: *op,
                            lhs: Box::new(tlhs),
                            rhs: Box::new(trhs),
                        },
                        ty,
                        span: expr.span,
                    }
                }
                BinaryOp::Mul
                | BinaryOp::Div
                | BinaryOp::Mod
                | BinaryOp::BitAnd
                | BinaryOp::BitOr
                | BinaryOp::BitXor
                | BinaryOp::Shl
                | BinaryOp::Shr => {
                    let tlhs = self.check_expr(lhs, expected, out);
                    let trhs = self.check_expr(rhs, Some(&tlhs.ty), out);
                    if !tlhs.ty.is_integer() || !trhs.ty.is_integer() {
                        self.errors.push(Diagnostic::error(
                            "E0307",
                            Some(expr.span),
                            format!(
                                "'{}' ar '{}' diye math kora jabe na!",
                                tlhs.ty.display_name(),
                                trhs.ty.display_name()
                            ),
                            format!(
                                "arithmetic/bitwise operator requires integers, found '{}' and '{}'",
                                tlhs.ty.display_name(),
                                trhs.ty.display_name()
                            ),
                        ));
                    }
                    if matches!(op, BinaryOp::Div | BinaryOp::Mod)
                        && matches!(trhs.kind, TypedExprKind::IntLit(0))
                    {
                        self.errors.push(Diagnostic::error(
                            "E0308",
                            Some(trhs.span),
                            "Zero (0) diye bhag korle universe fete jabe!",
                            "division or modulo by zero constant",
                        ));
                    }
                    let ty = if expected.is_none()
                        && matches!(tlhs.ty, Type::I8 | Type::U8 | Type::I16 | Type::U16)
                    {
                        Type::I64
                    } else {
                        tlhs.ty.clone()
                    };
                    TypedExpr {
                        kind: TypedExprKind::Binary {
                            op: *op,
                            lhs: Box::new(tlhs),
                            rhs: Box::new(trhs),
                        },
                        ty,
                        span: expr.span,
                    }
                }
                BinaryOp::Eq
                | BinaryOp::Neq
                | BinaryOp::Lt
                | BinaryOp::Lte
                | BinaryOp::Gt
                | BinaryOp::Gte => {
                    let tlhs = self.check_expr(lhs, None, out);
                    let trhs = self.check_expr(rhs, Some(&tlhs.ty), out);
                    if matches!(op, BinaryOp::Eq | BinaryOp::Neq)
                        && tlhs.ty == Type::Str
                        && trhs.ty == Type::Str
                    {
                        return TypedExpr {
                            kind: TypedExprKind::StrEq {
                                lhs: Box::new(tlhs),
                                rhs: Box::new(trhs),
                                negated: *op == BinaryOp::Neq,
                            },
                            ty: Type::Bool,
                            span: expr.span,
                        };
                    }
                    if !types_compatible(&tlhs.ty, &trhs.ty) {
                        self.errors.push(Diagnostic::error(
                            "E0309",
                            Some(expr.span),
                            format!(
                                "'{}' er shathe '{}' compare korba kemne?",
                                tlhs.ty.display_name(),
                                trhs.ty.display_name()
                            ),
                            format!(
                                "cannot compare '{}' with '{}'",
                                tlhs.ty.display_name(),
                                trhs.ty.display_name()
                            ),
                        ));
                    }
                    TypedExpr {
                        kind: TypedExprKind::Binary {
                            op: *op,
                            lhs: Box::new(tlhs),
                            rhs: Box::new(trhs),
                        },
                        ty: Type::Bool,
                        span: expr.span,
                    }
                }
                BinaryOp::And | BinaryOp::Or => {
                    let tlhs = self.check_expr(lhs, Some(&Type::Bool), out);
                    let trhs = self.check_expr(rhs, Some(&Type::Bool), out);
                    if tlhs.ty != Type::Bool || trhs.ty != Type::Bool {
                        self.errors.push(Diagnostic::error(
                            "E0310",
                            Some(expr.span),
                            "'&&' ba '||' er dui pashe 'bool' thakte hobe!",
                            "logical operators require boolean operands",
                        ));
                    }
                    TypedExpr {
                        kind: TypedExprKind::Binary {
                            op: *op,
                            lhs: Box::new(tlhs),
                            rhs: Box::new(trhs),
                        },
                        ty: Type::Bool,
                        span: expr.span,
                    }
                }
            },
        }
    }
}

fn guess_provisional_ret(stmts: &[Stmt], params: &[(String, Type)]) -> Type {
    let mut best: Option<Type> = None;
    for stmt in stmts {
        match stmt {
            Stmt::Return { value: Some(e), .. } => {
                let candidate = match &e.kind {
                    ExprKind::BoolLit(_) => Type::Bool,
                    ExprKind::StringLit(_) => Type::Str,
                    ExprKind::NullLit => Type::NullPtr,
                    ExprKind::Ident(name) => params
                        .iter()
                        .find(|(pn, _)| pn == name)
                        .map(|(_, t)| t.clone())
                        .unwrap_or(Type::I64),
                    ExprKind::Binary {
                        op:
                            BinaryOp::Eq
                            | BinaryOp::Neq
                            | BinaryOp::Lt
                            | BinaryOp::Lte
                            | BinaryOp::Gt
                            | BinaryOp::Gte
                            | BinaryOp::And
                            | BinaryOp::Or,
                        ..
                    }
                    | ExprKind::Unary {
                        op: UnaryOp::Not, ..
                    } => Type::Bool,
                    _ => Type::I64,
                };
                if matches!(candidate, Type::Pointer(_) | Type::Struct(_) | Type::Str | Type::Bool) {
                    return candidate;
                }
                if best.is_none() {
                    best = Some(candidate);
                }
            }
            Stmt::If {
                then_block,
                else_branch,
                ..
            } => {
                let t = guess_provisional_ret(&then_block.stmts, params);
                if matches!(t, Type::Pointer(_) | Type::Struct(_) | Type::Str | Type::Bool) {
                    return t;
                }
                if t != Type::Void && best.is_none() {
                    best = Some(t);
                }
                if let Some(eb) = else_branch {
                    let et = match eb {
                        ElseBranch::Block(b) => guess_provisional_ret(&b.stmts, params),
                        ElseBranch::If(nested) => {
                            guess_provisional_ret(&[nested.as_ref().clone()], params)
                        }
                    };
                    if matches!(et, Type::Pointer(_) | Type::Struct(_) | Type::Str | Type::Bool) {
                        return et;
                    }
                    if et != Type::Void && best.is_none() {
                        best = Some(et);
                    }
                }
            }
            Stmt::While { body, .. } | Stmt::Loop { body, .. } | Stmt::Block(body) => {
                let t = guess_provisional_ret(&body.stmts, params);
                if matches!(t, Type::Pointer(_) | Type::Struct(_) | Type::Str | Type::Bool) {
                    return t;
                }
                if t != Type::Void && best.is_none() {
                    best = Some(t);
                }
            }
            _ => {}
        }
    }
    best.unwrap_or(Type::Void)
}

fn stmts_always_terminate(stmts: &[TypedStmt]) -> bool {
    matches!(
        stmts.last(),
        Some(TypedStmt::Return(_) | TypedStmt::Break | TypedStmt::Continue)
    )
}

fn align_up(val: usize, align: usize) -> usize {
    if align == 0 {
        return val;
    }
    (val + align - 1) & !(align - 1)
}

fn types_compatible(actual: &Type, expected: &Type) -> bool {
    if actual == expected {
        return true;
    }
    if actual.is_integer() && expected.is_integer() {
        return true;
    }
    if matches!(
        (actual, expected),
        (Type::NullPtr, Type::Pointer(_))
            | (Type::Pointer(_), Type::NullPtr)
            | (Type::NullPtr, Type::Str)
            | (Type::Str, Type::NullPtr)
    ) {
        return true;
    }
    matches!(
        (actual, expected),
        (Type::Str, Type::Pointer(inner)) | (Type::Pointer(inner), Type::Str)
            if **inner == Type::U8
    )
}

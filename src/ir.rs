//! 3-Address Control-Flow-Graph Intermediate Representation (Cho IR).

use std::collections::HashMap;
use std::fmt::Write;

use crate::ast::{BinaryOp, UnaryOp};
use crate::codegen::Target;
use crate::types::{
    LocalInfo, Type, TypedExpr, TypedExprKind, TypedProgram, TypedStmt,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct VReg(pub u32);

#[derive(Debug, Clone)]
pub struct IrProgram {
    pub functions: Vec<IrFunction>,
    pub rodata: Vec<u8>,
    pub rodata_symbols: Vec<(String, usize)>,
}

impl IrProgram {
    pub fn dump(&self) -> String {
        let mut out = String::new();
        for f in &self.functions {
            let params_str: Vec<String> = f.params.iter().map(|p| format!("%{}", p.0)).collect();
            let _ = writeln!(
                out,
                "fn {}({}) [frame={}B]:",
                f.name,
                params_str.join(", "),
                f.frame_size
            );
            for bb in &f.blocks {
                let _ = writeln!(out, "  bb{}:", bb.id);
                for inst in &bb.insts {
                    let _ = writeln!(out, "    {}", inst.fmt_ir());
                }
                let _ = writeln!(out, "    {}", bb.term.fmt_ir());
            }
            out.push('\n');
        }
        out
    }
}

#[derive(Debug, Clone)]
pub struct IrFunction {
    pub name: String,
    pub params: Vec<VReg>,
    pub param_stack_offsets: Vec<Option<i32>>, // Some(offset) if param is addr-taken
    pub num_vregs: u32,
    pub frame_size: usize,
    pub blocks: Vec<BasicBlock>,
}

#[derive(Debug, Clone)]
pub struct BasicBlock {
    pub id: usize,
    pub insts: Vec<IrInst>,
    pub term: IrTerm,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IrUnaryOp {
    Neg,
    Not,
    BitNot,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IrBinOp {
    Add,
    Sub,
    Mul,
    Div,
    Mod,
    BitAnd,
    BitOr,
    BitXor,
    Shl,
    Shr { signed: bool },
    Eq,
    Neq,
    Lt,
    Lte,
    Gt,
    Gte,
}

#[derive(Debug, Clone)]
pub enum IrInst {
    ConstInt { dst: VReg, val: i64 },
    ConstStr { dst: VReg, sym: String },
    Copy { dst: VReg, src: VReg },
    Unary { dst: VReg, op: IrUnaryOp, src: VReg },
    Bin { dst: VReg, op: IrBinOp, lhs: VReg, rhs: VReg },
    AddrOfLocal { dst: VReg, offset: i32 },
    LoadLocal { dst: VReg, offset: i32, width: usize, signed: bool },
    StoreLocal { offset: i32, src: VReg, width: usize },
    LoadMem { dst: VReg, addr: VReg, width: usize, signed: bool },
    StoreMem { addr: VReg, val: VReg, width: usize },
    ZeroMem { addr: VReg, size: usize },
    CopyMem { dst: VReg, src: VReg, size: usize },
    AtomicAdd { dst: VReg, addr: VReg, val: VReg },
    Cast { dst: VReg, src: VReg, width: usize, signed: bool },
    Call {
        dst: Option<VReg>,
        callee: String,
        args: Vec<VReg>,
        is_extern: bool,
        is_variadic: bool,
    },
}

impl IrInst {
    pub fn dst(&self) -> Option<VReg> {
        match *self {
            IrInst::ConstInt { dst, .. }
            | IrInst::ConstStr { dst, .. }
            | IrInst::Copy { dst, .. }
            | IrInst::Unary { dst, .. }
            | IrInst::Bin { dst, .. }
            | IrInst::AddrOfLocal { dst, .. }
            | IrInst::LoadLocal { dst, .. }
            | IrInst::LoadMem { dst, .. }
            | IrInst::AtomicAdd { dst, .. }
            | IrInst::Cast { dst, .. } => Some(dst),
            IrInst::Call { dst, .. } => dst,
            IrInst::StoreLocal { .. }
            | IrInst::StoreMem { .. }
            | IrInst::ZeroMem { .. }
            | IrInst::CopyMem { .. } => None,
        }
    }

    pub fn is_pure(&self) -> bool {
        matches!(
            self,
            IrInst::ConstInt { .. }
                | IrInst::ConstStr { .. }
                | IrInst::Copy { .. }
                | IrInst::Unary { .. }
                | IrInst::Bin { .. }
                | IrInst::AddrOfLocal { .. }
                | IrInst::Cast { .. }
        )
    }

    pub fn for_each_use(&self, mut f: impl FnMut(VReg)) {
        match self {
            IrInst::ConstInt { .. } | IrInst::ConstStr { .. } | IrInst::AddrOfLocal { .. } | IrInst::LoadLocal { .. } => {}
            IrInst::Copy { src, .. }
            | IrInst::Unary { src, .. }
            | IrInst::StoreLocal { src, .. }
            | IrInst::Cast { src, .. } => f(*src),
            IrInst::Bin { lhs, rhs, .. } => {
                f(*lhs);
                f(*rhs);
            }
            IrInst::LoadMem { addr, .. } | IrInst::ZeroMem { addr, .. } => f(*addr),
            IrInst::StoreMem { addr, val, .. } => {
                f(*addr);
                f(*val);
            }
            IrInst::CopyMem { dst, src, .. } => {
                f(*dst);
                f(*src);
            }
            IrInst::AtomicAdd { addr, val, .. } => {
                f(*addr);
                f(*val);
            }
            IrInst::Call { args, .. } => {
                for a in args {
                    f(*a);
                }
            }
        }
    }

    pub fn fmt_ir(&self) -> String {
        match self {
            IrInst::ConstInt { dst, val } => format!("%{} = const {}", dst.0, val),
            IrInst::ConstStr { dst, sym } => format!("%{} = str @{}", dst.0, sym),
            IrInst::Copy { dst, src } => format!("%{} = copy %{}", dst.0, src.0),
            IrInst::Unary { dst, op, src } => format!("%{} = {:?} %{}", dst.0, op, src.0),
            IrInst::Bin { dst, op, lhs, rhs } => {
                format!("%{} = {:?} %{}, %{}", dst.0, op, lhs.0, rhs.0)
            }
            IrInst::AddrOfLocal { dst, offset } => format!("%{} = lea [rbp {:+}]", dst.0, offset),
            IrInst::LoadLocal { dst, offset, width, .. } => {
                format!("%{} = load{} [rbp {:+}]", dst.0, width, offset)
            }
            IrInst::StoreLocal { offset, src, width } => {
                format!("store{} [rbp {:+}], %{}", width, offset, src.0)
            }
            IrInst::LoadMem { dst, addr, width, .. } => {
                format!("%{} = load{} [%{}]", dst.0, width, addr.0)
            }
            IrInst::StoreMem { addr, val, width } => {
                format!("store{} [%{}], %{}", width, addr.0, val.0)
            }
            IrInst::ZeroMem { addr, size } => format!("zero [%{}], {}", addr.0, size),
            IrInst::CopyMem { dst, src, size } => format!("memcpy [%{}], [%{}], {}", dst.0, src.0, size),
            IrInst::AtomicAdd { dst, addr, val } => format!("%{} = atomic_add [%{}], %{}", dst.0, addr.0, val.0),
            IrInst::Cast { dst, src, width, signed } => {
                format!("%{} = cast_{}{} %{}", dst.0, if *signed { "i" } else { "u" }, width * 8, src.0)
            }
            IrInst::Call { dst, callee, args, .. } => {
                let a: Vec<String> = args.iter().map(|r| format!("%{}", r.0)).collect();
                if let Some(d) = dst {
                    format!("%{} = call {}({})", d.0, callee, a.join(", "))
                } else {
                    format!("call {}({})", callee, a.join(", "))
                }
            }
        }
    }
}

#[derive(Debug, Clone)]
pub enum IrTerm {
    Jump(usize),
    Branch {
        cond: VReg,
        then_bb: usize,
        else_bb: usize,
    },
    Ret(Option<VReg>),
    None,
}

impl IrTerm {
    pub fn fmt_ir(&self) -> String {
        match self {
            IrTerm::Jump(bb) => format!("jmp bb{}", bb),
            IrTerm::Branch {
                cond,
                then_bb,
                else_bb,
            } => format!("br %{}, bb{}, bb{}", cond.0, then_bb, else_bb),
            IrTerm::Ret(Some(v)) => format!("ret %{}", v.0),
            IrTerm::Ret(None) => "ret".to_string(),
            IrTerm::None => "<unterminated>".to_string(),
        }
    }
}

pub fn lower_program(program: &TypedProgram, target: Target) -> IrProgram {
    let mut rodata = Vec::new();
    let mut rodata_symbols = Vec::new();
    let mut rodata_map: HashMap<String, String> = HashMap::new();
    let mut functions = Vec::new();

    for func in &program.functions {
        let mut builder = IrBuilder {
            target,
            rodata: &mut rodata,
            rodata_symbols: &mut rodata_symbols,
            rodata_map: &mut rodata_map,
            locals: &func.locals,
            local_vregs: HashMap::new(),
            next_vreg: 0,
            blocks: Vec::new(),
            cur_bb: 0,
            loop_stack: Vec::new(),
        };
        let entry = builder.new_block();
        builder.cur_bb = entry;

        // Allocate VRegs for scalar non-addr-taken locals (including params)
        let mut params = Vec::new();
        let mut param_stack_offsets = Vec::new();
        for &(local, ref ty) in &func.params {
            let info = &func.locals[local];
            if !info.addr_taken && !ty.is_aggregate() {
                let vr = builder.new_vreg();
                builder.local_vregs.insert(local, vr);
                params.push(vr);
                param_stack_offsets.push(None);
            } else {
                let vr = builder.new_vreg();
                params.push(vr);
                param_stack_offsets.push(Some(info.offset));
                if ty.is_aggregate() {
                    let dst_addr = builder.new_vreg();
                    builder.emit(IrInst::AddrOfLocal {
                        dst: dst_addr,
                        offset: info.offset,
                    });
                    builder.emit(IrInst::CopyMem {
                        dst: dst_addr,
                        src: vr,
                        size: ty.size_bytes_with(&program.structs),
                    });
                } else {
                    builder.emit(IrInst::StoreLocal {
                        offset: info.offset,
                        src: vr,
                        width: ty.size_bytes(),
                    });
                }
            }
        }

        for (id, info) in func.locals.iter().enumerate() {
            if !info.addr_taken && !info.ty.is_aggregate() && !builder.local_vregs.contains_key(&id) {
                let vr = builder.new_vreg();
                builder.local_vregs.insert(id, vr);
            }
        }

        builder.lower_stmts(&func.stmts);

        if matches!(builder.blocks[builder.cur_bb].term, IrTerm::None) {
            if func.ret_type == Type::Void || func.name == "shuru" {
                let z = builder.new_vreg();
                builder.emit(IrInst::ConstInt { dst: z, val: 0 });
                builder.terminate(IrTerm::Ret(Some(z)));
            } else {
                builder.terminate(IrTerm::Ret(None));
            }
        }

        functions.push(IrFunction {
            name: func.name.clone(),
            params,
            param_stack_offsets,
            num_vregs: builder.next_vreg,
            frame_size: func.frame_size,
            blocks: builder.blocks,
        });
    }

    IrProgram {
        functions,
        rodata,
        rodata_symbols,
    }
}

struct IrBuilder<'a> {
    target: Target,
    rodata: &'a mut Vec<u8>,
    rodata_symbols: &'a mut Vec<(String, usize)>,
    rodata_map: &'a mut HashMap<String, String>,
    locals: &'a [LocalInfo],
    local_vregs: HashMap<usize, VReg>,
    next_vreg: u32,
    blocks: Vec<BasicBlock>,
    cur_bb: usize,
    loop_stack: Vec<(usize, usize)>, // (continue_bb, break_bb)
}

impl<'a> IrBuilder<'a> {
    fn new_vreg(&mut self) -> VReg {
        let v = VReg(self.next_vreg);
        self.next_vreg += 1;
        v
    }

    fn new_block(&mut self) -> usize {
        let id = self.blocks.len();
        self.blocks.push(BasicBlock {
            id,
            insts: Vec::new(),
            term: IrTerm::None,
        });
        id
    }

    fn emit(&mut self, inst: IrInst) {
        if matches!(self.blocks[self.cur_bb].term, IrTerm::None) {
            self.blocks[self.cur_bb].insts.push(inst);
        }
    }

    fn terminate(&mut self, term: IrTerm) {
        if matches!(self.blocks[self.cur_bb].term, IrTerm::None) {
            self.blocks[self.cur_bb].term = term;
        }
    }

    fn intern_string(&mut self, s: &str) -> String {
        if let Some(existing) = self.rodata_map.get(s) {
            return existing.clone();
        }
        let id = self.rodata_symbols.len();
        let sym = format!("l_cho_str_{}", id);
        let offset = self.rodata.len();
        self.rodata.extend_from_slice(s.as_bytes());
        self.rodata.push(0);
        self.rodata_symbols.push((sym.clone(), offset));
        self.rodata_map.insert(s.to_string(), sym.clone());
        sym
    }

    fn lower_bool_to_str(&mut self, b: VReg) -> VReg {
        let res = self.new_vreg();
        let true_bb = self.new_block();
        let false_bb = self.new_block();
        let merge_bb = self.new_block();
        let t_sym = self.intern_string("sotto");
        let f_sym = self.intern_string("mittha");

        self.terminate(IrTerm::Branch {
            cond: b,
            then_bb: true_bb,
            else_bb: false_bb,
        });

        self.cur_bb = true_bb;
        self.emit(IrInst::ConstStr {
            dst: res,
            sym: t_sym,
        });
        self.terminate(IrTerm::Jump(merge_bb));

        self.cur_bb = false_bb;
        self.emit(IrInst::ConstStr {
            dst: res,
            sym: f_sym,
        });
        self.terminate(IrTerm::Jump(merge_bb));

        self.cur_bb = merge_bb;
        res
    }

    fn lower_stmts(&mut self, stmts: &[TypedStmt]) {
        for stmt in stmts {
            if !matches!(self.blocks[self.cur_bb].term, IrTerm::None) {
                break;
            }
            self.lower_stmt(stmt);
        }
    }

    fn lower_stmt(&mut self, stmt: &TypedStmt) {
        match stmt {
            TypedStmt::VarDecl { local, value } | TypedStmt::Assign { local, value } => {
                let val_r = self.lower_expr(value);
                if let Some(&vr) = self.local_vregs.get(local) {
                    self.emit(IrInst::Copy { dst: vr, src: val_r });
                } else {
                    let info = &self.locals[*local];
                    self.emit(IrInst::StoreLocal {
                        offset: info.offset,
                        src: val_r,
                        width: info.ty.size_bytes(),
                    });
                }
            }
            TypedStmt::ZeroLocal { local, size } => {
                let addr = self.new_vreg();
                self.emit(IrInst::AddrOfLocal {
                    dst: addr,
                    offset: self.locals[*local].offset,
                });
                self.emit(IrInst::ZeroMem { addr, size: *size });
            }
            TypedStmt::ZeroMem { addr, size } => {
                let a = self.lower_expr(addr);
                self.emit(IrInst::ZeroMem {
                    addr: a,
                    size: *size,
                });
            }
            TypedStmt::CopyMem {
                dst_addr,
                src_addr,
                size,
            } => {
                let d = self.lower_expr(dst_addr);
                let s = self.lower_expr(src_addr);
                self.emit(IrInst::CopyMem {
                    dst: d,
                    src: s,
                    size: *size,
                });
            }
            TypedStmt::StorePtr {
                addr,
                value,
                elem_ty,
            } => {
                let a = self.lower_expr(addr);
                let v = self.lower_expr(value);
                self.emit(IrInst::StoreMem {
                    addr: a,
                    val: v,
                    width: elem_ty.size_bytes(),
                });
            }
            TypedStmt::If {
                cond,
                then_stmts,
                else_stmts,
            } => {
                if let Some(val) = crate::codegen::const_target_os_cond(cond, self.target) {
                    if val {
                        self.lower_stmts(then_stmts);
                    } else if let Some(el) = else_stmts {
                        self.lower_stmts(el);
                    }
                    return;
                }
                let c = self.lower_expr(cond);
                let then_bb = self.new_block();
                let else_bb = self.new_block();
                let merge_bb = if else_stmts.is_some() {
                    self.new_block()
                } else {
                    else_bb
                };

                self.terminate(IrTerm::Branch {
                    cond: c,
                    then_bb,
                    else_bb,
                });

                self.cur_bb = then_bb;
                self.lower_stmts(then_stmts);
                self.terminate(IrTerm::Jump(merge_bb));

                if let Some(estmts) = else_stmts {
                    self.cur_bb = else_bb;
                    self.lower_stmts(estmts);
                    self.terminate(IrTerm::Jump(merge_bb));
                }

                self.cur_bb = merge_bb;
            }
            TypedStmt::While { cond, body } => {
                let cond_bb = self.new_block();
                let body_bb = self.new_block();
                let exit_bb = self.new_block();

                self.terminate(IrTerm::Jump(cond_bb));

                self.cur_bb = cond_bb;
                let c = self.lower_expr(cond);
                self.terminate(IrTerm::Branch {
                    cond: c,
                    then_bb: body_bb,
                    else_bb: exit_bb,
                });

                self.cur_bb = body_bb;
                self.loop_stack.push((cond_bb, exit_bb));
                self.lower_stmts(body);
                self.loop_stack.pop();
                self.terminate(IrTerm::Jump(cond_bb));

                self.cur_bb = exit_bb;
            }
            TypedStmt::Loop { body } => {
                let body_bb = self.new_block();
                let exit_bb = self.new_block();

                self.terminate(IrTerm::Jump(body_bb));
                self.cur_bb = body_bb;
                self.loop_stack.push((body_bb, exit_bb));
                self.lower_stmts(body);
                self.loop_stack.pop();
                self.terminate(IrTerm::Jump(body_bb));

                self.cur_bb = exit_bb;
            }
            TypedStmt::Break => {
                if let Some(&(_, exit_bb)) = self.loop_stack.last() {
                    self.terminate(IrTerm::Jump(exit_bb));
                }
            }
            TypedStmt::Continue => {
                if let Some(&(cont_bb, _)) = self.loop_stack.last() {
                    self.terminate(IrTerm::Jump(cont_bb));
                }
            }
            TypedStmt::Block(stmts) => {
                self.lower_stmts(stmts);
            }
            TypedStmt::Return(expr) => {
                let ret_v = expr.as_ref().map(|e| self.lower_expr(e));
                self.terminate(IrTerm::Ret(ret_v));
            }
            TypedStmt::Expr(expr) => {
                let _ = self.lower_expr(expr);
            }
        }
    }

    fn lower_expr(&mut self, expr: &TypedExpr) -> VReg {
        match &expr.kind {
            TypedExprKind::IntLit(val) => {
                let d = self.new_vreg();
                self.emit(IrInst::ConstInt { dst: d, val: *val });
                d
            }
            TypedExprKind::BoolLit(b) => {
                let d = self.new_vreg();
                self.emit(IrInst::ConstInt {
                    dst: d,
                    val: if *b { 1 } else { 0 },
                });
                d
            }
            TypedExprKind::NullPtr => {
                let d = self.new_vreg();
                self.emit(IrInst::ConstInt { dst: d, val: 0 });
                d
            }
            TypedExprKind::TargetOs => {
                let d = self.new_vreg();
                self.emit(IrInst::ConstInt {
                    dst: d,
                    val: self.target.os_id(),
                });
                d
            }
            TypedExprKind::StrEq { lhs, rhs, negated } => {
                let l = self.lower_expr(lhs);
                let r = self.lower_expr(rhs);
                let cmp = self.new_vreg();
                self.emit(IrInst::Call {
                    dst: Some(cmp),
                    callee: "strcmp".to_string(),
                    args: vec![l, r],
                    is_extern: true,
                    is_variadic: false,
                });
                let z = self.new_vreg();
                self.emit(IrInst::ConstInt { dst: z, val: 0 });
                let d = self.new_vreg();
                self.emit(IrInst::Bin {
                    dst: d,
                    op: if *negated { IrBinOp::Neq } else { IrBinOp::Eq },
                    lhs: cmp,
                    rhs: z,
                });
                d
            }
            TypedExprKind::StrConcat { lhs, rhs } => {
                let l_val = self.lower_expr(lhs);
                let r_val = self.lower_expr(rhs);

                let (l_arg, l_fmt) = if lhs.ty == Type::Bool {
                    (self.lower_bool_to_str(l_val), "%s")
                } else if lhs.ty == Type::Str {
                    (l_val, "%s")
                } else if lhs.ty.is_signed_int() {
                    (l_val, "%lld")
                } else {
                    (l_val, "%llu")
                };

                let (r_arg, r_fmt) = if rhs.ty == Type::Bool {
                    (self.lower_bool_to_str(r_val), "%s")
                } else if rhs.ty == Type::Str {
                    (r_val, "%s")
                } else if rhs.ty.is_signed_int() {
                    (r_val, "%lld")
                } else {
                    (r_val, "%llu")
                };

                let fmt_str = format!("{}{}", l_fmt, r_fmt);
                let fmt_sym = self.intern_string(&fmt_str);
                let fmt_r = self.new_vreg();
                self.emit(IrInst::ConstStr {
                    dst: fmt_r,
                    sym: fmt_sym,
                });

                let zero1 = self.new_vreg();
                self.emit(IrInst::ConstInt { dst: zero1, val: 0 });
                let zero2 = self.new_vreg();
                self.emit(IrInst::ConstInt { dst: zero2, val: 0 });
                let len_r = self.new_vreg();
                self.emit(IrInst::Call {
                    dst: Some(len_r),
                    callee: "snprintf".to_string(),
                    args: vec![zero1, zero2, fmt_r, l_arg, r_arg],
                    is_extern: true,
                    is_variadic: true,
                });

                // Extend i32 return of snprintf to i64 size and add 1 for NUL terminator
                let len64 = self.new_vreg();
                self.emit(IrInst::Cast {
                    dst: len64,
                    src: len_r,
                    width: 4,
                    signed: true,
                });
                let one = self.new_vreg();
                self.emit(IrInst::ConstInt { dst: one, val: 1 });
                let size_r = self.new_vreg();
                self.emit(IrInst::Bin {
                    dst: size_r,
                    op: IrBinOp::Add,
                    lhs: len64,
                    rhs: one,
                });

                let buf_r = self.new_vreg();
                self.emit(IrInst::Call {
                    dst: Some(buf_r),
                    callee: "malloc".to_string(),
                    args: vec![size_r],
                    is_extern: true,
                    is_variadic: false,
                });

                self.emit(IrInst::Call {
                    dst: None,
                    callee: "snprintf".to_string(),
                    args: vec![buf_r, size_r, fmt_r, l_arg, r_arg],
                    is_extern: true,
                    is_variadic: true,
                });

                buf_r
            }
            TypedExprKind::PrintVal { expr, newline } => {
                let v = self.lower_expr(expr);
                let (fmt, arg) = if expr.ty == Type::Bool {
                    (if *newline { "%s\n" } else { "%s" }, self.lower_bool_to_str(v))
                } else if expr.ty == Type::Str {
                    (if *newline { "%s\n" } else { "%s" }, v)
                } else if expr.ty.is_signed_int() {
                    (if *newline { "%lld\n" } else { "%lld" }, v)
                } else if expr.ty.is_integer() {
                    (if *newline { "%llu\n" } else { "%llu" }, v)
                } else {
                    (if *newline { "%p\n" } else { "%p" }, v)
                };
                let fmt_sym = self.intern_string(fmt);
                let fmt_r = self.new_vreg();
                self.emit(IrInst::ConstStr {
                    dst: fmt_r,
                    sym: fmt_sym,
                });
                self.emit(IrInst::Call {
                    dst: None,
                    callee: "printf".to_string(),
                    args: vec![fmt_r, arg],
                    is_extern: true,
                    is_variadic: true,
                });
                let z = self.new_vreg();
                self.emit(IrInst::ConstInt { dst: z, val: 0 });
                z
            }
            TypedExprKind::StringLit(s) => {
                let sym = self.intern_string(s);
                let d = self.new_vreg();
                self.emit(IrInst::ConstStr { dst: d, sym });
                d
            }
            TypedExprKind::Var(local) => {
                if let Some(&vr) = self.local_vregs.get(local) {
                    vr
                } else {
                    let info = &self.locals[*local];
                    let d = self.new_vreg();
                    if info.ty.is_aggregate() {
                        self.emit(IrInst::AddrOfLocal {
                            dst: d,
                            offset: info.offset,
                        });
                    } else {
                        self.emit(IrInst::LoadLocal {
                            dst: d,
                            offset: info.offset,
                            width: info.ty.size_bytes(),
                            signed: info.ty.is_signed_int(),
                        });
                    }
                    d
                }
            }
            TypedExprKind::AddrOfLocal(local) => {
                let d = self.new_vreg();
                self.emit(IrInst::AddrOfLocal {
                    dst: d,
                    offset: self.locals[*local].offset,
                });
                d
            }
            TypedExprKind::AddrOfFunc(name) => {
                let sym = self.target.mangle_symbol(name);
                let d = self.new_vreg();
                self.emit(IrInst::ConstStr { dst: d, sym });
                d
            }
            TypedExprKind::AtomicAdd { ptr, delta } => {
                let addr = self.lower_expr(ptr);
                let val = self.lower_expr(delta);
                let dst = self.new_vreg();
                self.emit(IrInst::AtomicAdd { dst, addr, val });
                dst
            }
            TypedExprKind::ByteOffset { base, offset } => {
                let b = self.lower_expr(base);
                if *offset == 0 {
                    return b;
                }
                let off_r = self.new_vreg();
                self.emit(IrInst::ConstInt {
                    dst: off_r,
                    val: *offset as i64,
                });
                let d = self.new_vreg();
                self.emit(IrInst::Bin {
                    dst: d,
                    op: IrBinOp::Add,
                    lhs: b,
                    rhs: off_r,
                });
                d
            }
            TypedExprKind::Deref { ptr, elem_ty } => {
                let addr = self.lower_expr(ptr);
                if elem_ty.is_aggregate() {
                    addr
                } else {
                    let d = self.new_vreg();
                    self.emit(IrInst::LoadMem {
                        dst: d,
                        addr,
                        width: elem_ty.size_bytes(),
                        signed: elem_ty.is_signed_int(),
                    });
                    d
                }
            }
            TypedExprKind::PtrOffset {
                ptr,
                index,
                elem_size,
                subtract,
            } => {
                let p = self.lower_expr(ptr);
                let mut idx = self.lower_expr(index);
                if *elem_size > 1 {
                    let sz = self.new_vreg();
                    self.emit(IrInst::ConstInt {
                        dst: sz,
                        val: *elem_size as i64,
                    });
                    let scaled = self.new_vreg();
                    self.emit(IrInst::Bin {
                        dst: scaled,
                        op: IrBinOp::Mul,
                        lhs: idx,
                        rhs: sz,
                    });
                    idx = scaled;
                }
                let d = self.new_vreg();
                self.emit(IrInst::Bin {
                    dst: d,
                    op: if *subtract { IrBinOp::Sub } else { IrBinOp::Add },
                    lhs: p,
                    rhs: idx,
                });
                d
            }
            TypedExprKind::Cast { expr, target_ty } => {
                let s = self.lower_expr(expr);
                if target_ty.is_integer() || *target_ty == Type::Bool {
                    let w = target_ty.size_bytes();
                    if w == 8 {
                        return s;
                    }
                    let d = self.new_vreg();
                    self.emit(IrInst::Cast {
                        dst: d,
                        src: s,
                        width: w,
                        signed: target_ty.is_signed_int(),
                    });
                    d
                } else {
                    s
                }
            }
            TypedExprKind::Call {
                callee,
                args,
                is_extern,
                is_variadic,
            } => {
                let arg_regs: Vec<VReg> = args.iter().map(|a| self.lower_expr(a)).collect();
                let dst = if expr.ty == Type::Void {
                    None
                } else {
                    Some(self.new_vreg())
                };
                self.emit(IrInst::Call {
                    dst,
                    callee: callee.clone(),
                    args: arg_regs,
                    is_extern: *is_extern,
                    is_variadic: *is_variadic,
                });
                dst.unwrap_or_else(|| {
                    let z = self.new_vreg();
                    self.emit(IrInst::ConstInt { dst: z, val: 0 });
                    z
                })
            }
            TypedExprKind::Unary { op, expr: inner } => {
                let s = self.lower_expr(inner);
                let iop = match op {
                    UnaryOp::Neg => IrUnaryOp::Neg,
                    UnaryOp::Not => IrUnaryOp::Not,
                    UnaryOp::BitNot => IrUnaryOp::BitNot,
                    UnaryOp::AddrOf | UnaryOp::Deref => unreachable!(),
                };
                let d = self.new_vreg();
                self.emit(IrInst::Unary { dst: d, op: iop, src: s });
                d
            }
            TypedExprKind::Binary {
                op: BinaryOp::And,
                lhs,
                rhs,
            } => {
                let res = self.new_vreg();
                let l = self.lower_expr(lhs);
                let rhs_bb = self.new_block();
                let false_bb = self.new_block();
                let merge_bb = self.new_block();

                self.terminate(IrTerm::Branch {
                    cond: l,
                    then_bb: rhs_bb,
                    else_bb: false_bb,
                });

                self.cur_bb = rhs_bb;
                let r = self.lower_expr(rhs);
                let z = self.new_vreg();
                self.emit(IrInst::ConstInt { dst: z, val: 0 });
                let b = self.new_vreg();
                self.emit(IrInst::Bin {
                    dst: b,
                    op: IrBinOp::Neq,
                    lhs: r,
                    rhs: z,
                });
                self.emit(IrInst::Copy { dst: res, src: b });
                self.terminate(IrTerm::Jump(merge_bb));

                self.cur_bb = false_bb;
                self.emit(IrInst::ConstInt { dst: res, val: 0 });
                self.terminate(IrTerm::Jump(merge_bb));

                self.cur_bb = merge_bb;
                res
            }
            TypedExprKind::Binary {
                op: BinaryOp::Or,
                lhs,
                rhs,
            } => {
                let res = self.new_vreg();
                let l = self.lower_expr(lhs);
                let true_bb = self.new_block();
                let rhs_bb = self.new_block();
                let merge_bb = self.new_block();

                self.terminate(IrTerm::Branch {
                    cond: l,
                    then_bb: true_bb,
                    else_bb: rhs_bb,
                });

                self.cur_bb = true_bb;
                self.emit(IrInst::ConstInt { dst: res, val: 1 });
                self.terminate(IrTerm::Jump(merge_bb));

                self.cur_bb = rhs_bb;
                let r = self.lower_expr(rhs);
                let z = self.new_vreg();
                self.emit(IrInst::ConstInt { dst: z, val: 0 });
                let b = self.new_vreg();
                self.emit(IrInst::Bin {
                    dst: b,
                    op: IrBinOp::Neq,
                    lhs: r,
                    rhs: z,
                });
                self.emit(IrInst::Copy { dst: res, src: b });
                self.terminate(IrTerm::Jump(merge_bb));

                self.cur_bb = merge_bb;
                res
            }
            TypedExprKind::Binary { op, lhs, rhs } => {
                let l = self.lower_expr(lhs);
                let r = self.lower_expr(rhs);
                let iop = match op {
                    BinaryOp::Add => IrBinOp::Add,
                    BinaryOp::Sub => IrBinOp::Sub,
                    BinaryOp::Mul => IrBinOp::Mul,
                    BinaryOp::Div => IrBinOp::Div,
                    BinaryOp::Mod => IrBinOp::Mod,
                    BinaryOp::BitAnd => IrBinOp::BitAnd,
                    BinaryOp::BitOr => IrBinOp::BitOr,
                    BinaryOp::BitXor => IrBinOp::BitXor,
                    BinaryOp::Shl => IrBinOp::Shl,
                    BinaryOp::Shr => IrBinOp::Shr {
                        signed: lhs.ty.is_signed_int(),
                    },
                    BinaryOp::Eq => IrBinOp::Eq,
                    BinaryOp::Neq => IrBinOp::Neq,
                    BinaryOp::Lt => IrBinOp::Lt,
                    BinaryOp::Lte => IrBinOp::Lte,
                    BinaryOp::Gt => IrBinOp::Gt,
                    BinaryOp::Gte => IrBinOp::Gte,
                    BinaryOp::And | BinaryOp::Or => unreachable!(),
                };
                let d = self.new_vreg();
                self.emit(IrInst::Bin {
                    dst: d,
                    op: iop,
                    lhs: l,
                    rhs: r,
                });
                d
            }
        }
    }
}

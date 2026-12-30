//! Code generation coordinator: lowers typed cho-lang AST directly into raw x86-64 machine code.

pub mod elf;
pub mod elf_exec;
pub mod ir_emit;
pub mod macho;
pub mod regalloc;
pub mod x86_64;

use std::collections::{HashMap, HashSet};

use crate::ast::{BinaryOp, UnaryOp};
use crate::codegen::x86_64::{Cond, Label, Reg, X64Assembler};
use crate::types::{
    LocalInfo, StructLayout, Type, TypedExpr, TypedExprKind, TypedFunction, TypedProgram, TypedStmt,
};

const ARG_REGS: [Reg; 6] = [Reg::Rdi, Reg::Rsi, Reg::Rdx, Reg::Rcx, Reg::R8, Reg::R9];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    MacosX64,
    LinuxX64,
}

impl Target {
    pub fn host() -> Self {
        if cfg!(target_os = "macos") {
            Target::MacosX64
        } else {
            Target::LinuxX64
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "macos-x64" | "darwin-x64" | "macos" => Some(Target::MacosX64),
            "linux-x64" | "linux" => Some(Target::LinuxX64),
            _ => None,
        }
    }

    pub fn mangle_symbol(self, name: &str) -> String {
        let base = if name == "shuru" { "main" } else { name };
        match self {
            Target::MacosX64 => format!("_{}", base),
            Target::LinuxX64 => base.to_string(),
        }
    }

    pub fn os_id(self) -> i64 {
        match self {
            Target::MacosX64 => 0,
            Target::LinuxX64 => 1,
        }
    }
}

#[derive(Debug, Clone)]
pub struct SymbolDef {
    pub name: String,
    pub offset: usize,
}

#[derive(Debug, Clone)]
pub struct RodataSym {
    pub name: String,
    pub offset: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RelocKind {
    CallBranch,
    RipRelativeData,
}

#[derive(Debug, Clone)]
pub struct Relocation {
    pub offset: usize,
    pub symbol: String,
    pub kind: RelocKind,
}

#[derive(Debug, Clone)]
pub struct CompiledModule {
    pub code: Vec<u8>,
    pub rodata: Vec<u8>,
    pub symbols: Vec<SymbolDef>,
    pub rodata_symbols: Vec<RodataSym>,
    pub extern_symbols: Vec<String>,
    pub relocations: Vec<Relocation>,
}

pub fn const_target_os_cond(expr: &TypedExpr, target: Target) -> Option<bool> {
    let os_id = match target {
        Target::MacosX64 => 0,
        Target::LinuxX64 => 1,
    };
    match &expr.kind {
        TypedExprKind::BoolLit(b) => Some(*b),
        TypedExprKind::Binary { op, lhs, rhs } => {
            let l = match &lhs.kind {
                TypedExprKind::TargetOs => os_id,
                TypedExprKind::IntLit(v) => *v,
                _ => return None,
            };
            let r = match &rhs.kind {
                TypedExprKind::TargetOs => os_id,
                TypedExprKind::IntLit(v) => *v,
                _ => return None,
            };
            match op {
                BinaryOp::Eq => Some(l == r),
                BinaryOp::Neq => Some(l != r),
                _ => None,
            }
        }
        _ => None,
    }
}

pub fn compile_program(program: &TypedProgram, target: Target) -> CompiledModule {
    let mut asm = X64Assembler::new();
    let mut rodata = Vec::new();
    let mut rodata_symbols = Vec::new();
    let mut rodata_map: HashMap<String, String> = HashMap::new();
    let mut symbols = Vec::new();
    let mut extern_symbols = Vec::new();
    let mut extern_seen = HashSet::new();
    let mut relocations = Vec::new();
    let mut fn_labels: HashMap<String, Label> = HashMap::new();

    for func in &program.functions {
        fn_labels.insert(func.name.clone(), asm.new_label());
    }

    for func in &program.functions {
        while asm.offset() % 16 != 0 {
            asm.nop();
        }
        let label = fn_labels[&func.name];
        asm.bind_label(label);

        let offset = asm.offset();
        symbols.push(SymbolDef {
            name: target.mangle_symbol(&func.name),
            offset,
        });

        let mut fcg = FnCodegen {
            target,
            asm: &mut asm,
            rodata: &mut rodata,
            rodata_symbols: &mut rodata_symbols,
            rodata_map: &mut rodata_map,
            extern_symbols: &mut extern_symbols,
            extern_seen: &mut extern_seen,
            relocations: &mut relocations,
            fn_labels: &fn_labels,
            structs: &program.structs,
            locals: &func.locals,
            epilogue_label: Label(0),
            loop_stack: Vec::new(),
            stack_depth: 0,
        };
        fcg.epilogue_label = fcg.asm.new_label();
        fcg.compile_function(func);
    }

    CompiledModule {
        code: asm.into_bytes(),
        rodata,
        symbols,
        rodata_symbols,
        extern_symbols,
        relocations,
    }
}

struct FnCodegen<'a> {
    target: Target,
    asm: &'a mut X64Assembler,
    rodata: &'a mut Vec<u8>,
    rodata_symbols: &'a mut Vec<RodataSym>,
    rodata_map: &'a mut HashMap<String, String>,
    extern_symbols: &'a mut Vec<String>,
    extern_seen: &'a mut HashSet<String>,
    relocations: &'a mut Vec<Relocation>,
    fn_labels: &'a HashMap<String, Label>,
    structs: &'a HashMap<String, StructLayout>,
    locals: &'a [LocalInfo],
    epilogue_label: Label,
    loop_stack: Vec<(Label, Label)>,
    stack_depth: usize,
}

impl<'a> FnCodegen<'a> {
    fn local_offset(&self, local: usize) -> i32 {
        self.locals[local].offset
    }

    fn intern_string(&mut self, s: &str) -> String {
        if let Some(existing) = self.rodata_map.get(s) {
            return existing.clone();
        }
        let id = self.rodata_symbols.len();
        let sym_name = format!("l_cho_str_{}", id);
        let offset = self.rodata.len();
        self.rodata.extend_from_slice(s.as_bytes());
        self.rodata.push(0);
        self.rodata_symbols.push(RodataSym {
            name: sym_name.clone(),
            offset,
        });
        self.rodata_map.insert(s.to_string(), sym_name.clone());
        sym_name
    }

    fn record_extern(&mut self, mangled: &str) {
        if self.extern_seen.insert(mangled.to_string()) {
            self.extern_symbols.push(mangled.to_string());
        }
    }

    fn bool_rax_to_str(&mut self) {
        let t_sym = self.intern_string("sotto");
        let f_sym = self.intern_string("mittha");
        let false_lbl = self.asm.new_label();
        let end_lbl = self.asm.new_label();
        self.asm.test_rr(Reg::Rax, Reg::Rax);
        self.asm.jcc(Cond::E, false_lbl);
        let p_t = self.asm.lea_rip_rel32(Reg::Rax);
        self.relocations.push(Relocation {
            offset: p_t,
            symbol: t_sym,
            kind: RelocKind::RipRelativeData,
        });
        self.asm.jmp(end_lbl);
        self.asm.bind_label(false_lbl);
        let p_f = self.asm.lea_rip_rel32(Reg::Rax);
        self.relocations.push(Relocation {
            offset: p_f,
            symbol: f_sym,
            kind: RelocKind::RipRelativeData,
        });
        self.asm.bind_label(end_lbl);
    }

    fn compile_function(&mut self, func: &TypedFunction) {
        self.asm.push(Reg::Rbp);
        self.asm.mov_rr(Reg::Rbp, Reg::Rsp);

        if func.frame_size > 0 {
            self.asm.sub_ri32(Reg::Rsp, func.frame_size as i32);
        }

        for (i, (local, ty)) in func.params.iter().enumerate() {
            if ty.is_aggregate() {
                let sz = ty.size_bytes_with(self.structs);
                if i < ARG_REGS.len() {
                    self.asm.mov_rr(Reg::Rsi, ARG_REGS[i]);
                } else {
                    let caller_disp = 16 + 8 * ((i - ARG_REGS.len()) as i32);
                    self.asm.load_rbp(Reg::Rsi, caller_disp);
                }
                if sz > 0 {
                    // Save remaining arg regs only if we actually call rep movsb with Rdi/Rsi/Rcx
                    for &ar in &ARG_REGS[(i + 1).min(ARG_REGS.len())..] {
                        self.asm.push(ar);
                    }
                    self.asm.lea_rbp(Reg::Rdi, self.local_offset(*local));
                    self.asm.mov_ri(Reg::Rcx, sz as i64);
                    self.asm.rep_movsb();
                    for &ar in ARG_REGS[(i + 1).min(ARG_REGS.len())..].iter().rev() {
                        self.asm.pop(ar);
                    }
                }
            } else if i < ARG_REGS.len() {
                self.asm.store_rbp(self.local_offset(*local), ARG_REGS[i]);
            } else {
                let caller_disp = 16 + 8 * ((i - ARG_REGS.len()) as i32);
                self.asm.load_rbp(Reg::Rax, caller_disp);
                self.asm.store_rbp(self.local_offset(*local), Reg::Rax);
            }
        }

        self.compile_stmts(&func.stmts);

        if func.ret_type == Type::Void || func.name == "shuru" {
            self.asm.mov_ri(Reg::Rax, 0);
        }

        self.asm.bind_label(self.epilogue_label);
        self.asm.mov_rr(Reg::Rsp, Reg::Rbp);
        self.asm.pop(Reg::Rbp);
        self.asm.ret();
    }

    fn compile_stmts(&mut self, stmts: &[TypedStmt]) {
        for stmt in stmts {
            self.compile_stmt(stmt);
        }
    }

    fn compile_stmt(&mut self, stmt: &TypedStmt) {
        match stmt {
            TypedStmt::VarDecl { local, value } | TypedStmt::Assign { local, value } => {
                self.compile_expr(value);
                self.asm.store_rbp(self.local_offset(*local), Reg::Rax);
            }
            TypedStmt::ZeroLocal { local, size } => {
                if *size > 0 {
                    self.asm.lea_rbp(Reg::Rdi, self.local_offset(*local));
                    self.asm.mov_ri(Reg::Rax, 0);
                    self.asm.mov_ri(Reg::Rcx, *size as i64);
                    self.asm.rep_stosb();
                }
            }
            TypedStmt::ZeroMem { addr, size } => {
                if *size > 0 {
                    self.compile_expr(addr);
                    self.asm.mov_rr(Reg::Rdi, Reg::Rax);
                    self.asm.mov_ri(Reg::Rax, 0);
                    self.asm.mov_ri(Reg::Rcx, *size as i64);
                    self.asm.rep_stosb();
                }
            }
            TypedStmt::CopyMem {
                dst_addr,
                src_addr,
                size,
            } => {
                if *size > 0 {
                    self.compile_expr(dst_addr);
                    self.asm.push(Reg::Rax);
                    self.stack_depth += 1;
                    self.compile_expr(src_addr);
                    self.asm.mov_rr(Reg::Rsi, Reg::Rax);
                    self.asm.pop(Reg::Rdi);
                    self.stack_depth -= 1;
                    self.asm.mov_ri(Reg::Rcx, *size as i64);
                    self.asm.rep_movsb();
                }
            }
            TypedStmt::StorePtr {
                addr,
                value,
                elem_ty,
            } => {
                self.compile_expr(addr);
                self.asm.push(Reg::Rax);
                self.stack_depth += 1;
                self.compile_expr(value);
                self.asm.pop(Reg::Rcx);
                self.stack_depth -= 1;
                self.asm.store_mem(Reg::Rcx, Reg::Rax, elem_ty.size_bytes());
            }
            TypedStmt::If {
                cond,
                then_stmts,
                else_stmts,
            } => {
                if let Some(val) = const_target_os_cond(cond, self.target) {
                    if val {
                        self.compile_stmts(then_stmts);
                    } else if let Some(el) = else_stmts {
                        self.compile_stmts(el);
                    }
                    return;
                }
                let else_label = self.asm.new_label();
                let end_label = self.asm.new_label();

                self.compile_expr(cond);
                self.asm.test_rr(Reg::Rax, Reg::Rax);
                self.asm.jcc(Cond::E, else_label);

                self.compile_stmts(then_stmts);
                if else_stmts.is_some() {
                    self.asm.jmp(end_label);
                }

                self.asm.bind_label(else_label);
                if let Some(estmts) = else_stmts {
                    self.compile_stmts(estmts);
                    self.asm.bind_label(end_label);
                }
            }
            TypedStmt::While { cond, body } => {
                let start_label = self.asm.new_label();
                let end_label = self.asm.new_label();

                self.asm.bind_label(start_label);
                self.compile_expr(cond);
                self.asm.test_rr(Reg::Rax, Reg::Rax);
                self.asm.jcc(Cond::E, end_label);

                self.loop_stack.push((start_label, end_label));
                self.compile_stmts(body);
                self.loop_stack.pop();

                self.asm.jmp(start_label);
                self.asm.bind_label(end_label);
            }
            TypedStmt::Loop { body } => {
                let start_label = self.asm.new_label();
                let end_label = self.asm.new_label();

                self.asm.bind_label(start_label);
                self.loop_stack.push((start_label, end_label));
                self.compile_stmts(body);
                self.loop_stack.pop();

                self.asm.jmp(start_label);
                self.asm.bind_label(end_label);
            }
            TypedStmt::Break => {
                if let Some(&(_, break_label)) = self.loop_stack.last() {
                    self.asm.jmp(break_label);
                }
            }
            TypedStmt::Continue => {
                if let Some(&(continue_label, _)) = self.loop_stack.last() {
                    self.asm.jmp(continue_label);
                }
            }
            TypedStmt::Block(stmts) => {
                self.compile_stmts(stmts);
            }
            TypedStmt::Return(expr) => {
                if let Some(e) = expr {
                    self.compile_expr(e);
                } else {
                    self.asm.mov_ri(Reg::Rax, 0);
                }
                self.asm.jmp(self.epilogue_label);
            }
            TypedStmt::Expr(e) => {
                self.compile_expr(e);
            }
        }
    }

    fn compile_expr(&mut self, expr: &TypedExpr) {
        match &expr.kind {
            TypedExprKind::IntLit(val) => {
                self.asm.mov_ri(Reg::Rax, *val);
            }
            TypedExprKind::BoolLit(b) => {
                self.asm.mov_ri(Reg::Rax, if *b { 1 } else { 0 });
            }
            TypedExprKind::NullPtr => {
                self.asm.mov_ri(Reg::Rax, 0);
            }
            TypedExprKind::TargetOs => {
                self.asm.mov_ri(Reg::Rax, self.target.os_id());
            }
            TypedExprKind::StrEq { lhs, rhs, negated } => {
                self.compile_expr(lhs);
                self.asm.push(Reg::Rax);
                self.stack_depth += 1;
                self.compile_expr(rhs);
                self.asm.mov_rr(Reg::Rsi, Reg::Rax);
                self.asm.pop(Reg::Rdi);
                self.stack_depth -= 1;
                let padded = self.stack_depth % 2 != 0;
                if padded {
                    self.asm.sub_ri32(Reg::Rsp, 8);
                }
                self.emit_call_target("strcmp", true, false);
                if padded {
                    self.asm.add_ri32(Reg::Rsp, 8);
                }
                self.asm.cast_rax(4, true);
                self.asm.test_rr(Reg::Rax, Reg::Rax);
                self.asm.setcc_rax(if *negated { Cond::Ne } else { Cond::E });
            }
            TypedExprKind::StrConcat { lhs, rhs } => {
                let (l_fmt, l_is_bool) = if lhs.ty == Type::Bool {
                    ("%s", true)
                } else if lhs.ty == Type::Str {
                    ("%s", false)
                } else if lhs.ty.is_signed_int() {
                    ("%lld", false)
                } else {
                    ("%llu", false)
                };
                let (r_fmt, r_is_bool) = if rhs.ty == Type::Bool {
                    ("%s", true)
                } else if rhs.ty == Type::Str {
                    ("%s", false)
                } else if rhs.ty.is_signed_int() {
                    ("%lld", false)
                } else {
                    ("%llu", false)
                };

                // Evaluate lhs (converting bool to "sotto"/"mittha" if needed)
                self.compile_expr(lhs);
                if l_is_bool {
                    self.bool_rax_to_str();
                }
                self.asm.push(Reg::Rax);
                self.stack_depth += 1;

                // Evaluate rhs
                self.compile_expr(rhs);
                if r_is_bool {
                    self.bool_rax_to_str();
                }
                self.asm.push(Reg::Rax);
                self.stack_depth += 1;

                let fmt = format!("{}{}", l_fmt, r_fmt);
                let fmt_sym = self.intern_string(&fmt);

                // First call: snprintf(NULL, 0, fmt, lhs, rhs)
                let padded = self.stack_depth % 2 != 0;
                if padded {
                    self.asm.sub_ri32(Reg::Rsp, 8);
                }
                self.asm.load_rsp(Reg::Rcx, if padded { 16 } else { 8 }); // lhs
                self.asm.load_rsp(Reg::R8, if padded { 8 } else { 0 });  // rhs
                let p1 = self.asm.lea_rip_rel32(Reg::Rdx);
                self.relocations.push(Relocation {
                    offset: p1,
                    symbol: fmt_sym.clone(),
                    kind: RelocKind::RipRelativeData,
                });
                self.asm.mov_ri(Reg::Rdi, 0);
                self.asm.mov_ri(Reg::Rsi, 0);
                self.emit_call_target("snprintf", true, true);
                if padded {
                    self.asm.add_ri32(Reg::Rsp, 8);
                }

                // size = len + 1
                self.asm.cast_rax(4, true);
                self.asm.add_ri32(Reg::Rax, 1);
                self.asm.push(Reg::Rax); // save size
                self.stack_depth += 1;

                // malloc(size)
                self.asm.mov_rr(Reg::Rdi, Reg::Rax);
                let padded2 = self.stack_depth % 2 != 0;
                if padded2 {
                    self.asm.sub_ri32(Reg::Rsp, 8);
                }
                self.emit_call_target("malloc", true, false);
                if padded2 {
                    self.asm.add_ri32(Reg::Rsp, 8);
                }

                // Save buf on stack, then call snprintf(buf, size, fmt, lhs, rhs)
                self.asm.push(Reg::Rax); // [0]=buf, [8]=size, [16]=rhs, [24]=lhs
                self.stack_depth += 1;
                let padded3 = self.stack_depth % 2 != 0;
                if padded3 {
                    self.asm.sub_ri32(Reg::Rsp, 8);
                }
                let base_d = if padded3 { 8 } else { 0 };
                self.asm.load_rsp(Reg::Rdi, base_d);      // buf
                self.asm.load_rsp(Reg::Rsi, base_d + 8);  // size
                self.asm.load_rsp(Reg::Rcx, base_d + 24); // lhs
                self.asm.load_rsp(Reg::R8, base_d + 16);  // rhs
                let p2 = self.asm.lea_rip_rel32(Reg::Rdx);
                self.relocations.push(Relocation {
                    offset: p2,
                    symbol: fmt_sym,
                    kind: RelocKind::RipRelativeData,
                });
                self.emit_call_target("snprintf", true, true);
                if padded3 {
                    self.asm.add_ri32(Reg::Rsp, 8);
                }

                // Pop buf into RAX and drop size, rhs, lhs
                self.asm.pop(Reg::Rax);
                self.asm.add_ri32(Reg::Rsp, 24);
                self.stack_depth -= 4;
            }
            TypedExprKind::PrintVal { expr, newline } => {
                self.compile_expr(expr);
                let fmt = if expr.ty == Type::Bool {
                    self.bool_rax_to_str();
                    if *newline { "%s\n" } else { "%s" }
                } else if expr.ty == Type::Str {
                    if *newline { "%s\n" } else { "%s" }
                } else if expr.ty.is_signed_int() {
                    if *newline { "%lld\n" } else { "%lld" }
                } else if expr.ty.is_integer() {
                    if *newline { "%llu\n" } else { "%llu" }
                } else {
                    if *newline { "%p\n" } else { "%p" }
                };
                self.asm.mov_rr(Reg::Rsi, Reg::Rax);
                let fmt_sym = self.intern_string(fmt);
                let patch = self.asm.lea_rip_rel32(Reg::Rdi);
                self.relocations.push(Relocation {
                    offset: patch,
                    symbol: fmt_sym,
                    kind: RelocKind::RipRelativeData,
                });
                let padded = self.stack_depth % 2 != 0;
                if padded {
                    self.asm.sub_ri32(Reg::Rsp, 8);
                }
                self.emit_call_target("printf", true, true);
                if padded {
                    self.asm.add_ri32(Reg::Rsp, 8);
                }
            }
            TypedExprKind::StringLit(s) => {
                let sym = self.intern_string(s);
                let patch = self.asm.lea_rip_rel32(Reg::Rax);
                self.relocations.push(Relocation {
                    offset: patch,
                    symbol: sym,
                    kind: RelocKind::RipRelativeData,
                });
            }
            TypedExprKind::Var(local) => {
                if self.locals[*local].ty.is_aggregate() {
                    self.asm.lea_rbp(Reg::Rax, self.local_offset(*local));
                } else {
                    self.asm.load_rbp(Reg::Rax, self.local_offset(*local));
                }
            }
            TypedExprKind::AddrOfLocal(local) => {
                self.asm.lea_rbp(Reg::Rax, self.local_offset(*local));
            }
            TypedExprKind::AddrOfFunc(name) => {
                let sym = self.target.mangle_symbol(name);
                let patch = self.asm.lea_rip_rel32(Reg::Rax);
                self.relocations.push(Relocation {
                    offset: patch,
                    symbol: sym,
                    kind: RelocKind::RipRelativeData,
                });
            }
            TypedExprKind::AtomicAdd { ptr, delta } => {
                self.compile_expr(ptr);
                self.asm.push(Reg::Rax);
                self.stack_depth += 1;
                self.compile_expr(delta);
                self.asm.pop(Reg::Rcx);
                self.stack_depth -= 1;
                self.asm.lock_xadd_64(Reg::Rcx, Reg::Rax);
            }
            TypedExprKind::ByteOffset { base, offset } => {
                self.compile_expr(base);
                if *offset > 0 {
                    self.asm.add_ri32(Reg::Rax, *offset as i32);
                }
            }
            TypedExprKind::Deref { ptr, elem_ty } => {
                self.compile_expr(ptr);
                if !elem_ty.is_aggregate() {
                    self.asm.load_mem(
                        Reg::Rax,
                        Reg::Rax,
                        elem_ty.size_bytes(),
                        elem_ty.is_signed_int(),
                    );
                }
            }
            TypedExprKind::PtrOffset {
                ptr,
                index,
                elem_size,
                subtract,
            } => {
                self.compile_expr(ptr);
                self.asm.push(Reg::Rax);
                self.stack_depth += 1;
                self.compile_expr(index);
                if *elem_size > 1 {
                    self.asm.mov_ri(Reg::Rcx, *elem_size as i64);
                    self.asm.imul_rr(Reg::Rax, Reg::Rcx);
                }
                self.asm.mov_rr(Reg::Rcx, Reg::Rax);
                self.asm.pop(Reg::Rax);
                self.stack_depth -= 1;
                if *subtract {
                    self.asm.sub_rr(Reg::Rax, Reg::Rcx);
                } else {
                    self.asm.add_rr(Reg::Rax, Reg::Rcx);
                }
            }
            TypedExprKind::Cast { expr, target_ty } => {
                self.compile_expr(expr);
                if target_ty.is_integer() || *target_ty == Type::Bool {
                    self.asm
                        .cast_rax(target_ty.size_bytes(), target_ty.is_signed_int());
                }
            }
            TypedExprKind::Call {
                callee,
                args,
                is_extern,
                is_variadic,
            } => {
                self.compile_call(callee, args, *is_extern, *is_variadic);
            }
            TypedExprKind::Unary { op, expr: inner } => {
                self.compile_expr(inner);
                match op {
                    UnaryOp::Neg => self.asm.neg(Reg::Rax),
                    UnaryOp::Not => self.asm.xor_ri32(Reg::Rax, 1),
                    UnaryOp::BitNot => self.asm.not_reg(Reg::Rax),
                    UnaryOp::AddrOf | UnaryOp::Deref => unreachable!("lowered separately"),
                }
            }
            TypedExprKind::Binary {
                op: BinaryOp::And,
                lhs,
                rhs,
            } => {
                let false_label = self.asm.new_label();
                let end_label = self.asm.new_label();
                self.compile_expr(lhs);
                self.asm.test_rr(Reg::Rax, Reg::Rax);
                self.asm.jcc(Cond::E, false_label);
                self.compile_expr(rhs);
                self.asm.test_rr(Reg::Rax, Reg::Rax);
                self.asm.setcc_rax(Cond::Ne);
                self.asm.jmp(end_label);
                self.asm.bind_label(false_label);
                self.asm.mov_ri(Reg::Rax, 0);
                self.asm.bind_label(end_label);
            }
            TypedExprKind::Binary {
                op: BinaryOp::Or,
                lhs,
                rhs,
            } => {
                let true_label = self.asm.new_label();
                let end_label = self.asm.new_label();
                self.compile_expr(lhs);
                self.asm.test_rr(Reg::Rax, Reg::Rax);
                self.asm.jcc(Cond::Ne, true_label);
                self.compile_expr(rhs);
                self.asm.test_rr(Reg::Rax, Reg::Rax);
                self.asm.setcc_rax(Cond::Ne);
                self.asm.jmp(end_label);
                self.asm.bind_label(true_label);
                self.asm.mov_ri(Reg::Rax, 1);
                self.asm.bind_label(end_label);
            }
            TypedExprKind::Binary { op, lhs, rhs } => {
                let signed = lhs.ty.is_signed_int();
                self.compile_expr(lhs);
                self.asm.push(Reg::Rax);
                self.stack_depth += 1;

                self.compile_expr(rhs);
                self.asm.mov_rr(Reg::Rcx, Reg::Rax);
                self.asm.pop(Reg::Rax);
                self.stack_depth -= 1;

                match op {
                    BinaryOp::Add => self.asm.add_rr(Reg::Rax, Reg::Rcx),
                    BinaryOp::Sub => self.asm.sub_rr(Reg::Rax, Reg::Rcx),
                    BinaryOp::Mul => self.asm.imul_rr(Reg::Rax, Reg::Rcx),
                    BinaryOp::Div => {
                        self.asm.cqo();
                        self.asm.idiv(Reg::Rcx);
                    }
                    BinaryOp::Mod => {
                        self.asm.cqo();
                        self.asm.idiv(Reg::Rcx);
                        self.asm.mov_rr(Reg::Rax, Reg::Rdx);
                    }
                    BinaryOp::BitAnd => self.asm.and_rr(Reg::Rax, Reg::Rcx),
                    BinaryOp::BitOr => self.asm.or_rr(Reg::Rax, Reg::Rcx),
                    BinaryOp::BitXor => self.asm.xor_rr(Reg::Rax, Reg::Rcx),
                    BinaryOp::Shl => self.asm.shl_cl(Reg::Rax),
                    BinaryOp::Shr => {
                        if signed {
                            self.asm.sar_cl(Reg::Rax);
                        } else {
                            self.asm.shr_cl(Reg::Rax);
                        }
                    }
                    BinaryOp::Eq => {
                        self.asm.cmp_rr(Reg::Rax, Reg::Rcx);
                        self.asm.setcc_rax(Cond::E);
                    }
                    BinaryOp::Neq => {
                        self.asm.cmp_rr(Reg::Rax, Reg::Rcx);
                        self.asm.setcc_rax(Cond::Ne);
                    }
                    BinaryOp::Lt => {
                        self.asm.cmp_rr(Reg::Rax, Reg::Rcx);
                        self.asm.setcc_rax(Cond::L);
                    }
                    BinaryOp::Lte => {
                        self.asm.cmp_rr(Reg::Rax, Reg::Rcx);
                        self.asm.setcc_rax(Cond::Le);
                    }
                    BinaryOp::Gt => {
                        self.asm.cmp_rr(Reg::Rax, Reg::Rcx);
                        self.asm.setcc_rax(Cond::G);
                    }
                    BinaryOp::Gte => {
                        self.asm.cmp_rr(Reg::Rax, Reg::Rcx);
                        self.asm.setcc_rax(Cond::Ge);
                    }
                    BinaryOp::And | BinaryOp::Or => unreachable!("handled above"),
                }
            }
        }
    }

    fn compile_call(&mut self, callee: &str, args: &[TypedExpr], is_extern: bool, is_variadic: bool) {
        let n = args.len();

        if n <= ARG_REGS.len() {
            for arg in args {
                self.compile_expr(arg);
                self.asm.push(Reg::Rax);
                self.stack_depth += 1;
            }
            for i in (0..n).rev() {
                self.asm.pop(ARG_REGS[i]);
                self.stack_depth -= 1;
            }
            let padded = self.stack_depth % 2 != 0;
            if padded {
                self.asm.sub_ri32(Reg::Rsp, 8);
            }
            self.emit_call_target(callee, is_extern, is_variadic);
            if padded {
                self.asm.add_ri32(Reg::Rsp, 8);
            }
        } else {
            let stack_args = n - ARG_REGS.len();
            let base = self.stack_depth;

            for arg in args {
                self.compile_expr(arg);
                self.asm.push(Reg::Rax);
                self.stack_depth += 1;
            }

            let pad = if (base + n + stack_args) % 2 != 0 {
                1usize
            } else {
                0usize
            };
            if pad == 1 {
                self.asm.sub_ri32(Reg::Rsp, 8);
            }

            for p in 0..stack_args {
                let disp = ((pad + 2 * p) * 8) as i32;
                self.asm.load_rsp(Reg::Rax, disp);
                self.asm.push(Reg::Rax);
            }

            for i in 0..ARG_REGS.len() {
                let disp = ((pad + stack_args + (n - 1 - i)) * 8) as i32;
                self.asm.load_rsp(ARG_REGS[i], disp);
            }

            self.emit_call_target(callee, is_extern, is_variadic);

            self.asm
                .add_ri32(Reg::Rsp, ((stack_args + pad + n) * 8) as i32);
            self.stack_depth = base;
        }
    }

    fn emit_call_target(&mut self, callee: &str, is_extern: bool, is_variadic: bool) {
        if is_extern {
            if is_variadic {
                self.asm.mov_ri(Reg::Rax, 0);
            }
            let mangled = self.target.mangle_symbol(callee);
            self.record_extern(&mangled);
            let patch = self.asm.call_rel32_extern();
            self.relocations.push(Relocation {
                offset: patch,
                symbol: mangled,
                kind: RelocKind::CallBranch,
            });
        } else {
            let target = self.fn_labels[callee];
            self.asm.call_label(target);
        }
    }
}

//! Emits x86-64 machine code from optimized Cho IR + Linear Scan Register Allocation.

use std::collections::{HashMap, HashSet};

use crate::codegen::regalloc::{allocate, Location};
use crate::codegen::x86_64::{Cond, Label, Reg, X64Assembler};
use crate::codegen::{CompiledModule, RelocKind, Relocation, RodataSym, SymbolDef, Target};
use crate::ir::{IrBinOp, IrFunction, IrInst, IrProgram, IrTerm, IrUnaryOp, VReg};

const ARG_REGS: [Reg; 6] = [Reg::Rdi, Reg::Rsi, Reg::Rdx, Reg::Rcx, Reg::R8, Reg::R9];

pub fn emit_ir_program(ir: &IrProgram, target: Target) -> CompiledModule {
    let mut asm = X64Assembler::new();
    let mut symbols = Vec::new();
    let mut extern_symbols = Vec::new();
    let mut extern_seen = HashSet::new();
    let mut relocations = Vec::new();
    let mut fn_labels: HashMap<String, Label> = HashMap::new();

    for func in &ir.functions {
        fn_labels.insert(func.name.clone(), asm.new_label());
    }

    for func in &ir.functions {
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

        emit_function(
            func,
            target,
            &mut asm,
            &fn_labels,
            &mut extern_symbols,
            &mut extern_seen,
            &mut relocations,
        );
    }

    let rodata_symbols = ir
        .rodata_symbols
        .iter()
        .map(|(name, offset)| RodataSym {
            name: name.clone(),
            offset: *offset,
        })
        .collect();

    CompiledModule {
        code: asm.into_bytes(),
        rodata: ir.rodata.clone(),
        symbols,
        rodata_symbols,
        extern_symbols,
        relocations,
    }
}

fn emit_function(
    func: &IrFunction,
    target: Target,
    asm: &mut X64Assembler,
    fn_labels: &HashMap<String, Label>,
    extern_symbols: &mut Vec<String>,
    extern_seen: &mut HashSet<String>,
    relocations: &mut Vec<Relocation>,
) {
    let ra = allocate(func);
    let k = ra.used_callee_saved.len();
    // Adjust stack offsets of spilled VRegs (local offsets are relative to RBP;
    // callee-saved pushes sit right below RBP at [rbp - 8*1 .. rbp - 8*k]).
    // Reserve k*8 + total_frame_bytes below RBP, aligned to 16 bytes!
    let callee_bytes = k * 8;
    let total_needed = align_up(callee_bytes + ra.total_frame_bytes, 16);
    let sub_rsp = total_needed.saturating_sub(callee_bytes);

    let shift = -(callee_bytes as i32);
    let loc_of = |vr: VReg| -> Location {
        match ra.locations.get(&vr).copied().unwrap_or(Location::Reg(Reg::Rax)) {
            Location::Reg(r) => Location::Reg(r),
            Location::Stack(off) => Location::Stack(off + shift),
        }
    };

    // Prologue
    asm.push(Reg::Rbp);
    asm.mov_rr(Reg::Rbp, Reg::Rsp);
    for &r in &ra.used_callee_saved {
        asm.push(r);
    }
    if sub_rsp > 0 {
        asm.sub_ri32(Reg::Rsp, sub_rsp as i32);
    }

    // Move incoming System V AMD64 params safely (stage through stack to avoid clobbering Rdi/Rsi!)
    let nparams = func.params.len();
    let reg_params = nparams.min(ARG_REGS.len());
    for i in 0..reg_params {
        asm.push(ARG_REGS[i]);
    }
    for i in (0..reg_params).rev() {
        asm.pop(Reg::Rax);
        store_loc(asm, loc_of(func.params[i]), Reg::Rax);
    }
    for i in ARG_REGS.len()..nparams {
        let caller_disp = 16 + 8 * ((i - ARG_REGS.len()) as i32);
        asm.load_rbp(Reg::Rax, caller_disp);
        store_loc(asm, loc_of(func.params[i]), Reg::Rax);
    }

    // Labels for basic blocks + epilogue
    let mut bb_labels: HashMap<usize, Label> = HashMap::new();
    for bb in &func.blocks {
        bb_labels.insert(bb.id, asm.new_label());
    }
    let epilogue_label = asm.new_label();

    for bb in &func.blocks {
        asm.bind_label(bb_labels[&bb.id]);
        for inst in &bb.insts {
            match inst {
                IrInst::ConstInt { dst, val } => {
                    match loc_of(*dst) {
                        Location::Reg(r) => asm.mov_ri(r, *val),
                        Location::Stack(off) => {
                            asm.mov_ri(Reg::Rax, *val);
                            asm.store_rbp(off, Reg::Rax);
                        }
                    }
                }
                IrInst::ConstStr { dst, sym } => {
                    let patch = asm.lea_rip_rel32(Reg::Rax);
                    relocations.push(Relocation {
                        offset: patch,
                        symbol: sym.clone(),
                        kind: RelocKind::RipRelativeData,
                    });
                    store_loc(asm, loc_of(*dst), Reg::Rax);
                }
                IrInst::Copy { dst, src } => {
                    let dl = loc_of(*dst);
                    let sl = loc_of(*src);
                    if dl != sl {
                        load_loc(asm, Reg::Rax, sl);
                        store_loc(asm, dl, Reg::Rax);
                    }
                }
                IrInst::Unary { dst, op, src } => {
                    load_loc(asm, Reg::Rax, loc_of(*src));
                    match op {
                        IrUnaryOp::Neg => asm.neg(Reg::Rax),
                        IrUnaryOp::Not => {
                            asm.test_rr(Reg::Rax, Reg::Rax);
                            asm.setcc_rax(Cond::E);
                        }
                        IrUnaryOp::BitNot => asm.not_reg(Reg::Rax),
                    }
                    store_loc(asm, loc_of(*dst), Reg::Rax);
                }
                IrInst::Bin { dst, op, lhs, rhs } => {
                    load_loc(asm, Reg::Rax, loc_of(*lhs));
                    load_loc(asm, Reg::Rcx, loc_of(*rhs));
                    match op {
                        IrBinOp::Add => asm.add_rr(Reg::Rax, Reg::Rcx),
                        IrBinOp::Sub => asm.sub_rr(Reg::Rax, Reg::Rcx),
                        IrBinOp::Mul => asm.imul_rr(Reg::Rax, Reg::Rcx),
                        IrBinOp::Div => {
                            asm.cqo();
                            asm.idiv(Reg::Rcx);
                        }
                        IrBinOp::Mod => {
                            asm.cqo();
                            asm.idiv(Reg::Rcx);
                            asm.mov_rr(Reg::Rax, Reg::Rdx);
                        }
                        IrBinOp::BitAnd => asm.and_rr(Reg::Rax, Reg::Rcx),
                        IrBinOp::BitOr => asm.or_rr(Reg::Rax, Reg::Rcx),
                        IrBinOp::BitXor => asm.xor_rr(Reg::Rax, Reg::Rcx),
                        IrBinOp::Shl => asm.shl_cl(Reg::Rax),
                        IrBinOp::Shr { signed: true } => asm.sar_cl(Reg::Rax),
                        IrBinOp::Shr { signed: false } => asm.shr_cl(Reg::Rax),
                        IrBinOp::Eq => {
                            asm.cmp_rr(Reg::Rax, Reg::Rcx);
                            asm.setcc_rax(Cond::E);
                        }
                        IrBinOp::Neq => {
                            asm.cmp_rr(Reg::Rax, Reg::Rcx);
                            asm.setcc_rax(Cond::Ne);
                        }
                        IrBinOp::Lt => {
                            asm.cmp_rr(Reg::Rax, Reg::Rcx);
                            asm.setcc_rax(Cond::L);
                        }
                        IrBinOp::Lte => {
                            asm.cmp_rr(Reg::Rax, Reg::Rcx);
                            asm.setcc_rax(Cond::Le);
                        }
                        IrBinOp::Gt => {
                            asm.cmp_rr(Reg::Rax, Reg::Rcx);
                            asm.setcc_rax(Cond::G);
                        }
                        IrBinOp::Gte => {
                            asm.cmp_rr(Reg::Rax, Reg::Rcx);
                            asm.setcc_rax(Cond::Ge);
                        }
                    }
                    store_loc(asm, loc_of(*dst), Reg::Rax);
                }
                IrInst::AddrOfLocal { dst, offset } => {
                    asm.lea_rbp(Reg::Rax, offset + shift);
                    store_loc(asm, loc_of(*dst), Reg::Rax);
                }
                IrInst::LoadLocal {
                    dst,
                    offset,
                    width,
                    signed,
                } => {
                    asm.lea_rbp(Reg::Rax, offset + shift);
                    asm.load_mem(Reg::Rax, Reg::Rax, *width, *signed);
                    store_loc(asm, loc_of(*dst), Reg::Rax);
                }
                IrInst::StoreLocal { offset, src, width } => {
                    load_loc(asm, Reg::Rax, loc_of(*src));
                    asm.lea_rbp(Reg::Rcx, offset + shift);
                    asm.store_mem(Reg::Rcx, Reg::Rax, *width);
                }
                IrInst::LoadMem {
                    dst,
                    addr,
                    width,
                    signed,
                } => {
                    load_loc(asm, Reg::Rax, loc_of(*addr));
                    asm.load_mem(Reg::Rax, Reg::Rax, *width, *signed);
                    store_loc(asm, loc_of(*dst), Reg::Rax);
                }
                IrInst::StoreMem { addr, val, width } => {
                    load_loc(asm, Reg::Rcx, loc_of(*addr));
                    load_loc(asm, Reg::Rax, loc_of(*val));
                    asm.store_mem(Reg::Rcx, Reg::Rax, *width);
                }
                IrInst::ZeroMem { addr, size } => {
                    if *size > 0 {
                        // Save caller-saved Rdi/Rcx if live (note Rdi is caller-saved, so
                        // regalloc never keeps a live value in Rdi across Call; still protect Rdi/Rsi locally)
                        asm.push(Reg::Rdi);
                        load_loc(asm, Reg::Rdi, loc_of(*addr));
                        asm.mov_ri(Reg::Rax, 0);
                        asm.mov_ri(Reg::Rcx, *size as i64);
                        asm.rep_stosb();
                        asm.pop(Reg::Rdi);
                    }
                }
                IrInst::CopyMem { dst, src, size } => {
                    if *size > 0 {
                        asm.push(Reg::Rdi);
                        asm.push(Reg::Rsi);
                        // Load both through stack in case one lives in Rdi/Rsi
                        load_loc(asm, Reg::Rax, loc_of(*dst));
                        asm.push(Reg::Rax);
                        load_loc(asm, Reg::Rcx, loc_of(*src));
                        asm.pop(Reg::Rdi);
                        asm.mov_rr(Reg::Rsi, Reg::Rcx);
                        asm.mov_ri(Reg::Rcx, *size as i64);
                        asm.rep_movsb();
                        asm.pop(Reg::Rsi);
                        asm.pop(Reg::Rdi);
                    }
                }
                IrInst::AtomicAdd { dst, addr, val } => {
                    load_loc(asm, Reg::Rax, loc_of(*addr));
                    asm.push(Reg::Rax);
                    load_loc(asm, Reg::Rax, loc_of(*val));
                    asm.pop(Reg::Rcx);
                    asm.lock_xadd_64(Reg::Rcx, Reg::Rax);
                    store_loc(asm, loc_of(*dst), Reg::Rax);
                }
                IrInst::Cast {
                    dst,
                    src,
                    width,
                    signed,
                } => {
                    load_loc(asm, Reg::Rax, loc_of(*src));
                    asm.cast_rax(*width, *signed);
                    store_loc(asm, loc_of(*dst), Reg::Rax);
                }
                IrInst::Call {
                    dst,
                    callee,
                    args,
                    is_extern,
                    is_variadic,
                } => {
                    let n = args.len();
                    let stack_args = n.saturating_sub(ARG_REGS.len());
                    let pad = if (n + stack_args) % 2 != 0 { 1usize } else { 0usize };

                    // Stage ALL args onto the stack first so we never clobber live caller-saved arg regs
                    for arg in args {
                        load_loc(asm, Reg::Rax, loc_of(*arg));
                        asm.push(Reg::Rax);
                    }

                    if n <= ARG_REGS.len() {
                        for i in (0..n).rev() {
                            asm.pop(ARG_REGS[i]);
                        }
                    } else {
                        if pad == 1 {
                            asm.sub_ri32(Reg::Rsp, 8);
                        }
                        for p in 0..stack_args {
                            let disp = ((pad + 2 * p) * 8) as i32;
                            asm.load_rsp(Reg::Rax, disp);
                            asm.push(Reg::Rax);
                        }
                        for i in 0..ARG_REGS.len() {
                            let disp = ((pad + stack_args + (n - 1 - i)) * 8) as i32;
                            asm.load_rsp(ARG_REGS[i], disp);
                        }
                    }

                    if *is_extern {
                        if *is_variadic {
                            asm.mov_ri(Reg::Rax, 0);
                        }
                        let mangled = target.mangle_symbol(callee);
                        if extern_seen.insert(mangled.clone()) {
                            extern_symbols.push(mangled.clone());
                        }
                        let patch = asm.call_rel32_extern();
                        relocations.push(Relocation {
                            offset: patch,
                            symbol: mangled,
                            kind: RelocKind::CallBranch,
                        });
                    } else {
                        asm.call_label(fn_labels[callee]);
                    }

                    if n > ARG_REGS.len() {
                        asm.add_ri32(Reg::Rsp, ((stack_args + pad + n) * 8) as i32);
                    }

                    if let Some(d) = dst {
                        store_loc(asm, loc_of(*d), Reg::Rax);
                    }
                }
            }
        }

        match bb.term {
            IrTerm::Jump(t) => asm.jmp(bb_labels[&t]),
            IrTerm::Branch {
                cond,
                then_bb,
                else_bb,
            } => {
                load_loc(asm, Reg::Rax, loc_of(cond));
                asm.test_rr(Reg::Rax, Reg::Rax);
                asm.jcc(Cond::E, bb_labels[&else_bb]);
                asm.jmp(bb_labels[&then_bb]);
            }
            IrTerm::Ret(Some(v)) => {
                load_loc(asm, Reg::Rax, loc_of(v));
                asm.jmp(epilogue_label);
            }
            IrTerm::Ret(None) => {
                asm.mov_ri(Reg::Rax, 0);
                asm.jmp(epilogue_label);
            }
            IrTerm::None => {}
        }
    }

    // Epilogue: restore RSP to right below callee-saved regs, then pop them in reverse order
    asm.bind_label(epilogue_label);
    if k > 0 {
        asm.lea_rbp(Reg::Rsp, shift);
        for &r in ra.used_callee_saved.iter().rev() {
            asm.pop(r);
        }
    } else {
        asm.mov_rr(Reg::Rsp, Reg::Rbp);
    }
    asm.pop(Reg::Rbp);
    asm.ret();
}

fn load_loc(asm: &mut X64Assembler, dst: Reg, loc: Location) {
    match loc {
        Location::Reg(r) => {
            if r != dst {
                asm.mov_rr(dst, r);
            }
        }
        Location::Stack(off) => asm.load_rbp(dst, off),
    }
}

fn store_loc(asm: &mut X64Assembler, loc: Location, src: Reg) {
    match loc {
        Location::Reg(r) => {
            if r != src {
                asm.mov_rr(r, src);
            }
        }
        Location::Stack(off) => asm.store_rbp(off, src),
    }
}

fn align_up(val: usize, align: usize) -> usize {
    (val + align - 1) & !(align - 1)
}

//! IR Optimization Passes (`-O1`):
//! Constant folding, algebraic identities, strength reduction, constant branch folding,
//! dead code elimination (DCE), and unreachable block removal.

use std::collections::{HashMap, HashSet, VecDeque};

use crate::ir::{IrBinOp, IrFunction, IrInst, IrProgram, IrTerm, IrUnaryOp, VReg};

pub fn optimize_program(prog: &mut IrProgram, opt_level: u8) {
    if opt_level == 0 {
        return;
    }
    for func in &mut prog.functions {
        optimize_function(func);
    }
}

fn optimize_function(func: &mut IrFunction) {
    for _ in 0..8 {
        let mut changed = false;
        changed |= fold_constants_and_identities(func);
        changed |= prune_unreachable_blocks(func);
        changed |= dead_code_eliminate(func);
        if !changed {
            break;
        }
    }
}

fn fold_constants_and_identities(func: &mut IrFunction) -> bool {
    let mut changed = false;

    for bb in &mut func.blocks {
        let mut consts: HashMap<VReg, i64> = HashMap::new();

        for inst in &mut bb.insts {
            // Invalidate old constant if overwritten
            if let Some(d) = inst.dst() {
                consts.remove(&d);
            }

            match inst.clone() {
                IrInst::ConstInt { dst, val } => {
                    consts.insert(dst, val);
                }
                IrInst::Copy { dst, src } => {
                    if let Some(&v) = consts.get(&src) {
                        *inst = IrInst::ConstInt { dst, val: v };
                        consts.insert(dst, v);
                        changed = true;
                    }
                }
                IrInst::Unary { dst, op, src } => {
                    if let Some(&v) = consts.get(&src) {
                        let res = match op {
                            IrUnaryOp::Neg => v.wrapping_neg(),
                            IrUnaryOp::Not => i64::from(v == 0),
                            IrUnaryOp::BitNot => !v,
                        };
                        *inst = IrInst::ConstInt { dst, val: res };
                        consts.insert(dst, res);
                        changed = true;
                    }
                }
                IrInst::Bin { dst, op, lhs, rhs } => {
                    let lv = consts.get(&lhs).copied();
                    let rv = consts.get(&rhs).copied();

                    if let (Some(a), Some(b)) = (lv, rv) {
                        if let Some(res) = eval_bin(op, a, b) {
                            *inst = IrInst::ConstInt { dst, val: res };
                            consts.insert(dst, res);
                            changed = true;
                            continue;
                        }
                    }

                    // Algebraic identities & strength reduction
                    match (op, lv, rv) {
                        (IrBinOp::Add, _, Some(0))
                        | (IrBinOp::Sub, _, Some(0))
                        | (IrBinOp::Mul, _, Some(1))
                        | (IrBinOp::Div, _, Some(1))
                        | (IrBinOp::BitOr, _, Some(0))
                        | (IrBinOp::BitXor, _, Some(0))
                        | (IrBinOp::Shl, _, Some(0))
                        | (IrBinOp::Shr { .. }, _, Some(0)) => {
                            *inst = IrInst::Copy { dst, src: lhs };
                            changed = true;
                        }
                        (IrBinOp::Add, Some(0), _)
                        | (IrBinOp::Mul, Some(1), _)
                        | (IrBinOp::BitOr, Some(0), _)
                        | (IrBinOp::BitXor, Some(0), _) => {
                            *inst = IrInst::Copy { dst, src: rhs };
                            changed = true;
                        }
                        (IrBinOp::Mul, _, Some(0))
                        | (IrBinOp::Mul, Some(0), _)
                        | (IrBinOp::BitAnd, _, Some(0))
                        | (IrBinOp::BitAnd, Some(0), _) => {
                            *inst = IrInst::ConstInt { dst, val: 0 };
                            consts.insert(dst, 0);
                            changed = true;
                        }
                        _ => {}
                    }
                }
                _ => {}
            }
        }

        if let IrTerm::Branch {
            cond,
            then_bb,
            else_bb,
        } = bb.term
        {
            if let Some(&v) = consts.get(&cond) {
                bb.term = IrTerm::Jump(if v != 0 { then_bb } else { else_bb });
                changed = true;
            }
        }
    }

    changed
}

fn eval_bin(op: IrBinOp, a: i64, b: i64) -> Option<i64> {
    let res = match op {
        IrBinOp::Add => a.wrapping_add(b),
        IrBinOp::Sub => a.wrapping_sub(b),
        IrBinOp::Mul => a.wrapping_mul(b),
        IrBinOp::Div => {
            if b == 0 || (a == i64::MIN && b == -1) {
                return None;
            }
            a / b
        }
        IrBinOp::Mod => {
            if b == 0 || (a == i64::MIN && b == -1) {
                return None;
            }
            a % b
        }
        IrBinOp::BitAnd => a & b,
        IrBinOp::BitOr => a | b,
        IrBinOp::BitXor => a ^ b,
        IrBinOp::Shl => a.wrapping_shl((b & 63) as u32),
        IrBinOp::Shr { signed: true } => a.wrapping_shr((b & 63) as u32),
        IrBinOp::Shr { signed: false } => ((a as u64).wrapping_shr((b & 63) as u32)) as i64,
        IrBinOp::Eq => i64::from(a == b),
        IrBinOp::Neq => i64::from(a != b),
        IrBinOp::Lt => i64::from(a < b),
        IrBinOp::Lte => i64::from(a <= b),
        IrBinOp::Gt => i64::from(a > b),
        IrBinOp::Gte => i64::from(a >= b),
    };
    Some(res)
}

fn dead_code_eliminate(func: &mut IrFunction) -> bool {
    let mut used: HashSet<VReg> = HashSet::new();
    for bb in &func.blocks {
        for inst in &bb.insts {
            inst.for_each_use(|u| {
                used.insert(u);
            });
        }
        match bb.term {
            IrTerm::Branch { cond, .. } => {
                used.insert(cond);
            }
            IrTerm::Ret(Some(v)) => {
                used.insert(v);
            }
            _ => {}
        }
    }

    let mut removed = false;
    for bb in &mut func.blocks {
        let before = bb.insts.len();
        bb.insts.retain(|inst| {
            if inst.is_pure() {
                if let Some(d) = inst.dst() {
                    return used.contains(&d);
                }
            }
            true
        });
        if bb.insts.len() < before {
            removed = true;
        }
    }

    removed
}

fn prune_unreachable_blocks(func: &mut IrFunction) -> bool {
    if func.blocks.is_empty() {
        return false;
    }
    let mut by_id: HashMap<usize, usize> = HashMap::new();
    for (idx, bb) in func.blocks.iter().enumerate() {
        by_id.insert(bb.id, idx);
    }

    let mut reachable: HashSet<usize> = HashSet::new();
    let mut q = VecDeque::new();
    reachable.insert(func.blocks[0].id);
    q.push_back(func.blocks[0].id);

    while let Some(id) = q.pop_front() {
        if let Some(&idx) = by_id.get(&id) {
            match func.blocks[idx].term {
                IrTerm::Jump(t) => {
                    if reachable.insert(t) {
                        q.push_back(t);
                    }
                }
                IrTerm::Branch {
                    then_bb, else_bb, ..
                } => {
                    if reachable.insert(then_bb) {
                        q.push_back(then_bb);
                    }
                    if reachable.insert(else_bb) {
                        q.push_back(else_bb);
                    }
                }
                _ => {}
            }
        }
    }

    let before = func.blocks.len();
    func.blocks.retain(|bb| reachable.contains(&bb.id));
    func.blocks.len() < before
}

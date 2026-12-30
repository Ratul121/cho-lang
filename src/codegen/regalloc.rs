//! Poletto & Sarkar Linear Scan Register Allocator for Cho IR -> x86-64.
//! Keeps hot variables in real CPU registers while reserving RAX/RCX/RDX as scratch/ABI regs.

use std::collections::HashMap;

use crate::codegen::x86_64::Reg;
use crate::ir::{IrFunction, IrInst, IrTerm, VReg};

const CALLEE_SAVED_POOL: [Reg; 5] = [Reg::Rbx, Reg::R12, Reg::R13, Reg::R14, Reg::R15];
const CALLER_SAVED_POOL: [Reg; 6] = [Reg::R8, Reg::R9, Reg::R10, Reg::R11, Reg::Rsi, Reg::Rdi];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Location {
    Reg(Reg),
    Stack(i32), // rbp-relative negative byte offset
}

pub struct RegAllocResult {
    pub locations: HashMap<VReg, Location>,
    pub used_callee_saved: Vec<Reg>,
    pub total_frame_bytes: usize, // includes func.frame_size + spill slots (unaligned)
}

#[derive(Debug, Clone)]
struct Interval {
    vreg: VReg,
    start: usize,
    end: usize,
    crosses_call: bool,
}

pub fn allocate(func: &IrFunction) -> RegAllocResult {
    // 1. Compute linear position ranges for each basic block and record call sites
    let mut bb_start: HashMap<usize, usize> = HashMap::new();
    let mut bb_end: HashMap<usize, usize> = HashMap::new();
    let mut call_positions: Vec<usize> = Vec::new();
    let mut intervals: HashMap<VReg, (usize, usize)> = HashMap::new();

    let mut pos = 0usize;
    // Parameters are live starting at position 0
    for &p in &func.params {
        intervals.insert(p, (0, 0));
    }
    pos += 1;

    let mut touch = |vr: VReg, p: usize| {
        intervals
            .entry(vr)
            .and_modify(|(s, e)| {
                *s = (*s).min(p);
                *e = (*e).max(p);
            })
            .or_insert((p, p));
    };

    for bb in &func.blocks {
        bb_start.insert(bb.id, pos);
        for inst in &bb.insts {
            if matches!(inst, IrInst::Call { .. }) {
                call_positions.push(pos);
            }
            if let Some(d) = inst.dst() {
                touch(d, pos);
            }
            inst.for_each_use(|u| touch(u, pos));
            pos += 1;
        }
        match bb.term {
            IrTerm::Branch { cond, .. } => touch(cond, pos),
            IrTerm::Ret(Some(v)) => touch(v, pos),
            _ => {}
        }
        bb_end.insert(bb.id, pos);
        pos += 1;
    }

    // 2. Extend live intervals across backward edges (loops) so loop-carried VRegs stay live!
    let mut loops: Vec<(usize, usize)> = Vec::new();
    for bb in &func.blocks {
        let end = bb_end[&bb.id];
        let mut check_edge = |target: usize| {
            if let Some(&tstart) = bb_start.get(&target) {
                if tstart <= end {
                    loops.push((tstart, end));
                }
            }
        };
        match bb.term {
            IrTerm::Jump(t) => check_edge(t),
            IrTerm::Branch {
                then_bb, else_bb, ..
            } => {
                check_edge(then_bb);
                check_edge(else_bb);
            }
            _ => {}
        }
    }

    loop {
        let mut changed = false;
        for &(lstart, lend) in &loops {
            for (_vr, (s, e)) in intervals.iter_mut() {
                if *s < lstart && *e >= lstart && *e < lend {
                    *e = lend;
                    changed = true;
                }
                if *s >= lstart && *s <= lend && *e < lend {
                    *e = lend;
                    changed = true;
                }
            }
        }
        if !changed {
            break;
        }
    }

    // 3. Build sorted interval list and detect call crossings
    let mut list: Vec<Interval> = intervals
        .into_iter()
        .map(|(vreg, (start, end))| {
            let crosses_call = call_positions
                .iter()
                .any(|&cp| cp > start && cp < end);
            Interval {
                vreg,
                start,
                end,
                crosses_call,
            }
        })
        .collect();
    list.sort_by_key(|iv| (iv.start, iv.vreg.0));

    // 4. Linear Scan allocation
    let mut active: Vec<(Interval, Reg)> = Vec::new();
    let mut locations: HashMap<VReg, Location> = HashMap::new();
    let mut free_callee: Vec<Reg> = CALLEE_SAVED_POOL.to_vec();
    let mut free_caller: Vec<Reg> = CALLER_SAVED_POOL.to_vec();
    let mut used_callee: Vec<Reg> = Vec::new();
    let mut spill_cursor = func.frame_size;

    let mut alloc_spill = || -> i32 {
        spill_cursor += 8;
        -(spill_cursor as i32)
    };

    for iv in list {
        // Expire finished intervals
        let mut i = 0;
        while i < active.len() {
            if active[i].0.end < iv.start {
                let (_, reg) = active.remove(i);
                if CALLEE_SAVED_POOL.contains(&reg) {
                    free_callee.push(reg);
                } else {
                    free_caller.push(reg);
                }
            } else {
                i += 1;
            }
        }

        let chosen = if iv.crosses_call {
            free_callee.pop()
        } else {
            free_caller.pop().or_else(|| free_callee.pop())
        };

        if let Some(reg) = chosen {
            if CALLEE_SAVED_POOL.contains(&reg) && !used_callee.contains(&reg) {
                used_callee.push(reg);
            }
            locations.insert(iv.vreg, Location::Reg(reg));
            active.push((iv, reg));
            active.sort_by_key(|(a, _)| a.end);
        } else {
            // Try spilling the longest active interval if compatible
            let candidate_idx = active.iter().rposition(|(a, r)| {
                a.end > iv.end && (!iv.crosses_call || CALLEE_SAVED_POOL.contains(r))
            });
            if let Some(idx) = candidate_idx {
                let (victim, reg) = active.remove(idx);
                let off = alloc_spill();
                locations.insert(victim.vreg, Location::Stack(off));
                locations.insert(iv.vreg, Location::Reg(reg));
                active.push((iv, reg));
                active.sort_by_key(|(a, _)| a.end);
            } else {
                let off = alloc_spill();
                locations.insert(iv.vreg, Location::Stack(off));
            }
        }
    }

    RegAllocResult {
        locations,
        used_callee_saved: used_callee,
        total_frame_bytes: spill_cursor,
    }
}

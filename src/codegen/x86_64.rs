//! 100% from-scratch x86-64 raw machine code encoder (Intel SDM).
//! Emits real CPU opcodes directly into a byte buffer — zero external assembler!

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Reg {
    Rax = 0,
    Rcx = 1,
    Rdx = 2,
    Rbx = 3,
    Rsp = 4,
    Rbp = 5,
    Rsi = 6,
    Rdi = 7,
    R8 = 8,
    R9 = 9,
    R10 = 10,
    R11 = 11,
    R12 = 12,
    R13 = 13,
    R14 = 14,
    R15 = 15,
}

impl Reg {
    #[inline]
    pub fn low3(self) -> u8 {
        (self as u8) & 0x07
    }

    #[inline]
    pub fn ext(self) -> bool {
        (self as u8) >= 8
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cond {
    E,  // ==
    Ne, // !=
    L,  // <  (signed)
    Le, // <= (signed)
    G,  // >  (signed)
    Ge, // >= (signed)
}

impl Cond {
    /// Opcode suffix for SETcc (0x0F <byte>)
    fn setcc_opcode(self) -> u8 {
        match self {
            Cond::E => 0x94,
            Cond::Ne => 0x95,
            Cond::L => 0x9C,
            Cond::Le => 0x9E,
            Cond::G => 0x9F,
            Cond::Ge => 0x9D,
        }
    }

    /// Opcode suffix for Jcc rel32 (0x0F <byte> cd)
    fn jcc_opcode(self) -> u8 {
        match self {
            Cond::E => 0x84,
            Cond::Ne => 0x85,
            Cond::L => 0x8C,
            Cond::Le => 0x8E,
            Cond::G => 0x8F,
            Cond::Ge => 0x8D,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Label(pub usize);

pub struct X64Assembler {
    code: Vec<u8>,
    labels: Vec<Option<usize>>,
    fixups: Vec<(usize, Label)>,
}

impl X64Assembler {
    pub fn new() -> Self {
        Self {
            code: Vec::new(),
            labels: Vec::new(),
            fixups: Vec::new(),
        }
    }

    pub fn offset(&self) -> usize {
        self.code.len()
    }

    pub fn new_label(&mut self) -> Label {
        let id = self.labels.len();
        self.labels.push(None);
        Label(id)
    }

    pub fn bind_label(&mut self, label: Label) {
        debug_assert!(
            self.labels[label.0].is_none(),
            "label {} bound twice",
            label.0
        );
        self.labels[label.0] = Some(self.code.len());
    }

    pub fn into_bytes(mut self) -> Vec<u8> {
        for (patch_pos, label) in self.fixups {
            let target = self.labels[label.0]
                .unwrap_or_else(|| panic!("unbound label {}", label.0)) as i64;
            let next_rip = (patch_pos + 4) as i64;
            let rel = i32::try_from(target - next_rip)
                .expect("rel32 branch target out of range");
            self.code[patch_pos..patch_pos + 4].copy_from_slice(&rel.to_le_bytes());
        }
        self.code
    }

    pub fn bytes(&self) -> &[u8] {
        &self.code
    }

    #[inline]
    fn emit_u8(&mut self, b: u8) {
        self.code.push(b);
    }

    #[inline]
    fn emit_i32(&mut self, v: i32) {
        self.code.extend_from_slice(&v.to_le_bytes());
    }

    #[inline]
    fn emit_i64(&mut self, v: i64) {
        self.code.extend_from_slice(&v.to_le_bytes());
    }

    #[inline]
    fn emit_rex(&mut self, w: bool, r: bool, x: bool, b: bool) {
        let byte = 0x40
            | ((w as u8) << 3)
            | ((r as u8) << 2)
            | ((x as u8) << 1)
            | (b as u8);
        self.emit_u8(byte);
    }

    #[inline]
    fn emit_modrm(&mut self, mode: u8, reg: u8, rm: u8) {
        let byte = ((mode & 0x03) << 6) | ((reg & 0x07) << 3) | (rm & 0x07);
        self.emit_u8(byte);
    }

    /// `push reg`
    pub fn push(&mut self, reg: Reg) {
        if reg.ext() {
            self.emit_rex(false, false, false, true);
        }
        self.emit_u8(0x50 + reg.low3());
    }

    /// `pop reg`
    pub fn pop(&mut self, reg: Reg) {
        if reg.ext() {
            self.emit_rex(false, false, false, true);
        }
        self.emit_u8(0x58 + reg.low3());
    }

    /// `mov dst, src` (64-bit)
    pub fn mov_rr(&mut self, dst: Reg, src: Reg) {
        self.emit_rex(true, src.ext(), false, dst.ext());
        self.emit_u8(0x89);
        self.emit_modrm(0b11, src.low3(), dst.low3());
    }

    /// `lea dst, [rbp + disp32]` (64-bit)
    pub fn lea_rbp(&mut self, dst: Reg, disp: i32) {
        self.emit_rex(true, dst.ext(), false, false);
        self.emit_u8(0x8D);
        self.emit_modrm(0b10, dst.low3(), Reg::Rbp.low3());
        self.emit_i32(disp);
    }

    /// `lea dst, [rip + disp32]` — returns byte offset of the 4-byte `disp32` patch field.
    pub fn lea_rip_rel32(&mut self, dst: Reg) -> usize {
        self.emit_rex(true, dst.ext(), false, false);
        self.emit_u8(0x8D);
        self.emit_modrm(0b00, dst.low3(), Reg::Rbp.low3()); // mod=00, rm=101 => RIP-relative
        let patch_pos = self.code.len();
        self.emit_i32(0);
        patch_pos
    }

    /// `call rel32` to an external symbol — returns byte offset of the 4-byte `rel32` patch field.
    pub fn call_rel32_extern(&mut self) -> usize {
        self.emit_u8(0xE8);
        let patch_pos = self.code.len();
        self.emit_i32(0);
        patch_pos
    }

    /// `lock xadd [base], val` (64-bit atomic fetch-and-add).
    /// Replaces `val` with the previous value at `[base]`, and adds `val` to `[base]`.
    pub fn lock_xadd_64(&mut self, base: Reg, val: Reg) {
        debug_assert!(base.low3() != 4 && base.low3() != 5);
        self.emit_u8(0xF0); // LOCK prefix
        self.emit_rex(true, val.ext(), false, base.ext());
        self.emit_u8(0x0F);
        self.emit_u8(0xC1);
        self.emit_modrm(0b00, val.low3(), base.low3());
    }

    /// Load `width` (1/2/4/8) bytes from `[base]` into `dst` (64-bit sign/zero-extended).
    /// Note: `base` must not be RSP/R12 (low3=4) or RBP/R13 (low3=5).
    pub fn load_mem(&mut self, dst: Reg, base: Reg, width: usize, signed: bool) {
        debug_assert!(base.low3() != 4 && base.low3() != 5);
        match (width, signed) {
            (8, _) => {
                self.emit_rex(true, dst.ext(), false, base.ext());
                self.emit_u8(0x8B);
                self.emit_modrm(0b00, dst.low3(), base.low3());
            }
            (4, true) => {
                // movsxd dst, dword ptr [base]
                self.emit_rex(true, dst.ext(), false, base.ext());
                self.emit_u8(0x63);
                self.emit_modrm(0b00, dst.low3(), base.low3());
            }
            (4, false) => {
                // mov dst32, dword ptr [base] (zero-extends to 64-bit)
                if dst.ext() || base.ext() {
                    self.emit_rex(false, dst.ext(), false, base.ext());
                }
                self.emit_u8(0x8B);
                self.emit_modrm(0b00, dst.low3(), base.low3());
            }
            (2, true) => {
                // movsx dst, word ptr [base]
                self.emit_rex(true, dst.ext(), false, base.ext());
                self.emit_u8(0x0F);
                self.emit_u8(0xBF);
                self.emit_modrm(0b00, dst.low3(), base.low3());
            }
            (2, false) => {
                // movzx dst, word ptr [base]
                self.emit_rex(true, dst.ext(), false, base.ext());
                self.emit_u8(0x0F);
                self.emit_u8(0xB7);
                self.emit_modrm(0b00, dst.low3(), base.low3());
            }
            (1, true) => {
                // movsx dst, byte ptr [base]
                self.emit_rex(true, dst.ext(), false, base.ext());
                self.emit_u8(0x0F);
                self.emit_u8(0xBE);
                self.emit_modrm(0b00, dst.low3(), base.low3());
            }
            (1, false) => {
                // movzx dst, byte ptr [base]
                self.emit_rex(true, dst.ext(), false, base.ext());
                self.emit_u8(0x0F);
                self.emit_u8(0xB6);
                self.emit_modrm(0b00, dst.low3(), base.low3());
            }
            _ => panic!("unsupported load width: {}", width),
        }
    }

    /// Store `width` (1/2/4/8) low bytes of `src` to `[base]`.
    /// Note: `base` must not be RSP/R12 (low3=4) or RBP/R13 (low3=5).
    pub fn store_mem(&mut self, base: Reg, src: Reg, width: usize) {
        debug_assert!(base.low3() != 4 && base.low3() != 5);
        match width {
            8 => {
                self.emit_rex(true, src.ext(), false, base.ext());
                self.emit_u8(0x89);
                self.emit_modrm(0b00, src.low3(), base.low3());
            }
            4 => {
                if src.ext() || base.ext() {
                    self.emit_rex(false, src.ext(), false, base.ext());
                }
                self.emit_u8(0x89);
                self.emit_modrm(0b00, src.low3(), base.low3());
            }
            2 => {
                self.emit_u8(0x66);
                if src.ext() || base.ext() {
                    self.emit_rex(false, src.ext(), false, base.ext());
                }
                self.emit_u8(0x89);
                self.emit_modrm(0b00, src.low3(), base.low3());
            }
            1 => {
                if (src as u8) >= 4 || base.ext() {
                    self.emit_rex(false, src.ext(), false, base.ext());
                }
                self.emit_u8(0x88);
                self.emit_modrm(0b00, src.low3(), base.low3());
            }
            _ => panic!("unsupported store width: {}", width),
        }
    }

    /// Truncate and sign- or zero-extend `RAX` to `width` bytes.
    pub fn cast_rax(&mut self, width: usize, signed: bool) {
        match (width, signed) {
            (1, true) => self.code.extend_from_slice(&[0x48, 0x0F, 0xBE, 0xC0]),  // movsx rax, al
            (1, false) => self.code.extend_from_slice(&[0x48, 0x0F, 0xB6, 0xC0]), // movzx rax, al
            (2, true) => self.code.extend_from_slice(&[0x48, 0x0F, 0xBF, 0xC0]),  // movsx rax, ax
            (2, false) => self.code.extend_from_slice(&[0x48, 0x0F, 0xB7, 0xC0]), // movzx rax, ax
            (4, true) => self.code.extend_from_slice(&[0x48, 0x63, 0xC0]),        // movsxd rax, eax
            (4, false) => self.code.extend_from_slice(&[0x89, 0xC0]),             // mov eax, eax
            (8, _) => {}
            _ => panic!("unsupported cast width: {}", width),
        }
    }

    /// `mov dst, [rbp + disp32]` (64-bit)
    pub fn load_rbp(&mut self, dst: Reg, disp: i32) {
        self.emit_rex(true, dst.ext(), false, false);
        self.emit_u8(0x8B);
        self.emit_modrm(0b10, dst.low3(), Reg::Rbp.low3());
        self.emit_i32(disp);
    }

    /// `mov [rbp + disp32], src` (64-bit)
    pub fn store_rbp(&mut self, disp: i32, src: Reg) {
        self.emit_rex(true, src.ext(), false, false);
        self.emit_u8(0x89);
        self.emit_modrm(0b10, src.low3(), Reg::Rbp.low3());
        self.emit_i32(disp);
    }

    /// `mov dst, [rsp + disp32]` (64-bit, uses SIB byte 0x24 for RSP base)
    pub fn load_rsp(&mut self, dst: Reg, disp: i32) {
        self.emit_rex(true, dst.ext(), false, false);
        self.emit_u8(0x8B);
        self.emit_modrm(0b10, dst.low3(), Reg::Rsp.low3());
        self.emit_u8(0x24); // SIB: scale=1, index=none(4), base=rsp(4)
        self.emit_i32(disp);
    }

    /// `mov dst, imm64` (uses compact sign-extended imm32 encoding when it fits in i32!)
    pub fn mov_ri(&mut self, dst: Reg, imm: i64) {
        if imm == 0 {
            // `xor dst32, dst32` zero-extends to 64-bit (smallest & fastest idiom on x86-64)
            if dst.ext() {
                self.emit_rex(false, true, false, true);
            }
            self.emit_u8(0x31);
            self.emit_modrm(0b11, dst.low3(), dst.low3());
        } else if let Ok(imm32) = i32::try_from(imm) {
            // `mov r/m64, sign-extended imm32`: REX.W + C7 /0 id
            self.emit_rex(true, false, false, dst.ext());
            self.emit_u8(0xC7);
            self.emit_modrm(0b11, 0, dst.low3());
            self.emit_i32(imm32);
        } else {
            // `movabs r64, imm64`: REX.W + (B8+rd) io
            self.emit_rex(true, false, false, dst.ext());
            self.emit_u8(0xB8 + dst.low3());
            self.emit_i64(imm);
        }
    }

    /// `add dst, src` (64-bit)
    pub fn add_rr(&mut self, dst: Reg, src: Reg) {
        self.emit_rex(true, src.ext(), false, dst.ext());
        self.emit_u8(0x01);
        self.emit_modrm(0b11, src.low3(), dst.low3());
    }

    /// `add dst, imm32` (64-bit sign-extended)
    pub fn add_ri32(&mut self, dst: Reg, imm: i32) {
        self.emit_rex(true, false, false, dst.ext());
        self.emit_u8(0x81);
        self.emit_modrm(0b11, 0, dst.low3());
        self.emit_i32(imm);
    }

    /// `sub dst, src` (64-bit)
    pub fn sub_rr(&mut self, dst: Reg, src: Reg) {
        self.emit_rex(true, src.ext(), false, dst.ext());
        self.emit_u8(0x29);
        self.emit_modrm(0b11, src.low3(), dst.low3());
    }

    /// `sub dst, imm32` (64-bit sign-extended)
    pub fn sub_ri32(&mut self, dst: Reg, imm: i32) {
        self.emit_rex(true, false, false, dst.ext());
        self.emit_u8(0x81);
        self.emit_modrm(0b11, 5, dst.low3());
        self.emit_i32(imm);
    }

    /// `imul dst, src` (64-bit signed multiply: dst = dst * src)
    pub fn imul_rr(&mut self, dst: Reg, src: Reg) {
        self.emit_rex(true, dst.ext(), false, src.ext());
        self.emit_u8(0x0F);
        self.emit_u8(0xAF);
        self.emit_modrm(0b11, dst.low3(), src.low3());
    }

    /// `neg reg` (64-bit two's complement negate)
    pub fn neg(&mut self, reg: Reg) {
        self.emit_rex(true, false, false, reg.ext());
        self.emit_u8(0xF7);
        self.emit_modrm(0b11, 3, reg.low3());
    }

    /// `cqo` (sign-extend RAX into RDX:RAX before `idiv`)
    pub fn cqo(&mut self) {
        self.emit_u8(0x48);
        self.emit_u8(0x99);
    }

    /// `idiv reg` (signed divide RDX:RAX by reg -> quotient in RAX, remainder in RDX)
    pub fn idiv(&mut self, reg: Reg) {
        self.emit_rex(true, false, false, reg.ext());
        self.emit_u8(0xF7);
        self.emit_modrm(0b11, 7, reg.low3());
    }

    /// `cmp lhs, rhs` (64-bit: computes lhs - rhs and sets RFLAGS)
    pub fn cmp_rr(&mut self, lhs: Reg, rhs: Reg) {
        self.emit_rex(true, rhs.ext(), false, lhs.ext());
        self.emit_u8(0x39);
        self.emit_modrm(0b11, rhs.low3(), lhs.low3());
    }

    /// `test a, b` (64-bit: computes a & b and sets RFLAGS)
    pub fn test_rr(&mut self, a: Reg, b: Reg) {
        self.emit_rex(true, b.ext(), false, a.ext());
        self.emit_u8(0x85);
        self.emit_modrm(0b11, b.low3(), a.low3());
    }

    /// `setcc al` followed by `movzx rax, al` (stores 0 or 1 in RAX)
    pub fn setcc_rax(&mut self, cond: Cond) {
        self.emit_u8(0x0F);
        self.emit_u8(cond.setcc_opcode());
        self.emit_modrm(0b11, 0, Reg::Rax.low3());
        // movzx rax, al (REX.W + 0F B6 /r)
        self.emit_u8(0x48);
        self.emit_u8(0x0F);
        self.emit_u8(0xB6);
        self.emit_modrm(0b11, Reg::Rax.low3(), Reg::Rax.low3());
    }

    /// `xor dst, imm32` (used for boolean `!` -> `xor rax, 1`)
    pub fn xor_ri32(&mut self, dst: Reg, imm: i32) {
        self.emit_rex(true, false, false, dst.ext());
        self.emit_u8(0x81);
        self.emit_modrm(0b11, 6, dst.low3());
        self.emit_i32(imm);
    }

    /// `and dst, src` (64-bit)
    pub fn and_rr(&mut self, dst: Reg, src: Reg) {
        self.emit_rex(true, src.ext(), false, dst.ext());
        self.emit_u8(0x21);
        self.emit_modrm(0b11, src.low3(), dst.low3());
    }

    /// `xor dst, src` (64-bit)
    pub fn xor_rr(&mut self, dst: Reg, src: Reg) {
        self.emit_rex(true, src.ext(), false, dst.ext());
        self.emit_u8(0x31);
        self.emit_modrm(0b11, src.low3(), dst.low3());
    }

    /// `not reg` (64-bit bitwise NOT)
    pub fn not_reg(&mut self, reg: Reg) {
        self.emit_rex(true, false, false, reg.ext());
        self.emit_u8(0xF7);
        self.emit_modrm(0b11, 2, reg.low3());
    }

    /// `shl reg, cl` (64-bit shift left by CL)
    pub fn shl_cl(&mut self, reg: Reg) {
        self.emit_rex(true, false, false, reg.ext());
        self.emit_u8(0xD3);
        self.emit_modrm(0b11, 4, reg.low3());
    }

    /// `sar reg, cl` (64-bit arithmetic shift right by CL)
    pub fn sar_cl(&mut self, reg: Reg) {
        self.emit_rex(true, false, false, reg.ext());
        self.emit_u8(0xD3);
        self.emit_modrm(0b11, 7, reg.low3());
    }

    /// `shr reg, cl` (64-bit logical shift right by CL)
    pub fn shr_cl(&mut self, reg: Reg) {
        self.emit_rex(true, false, false, reg.ext());
        self.emit_u8(0xD3);
        self.emit_modrm(0b11, 5, reg.low3());
    }

    /// `shl reg, imm8` (64-bit shift left by constant)
    pub fn shl_ri8(&mut self, reg: Reg, imm: u8) {
        self.emit_rex(true, false, false, reg.ext());
        self.emit_u8(0xC1);
        self.emit_modrm(0b11, 4, reg.low3());
        self.emit_u8(imm);
    }

    /// `sar reg, imm8` (64-bit arithmetic shift right by constant)
    pub fn sar_ri8(&mut self, reg: Reg, imm: u8) {
        self.emit_rex(true, false, false, reg.ext());
        self.emit_u8(0xC1);
        self.emit_modrm(0b11, 7, reg.low3());
        self.emit_u8(imm);
    }

    /// `rep stosb` (fill RCX bytes at [RDI] with AL)
    pub fn rep_stosb(&mut self) {
        self.emit_u8(0xF3);
        self.emit_u8(0xAA);
    }

    /// `rep movsb` (copy RCX bytes from [RSI] to [RDI])
    pub fn rep_movsb(&mut self) {
        self.emit_u8(0xF3);
        self.emit_u8(0xA4);
    }

    /// `syscall` (Linux x86-64 system call)
    pub fn syscall(&mut self) {
        self.emit_u8(0x0F);
        self.emit_u8(0x05);
    }

    /// `or dst, src` (64-bit)
    pub fn or_rr(&mut self, dst: Reg, src: Reg) {
        self.emit_rex(true, src.ext(), false, dst.ext());
        self.emit_u8(0x09);
        self.emit_modrm(0b11, src.low3(), dst.low3());
    }

    /// `jmp rel32` to `label`
    pub fn jmp(&mut self, label: Label) {
        self.emit_u8(0xE9);
        let patch_pos = self.code.len();
        self.emit_i32(0);
        self.fixups.push((patch_pos, label));
    }

    /// `jcc rel32` to `label`
    pub fn jcc(&mut self, cond: Cond, label: Label) {
        self.emit_u8(0x0F);
        self.emit_u8(cond.jcc_opcode());
        let patch_pos = self.code.len();
        self.emit_i32(0);
        self.fixups.push((patch_pos, label));
    }

    /// `call rel32` to `label`
    pub fn call_label(&mut self, label: Label) {
        self.emit_u8(0xE8);
        let patch_pos = self.code.len();
        self.emit_i32(0);
        self.fixups.push((patch_pos, label));
    }

    /// `nop` (1-byte padding for function alignment)
    pub fn nop(&mut self) {
        self.emit_u8(0x90);
    }

    /// `ret`
    pub fn ret(&mut self) {
        self.emit_u8(0xC3);
    }
}

pub fn format_hex_dump(bytes: &[u8]) -> String {
    let mut out = String::new();
    for (i, chunk) in bytes.chunks(16).enumerate() {
        out.push_str(&format!("{:08x}: ", i * 16));
        for b in chunk {
            out.push_str(&format!("{:02x} ", b));
        }
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_standard_prologue_and_math() {
        let mut asm = X64Assembler::new();
        asm.push(Reg::Rbp);
        asm.mov_rr(Reg::Rbp, Reg::Rsp);
        asm.mov_ri(Reg::Rax, 40);
        asm.mov_ri(Reg::Rcx, 2);
        asm.add_rr(Reg::Rax, Reg::Rcx);
        asm.mov_rr(Reg::Rsp, Reg::Rbp);
        asm.pop(Reg::Rbp);
        asm.ret();

        assert_eq!(
            asm.bytes(),
            &[
                0x55,                          // push rbp
                0x48, 0x89, 0xE5,              // mov rbp, rsp
                0x48, 0xC7, 0xC0, 40, 0, 0, 0, // mov rax, 40
                0x48, 0xC7, 0xC1, 2, 0, 0, 0,  // mov rcx, 2
                0x48, 0x01, 0xC8,              // add rax, rcx
                0x48, 0x89, 0xEC,              // mov rsp, rbp
                0x5D,                          // pop rbp
                0xC3,                          // ret
            ]
        );
    }

    #[test]
    fn encodes_mul_div_neg_correctly() {
        let mut asm = X64Assembler::new();
        asm.imul_rr(Reg::Rax, Reg::Rcx);
        asm.cqo();
        asm.idiv(Reg::Rcx);
        asm.neg(Reg::Rax);

        assert_eq!(
            asm.bytes(),
            &[
                0x48, 0x0F, 0xAF, 0xC1, // imul rax, rcx
                0x48, 0x99,             // cqo
                0x48, 0xF7, 0xF9,       // idiv rcx
                0x48, 0xF7, 0xD8,       // neg rax
            ]
        );
    }

    #[test]
    fn encodes_stack_ops_and_branches() {
        let mut asm = X64Assembler::new();
        let top = asm.new_label();
        let end = asm.new_label();

        asm.sub_ri32(Reg::Rsp, 16);
        asm.store_rbp(-8, Reg::Rdi);
        asm.load_rbp(Reg::Rax, -8);
        asm.load_rsp(Reg::R8, 8);
        asm.bind_label(top);
        asm.test_rr(Reg::Rax, Reg::Rax);
        asm.jcc(Cond::E, end);
        asm.add_ri32(Reg::Rax, -1);
        asm.jmp(top);
        asm.bind_label(end);
        asm.call_label(top);

        let bytes = asm.into_bytes();
        // sub rsp, 16
        assert_eq!(&bytes[0..7], &[0x48, 0x81, 0xEC, 16, 0, 0, 0]);
        // mov [rbp-8], rdi
        assert_eq!(&bytes[7..14], &[0x48, 0x89, 0xBD, 0xF8, 0xFF, 0xFF, 0xFF]);
        // mov rax, [rbp-8]
        assert_eq!(&bytes[14..21], &[0x48, 0x8B, 0x85, 0xF8, 0xFF, 0xFF, 0xFF]);
        // mov r8, [rsp+8]
        assert_eq!(&bytes[21..29], &[0x4C, 0x8B, 0x84, 0x24, 8, 0, 0, 0]);
        // test rax, rax
        assert_eq!(&bytes[29..32], &[0x48, 0x85, 0xC0]);
        // je end (target = 50, next_rip = 38 => rel = 12)
        assert_eq!(&bytes[32..38], &[0x0F, 0x84, 12, 0, 0, 0]);
        // add rax, -1
        assert_eq!(&bytes[38..45], &[0x48, 0x81, 0xC0, 0xFF, 0xFF, 0xFF, 0xFF]);
        // jmp top (target = 29, next_rip = 50 => rel = -21)
        assert_eq!(&bytes[45..50], &[0xE9, 0xEB, 0xFF, 0xFF, 0xFF]);
        // call top (target = 29, next_rip = 55 => rel = -26)
        assert_eq!(&bytes[50..55], &[0xE8, 0xE6, 0xFF, 0xFF, 0xFF]);
    }

    #[test]
    fn encodes_lea_mem_and_casts() {
        let mut asm = X64Assembler::new();
        asm.lea_rbp(Reg::Rax, -8);
        let rip_patch = asm.lea_rip_rel32(Reg::Rax);
        let call_patch = asm.call_rel32_extern();
        asm.load_mem(Reg::Rax, Reg::Rax, 8, true);
        asm.load_mem(Reg::Rax, Reg::Rax, 4, true);
        asm.load_mem(Reg::Rax, Reg::Rax, 1, false);
        asm.store_mem(Reg::Rcx, Reg::Rax, 4);
        asm.store_mem(Reg::Rcx, Reg::Rax, 1);
        asm.cast_rax(1, true);
        asm.cast_rax(4, false);

        let b = asm.bytes();
        assert_eq!(&b[0..7], &[0x48, 0x8D, 0x85, 0xF8, 0xFF, 0xFF, 0xFF]); // lea rax, [rbp-8]
        assert_eq!(rip_patch, 10);
        assert_eq!(&b[7..14], &[0x48, 0x8D, 0x05, 0, 0, 0, 0]); // lea rax, [rip+0]
        assert_eq!(call_patch, 15);
        assert_eq!(&b[14..19], &[0xE8, 0, 0, 0, 0]); // call rel32
        assert_eq!(&b[19..22], &[0x48, 0x8B, 0x00]); // mov rax, [rax]
        assert_eq!(&b[22..25], &[0x48, 0x63, 0x00]); // movsxd rax, [rax]
        assert_eq!(&b[25..29], &[0x48, 0x0F, 0xB6, 0x00]); // movzx rax, byte [rax]
        assert_eq!(&b[29..31], &[0x89, 0x01]); // mov [rcx], eax
        assert_eq!(&b[31..33], &[0x88, 0x01]); // mov [rcx], al
        assert_eq!(&b[33..37], &[0x48, 0x0F, 0xBE, 0xC0]); // movsx rax, al
        assert_eq!(&b[37..39], &[0x89, 0xC0]); // mov eax, eax
    }

    #[test]
    fn encodes_lock_xadd_64() {
        let mut asm = X64Assembler::new();
        asm.lock_xadd_64(Reg::Rcx, Reg::Rax);
        assert_eq!(asm.bytes(), &[0xF0, 0x48, 0x0F, 0xC1, 0x01]);
    }
}

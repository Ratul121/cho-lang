//! 100% zero-linker standalone Linux x86-64 static ELF64 executable emitter (`--standalone`).
//! Emits a directly runnable `ET_EXEC` binary with a tiny `_start` -> `call main` -> `SYS_exit` stub!

use std::collections::HashMap;

use crate::codegen::x86_64::{Reg, X64Assembler};
use crate::codegen::{CompiledModule, RelocKind};

const BASE_VADDR: u64 = 0x0040_0000;
const CODE_FILE_OFF: usize = 0x1000;
const CODE_VADDR: u64 = BASE_VADDR + (CODE_FILE_OFF as u64);

pub fn write_standalone_elf_exec(module: &CompiledModule) -> Result<Vec<u8>, String> {
    if !module.extern_symbols.is_empty() {
        return Err(format!(
            "--standalone mode e kono libc/extern function thakte parbe na (found: {})!",
            module.extern_symbols.join(", ")
        ));
    }

    let main_sym = module
        .symbols
        .iter()
        .find(|s| s.name == "main")
        .ok_or_else(|| "missing 'main' symbol for standalone ELF".to_string())?;

    // Build tiny _start stub:
    //   call main
    //   mov rdi, rax
    //   mov rax, 60 (SYS_exit)
    //   syscall
    let mut stub = X64Assembler::new();
    let call_patch = stub.call_rel32_extern();
    stub.mov_rr(Reg::Rdi, Reg::Rax);
    stub.mov_ri(Reg::Rax, 60);
    stub.syscall();
    while stub.offset() % 16 != 0 {
        stub.nop();
    }
    let mut stub_bytes = stub.into_bytes();
    let user_code_off_in_text = stub_bytes.len();
    let main_target = (user_code_off_in_text + main_sym.offset) as i64;
    let call_rel = (main_target - (call_patch as i64 + 4)) as i32;
    stub_bytes[call_patch..call_patch + 4].copy_from_slice(&call_rel.to_le_bytes());

    let mut text = stub_bytes;
    text.extend_from_slice(&module.code);

    let rodata_off_in_text = align_up(text.len(), 8);
    let rodata_vaddr = CODE_VADDR + rodata_off_in_text as u64;

    // Build rodata offset lookup
    let mut rodata_map: HashMap<&str, usize> = HashMap::new();
    for rs in &module.rodata_symbols {
        rodata_map.insert(rs.name.as_str(), rs.offset);
    }

    // Patch RIP-relative data relocations directly
    for rel in &module.relocations {
        if rel.kind == RelocKind::RipRelativeData {
            if let Some(&rs_off) = rodata_map.get(rel.symbol.as_str()) {
                let patch_pos = user_code_off_in_text + rel.offset;
                let target_va = (rodata_vaddr + rs_off as u64) as i64;
                let next_rip = (CODE_VADDR + (patch_pos + 4) as u64) as i64;
                let disp = i32::try_from(target_va - next_rip)
                    .map_err(|_| "standalone ELF relocation out of rel32 range".to_string())?;
                text[patch_pos..patch_pos + 4].copy_from_slice(&disp.to_le_bytes());
            }
        }
    }

    text.resize(rodata_off_in_text, 0);
    text.extend_from_slice(&module.rodata);

    let total_filesize = CODE_FILE_OFF + text.len();
    let mut buf = Vec::with_capacity(total_filesize);

    // Elf64_Ehdr (64 bytes)
    buf.extend_from_slice(&[0x7f, b'E', b'L', b'F']);
    buf.push(2); // ELFCLASS64
    buf.push(1); // ELFDATA2LSB
    buf.push(1); // EV_CURRENT
    buf.push(0); // ELFOSABI_NONE
    buf.extend_from_slice(&[0; 8]);
    push_u16(&mut buf, 2); // ET_EXEC
    push_u16(&mut buf, 62); // EM_X86_64
    push_u32(&mut buf, 1); // EV_CURRENT
    push_u64(&mut buf, CODE_VADDR); // e_entry = _start
    push_u64(&mut buf, 64); // e_phoff
    push_u64(&mut buf, 0); // e_shoff
    push_u32(&mut buf, 0); // e_flags
    push_u16(&mut buf, 64); // e_ehsize
    push_u16(&mut buf, 56); // e_phentsize
    push_u16(&mut buf, 1); // e_phnum
    push_u16(&mut buf, 0); // e_shentsize
    push_u16(&mut buf, 0); // e_shnum
    push_u16(&mut buf, 0); // e_shstrndx

    // Elf64_Phdr (56 bytes): single PT_LOAD covering headers + code + rodata
    push_u32(&mut buf, 1); // PT_LOAD
    push_u32(&mut buf, 5); // PF_R | PF_X
    push_u64(&mut buf, 0); // p_offset
    push_u64(&mut buf, BASE_VADDR); // p_vaddr
    push_u64(&mut buf, BASE_VADDR); // p_paddr
    push_u64(&mut buf, total_filesize as u64); // p_filesz
    push_u64(&mut buf, total_filesize as u64); // p_memsz
    push_u64(&mut buf, 0x1000); // p_align

    buf.resize(CODE_FILE_OFF, 0);
    buf.extend_from_slice(&text);

    Ok(buf)
}

fn align_up(val: usize, align: usize) -> usize {
    (val + align - 1) & !(align - 1)
}

fn push_u16(buf: &mut Vec<u8>, v: u16) {
    buf.extend_from_slice(&v.to_le_bytes());
}

fn push_u32(buf: &mut Vec<u8>, v: u32) {
    buf.extend_from_slice(&v.to_le_bytes());
}

fn push_u64(buf: &mut Vec<u8>, v: u64) {
    buf.extend_from_slice(&v.to_le_bytes());
}

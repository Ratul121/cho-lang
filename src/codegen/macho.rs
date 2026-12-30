//! 100% from-scratch Mach-O 64-bit relocatable object (.o) writer for macOS x86_64.
//! Supports __TEXT,__text, __TEXT,__cstring, local/external/undefined symbols, and relocations.

use std::collections::HashMap;

use crate::codegen::{CompiledModule, RelocKind};

const MH_MAGIC_64: u32 = 0xfeed_facf;
const CPU_TYPE_X86_64: u32 = 0x0100_0007;
const CPU_SUBTYPE_X86_64_ALL: u32 = 3;
const MH_OBJECT: u32 = 1;

const LC_SYMTAB: u32 = 0x02;
const LC_SEGMENT_64: u32 = 0x19;
const LC_BUILD_VERSION: u32 = 0x32;

const PLATFORM_MACOS: u32 = 1;
const VM_PROT_RWX: u32 = 7;

const S_CSTRING_LITERALS: u32 = 0x0000_0002;
const S_ATTR_PURE_INSTRUCTIONS: u32 = 0x8000_0000;
const S_ATTR_SOME_INSTRUCTIONS: u32 = 0x0000_0400;

const N_UNDF: u8 = 0x00;
const N_EXT: u8 = 0x01;
const N_SECT: u8 = 0x0e;

const X86_64_RELOC_SIGNED: u32 = 1;
const X86_64_RELOC_BRANCH: u32 = 2;

/// Serialize a `CompiledModule` into a valid macOS x86_64 Mach-O `.o` byte buffer.
pub fn write_macho_object(module: &CompiledModule) -> Vec<u8> {
    let has_rodata = !module.rodata.is_empty();
    let nsects: usize = if has_rodata { 2 } else { 1 };

    let header_size: usize = 32;
    let seg_cmd_size: usize = 72 + 80 * nsects;
    let build_ver_size: usize = 24;
    let symtab_cmd_size: usize = 24;
    let sizeofcmds: usize = seg_cmd_size + build_ver_size + symtab_cmd_size;

    // Section layout inside segment
    let text_offset = align_up(header_size + sizeofcmds, 16);
    let text_size = module.code.len();
    let cstring_addr = align_up(text_size, 8);
    let seg_filesize = if has_rodata {
        cstring_addr + module.rodata.len()
    } else {
        text_size
    };

    // Relocations follow section data (4-byte aligned)
    let reloff = if module.relocations.is_empty() {
        0
    } else {
        align_up(text_offset + seg_filesize, 4)
    };
    let nreloc = module.relocations.len();
    let after_relocs = if nreloc == 0 {
        text_offset + seg_filesize
    } else {
        reloff + nreloc * 8
    };

    // Build symbol table entries & string table:
    //   1. local rodata symbols (n_sect = 2, non-external)
    //   2. global defined functions (n_sect = 1, N_EXT)
    //   3. global undefined externs (n_sect = 0, N_UNDF | N_EXT)
    struct SymEntry {
        strx: u32,
        n_type: u8,
        n_sect: u8,
        n_value: u64,
    }

    let mut strtab: Vec<u8> = vec![0];
    let mut syms: Vec<SymEntry> = Vec::new();
    let mut sym_indices: HashMap<String, u32> = HashMap::new();

    for rsym in &module.rodata_symbols {
        let strx = strtab.len() as u32;
        strtab.extend_from_slice(rsym.name.as_bytes());
        strtab.push(0);
        let idx = syms.len() as u32;
        sym_indices.insert(rsym.name.clone(), idx);
        syms.push(SymEntry {
            strx,
            n_type: N_SECT, // local symbol in section 2
            n_sect: 2,
            n_value: (cstring_addr + rsym.offset) as u64,
        });
    }

    for def in &module.symbols {
        let strx = strtab.len() as u32;
        strtab.extend_from_slice(def.name.as_bytes());
        strtab.push(0);
        let idx = syms.len() as u32;
        sym_indices.insert(def.name.clone(), idx);
        syms.push(SymEntry {
            strx,
            n_type: N_SECT | N_EXT,
            n_sect: 1,
            n_value: def.offset as u64,
        });
    }

    for ext in &module.extern_symbols {
        let strx = strtab.len() as u32;
        strtab.extend_from_slice(ext.as_bytes());
        strtab.push(0);
        let idx = syms.len() as u32;
        sym_indices.insert(ext.clone(), idx);
        syms.push(SymEntry {
            strx,
            n_type: N_UNDF | N_EXT,
            n_sect: 0,
            n_value: 0,
        });
    }

    while strtab.len() % 8 != 0 {
        strtab.push(0);
    }

    let symtab_offset = align_up(after_relocs, 8);
    let strtab_offset = symtab_offset + syms.len() * 16;

    let mut buf = Vec::with_capacity(strtab_offset + strtab.len());

    // 1. mach_header_64 (32 bytes)
    push_u32(&mut buf, MH_MAGIC_64);
    push_u32(&mut buf, CPU_TYPE_X86_64);
    push_u32(&mut buf, CPU_SUBTYPE_X86_64_ALL);
    push_u32(&mut buf, MH_OBJECT);
    push_u32(&mut buf, 3); // LC_SEGMENT_64, LC_BUILD_VERSION, LC_SYMTAB
    push_u32(&mut buf, sizeofcmds as u32);
    push_u32(&mut buf, 0); // flags: keep contiguous __text layout
    push_u32(&mut buf, 0); // reserved

    // 2. LC_SEGMENT_64 (72 bytes)
    push_u32(&mut buf, LC_SEGMENT_64);
    push_u32(&mut buf, seg_cmd_size as u32);
    push_fixed_str(&mut buf, "", 16);
    push_u64(&mut buf, 0); // vmaddr
    push_u64(&mut buf, seg_filesize as u64); // vmsize
    push_u64(&mut buf, text_offset as u64); // fileoff
    push_u64(&mut buf, seg_filesize as u64); // filesize
    push_u32(&mut buf, VM_PROT_RWX);
    push_u32(&mut buf, VM_PROT_RWX);
    push_u32(&mut buf, nsects as u32);
    push_u32(&mut buf, 0);

    // section_64 #1: __TEXT, __text
    push_fixed_str(&mut buf, "__text", 16);
    push_fixed_str(&mut buf, "__TEXT", 16);
    push_u64(&mut buf, 0);
    push_u64(&mut buf, text_size as u64);
    push_u32(&mut buf, text_offset as u32);
    push_u32(&mut buf, 4); // align 2^4 = 16
    push_u32(&mut buf, reloff as u32);
    push_u32(&mut buf, nreloc as u32);
    push_u32(&mut buf, S_ATTR_PURE_INSTRUCTIONS | S_ATTR_SOME_INSTRUCTIONS);
    push_u32(&mut buf, 0);
    push_u32(&mut buf, 0);
    push_u32(&mut buf, 0);

    // section_64 #2: __TEXT, __cstring (if any string literals)
    if has_rodata {
        push_fixed_str(&mut buf, "__cstring", 16);
        push_fixed_str(&mut buf, "__TEXT", 16);
        push_u64(&mut buf, cstring_addr as u64);
        push_u64(&mut buf, module.rodata.len() as u64);
        push_u32(&mut buf, (text_offset + cstring_addr) as u32);
        push_u32(&mut buf, 0); // align 2^0 = 1
        push_u32(&mut buf, 0);
        push_u32(&mut buf, 0);
        push_u32(&mut buf, S_CSTRING_LITERALS);
        push_u32(&mut buf, 0);
        push_u32(&mut buf, 0);
        push_u32(&mut buf, 0);
    }

    // 3. LC_BUILD_VERSION (24 bytes)
    let ver_15_0: u32 = 15 << 16;
    push_u32(&mut buf, LC_BUILD_VERSION);
    push_u32(&mut buf, build_ver_size as u32);
    push_u32(&mut buf, PLATFORM_MACOS);
    push_u32(&mut buf, ver_15_0);
    push_u32(&mut buf, ver_15_0);
    push_u32(&mut buf, 0);

    // 4. LC_SYMTAB (24 bytes)
    push_u32(&mut buf, LC_SYMTAB);
    push_u32(&mut buf, symtab_cmd_size as u32);
    push_u32(&mut buf, symtab_offset as u32);
    push_u32(&mut buf, syms.len() as u32);
    push_u32(&mut buf, strtab_offset as u32);
    push_u32(&mut buf, strtab.len() as u32);

    debug_assert_eq!(buf.len(), header_size + sizeofcmds);

    // Section contents
    buf.resize(text_offset, 0);
    buf.extend_from_slice(&module.code);
    if has_rodata {
        buf.resize(text_offset + cstring_addr, 0);
        buf.extend_from_slice(&module.rodata);
    }

    // Relocations (8 bytes each)
    if nreloc > 0 {
        buf.resize(reloff, 0);
        for rel in &module.relocations {
            let sym_idx = sym_indices[&rel.symbol];
            let r_type = match rel.kind {
                RelocKind::CallBranch => X86_64_RELOC_BRANCH,
                RelocKind::RipRelativeData => X86_64_RELOC_SIGNED,
            };
            let word2: u32 = (sym_idx & 0x00ff_ffff)
                | (1 << 24) // r_pcrel = 1
                | (2 << 25) // r_length = 2 (4 bytes)
                | (1 << 27) // r_extern = 1
                | (r_type << 28);
            push_u32(&mut buf, rel.offset as u32);
            push_u32(&mut buf, word2);
        }
    }

    // Symbol table (nlist_64, 16 bytes each)
    buf.resize(symtab_offset, 0);
    for sym in &syms {
        push_u32(&mut buf, sym.strx);
        buf.push(sym.n_type);
        buf.push(sym.n_sect);
        push_u16(&mut buf, 0);
        push_u64(&mut buf, sym.n_value);
    }

    // String table
    debug_assert_eq!(buf.len(), strtab_offset);
    buf.extend_from_slice(&strtab);

    buf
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

fn push_fixed_str(buf: &mut Vec<u8>, s: &str, len: usize) {
    let bytes = s.as_bytes();
    let copy_len = bytes.len().min(len);
    buf.extend_from_slice(&bytes[..copy_len]);
    for _ in copy_len..len {
        buf.push(0);
    }
}

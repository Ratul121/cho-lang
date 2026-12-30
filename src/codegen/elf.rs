//! 100% from-scratch ELF 64-bit relocatable object (.o) writer for Linux x86_64.

use std::collections::HashMap;

use crate::codegen::{CompiledModule, RelocKind};

const ELFCLASS64: u8 = 2;
const ELFDATA2LSB: u8 = 1;
const EV_CURRENT: u8 = 1;
const ET_REL: u16 = 1;
const EM_X86_64: u16 = 62;

const SHT_NULL: u32 = 0;
const SHT_PROGBITS: u32 = 1;
const SHT_SYMTAB: u32 = 2;
const SHT_STRTAB: u32 = 3;
const SHT_RELA: u32 = 4;

const SHF_ALLOC: u64 = 0x2;
const SHF_EXECINSTR: u64 = 0x4;
const SHF_INFO_LINK: u64 = 0x40;

const STB_LOCAL: u8 = 0;
const STB_GLOBAL: u8 = 1;
const STT_NOTYPE: u8 = 0;
const STT_OBJECT: u8 = 1;
const STT_FUNC: u8 = 2;

const R_X86_64_PC32: u32 = 2;
const R_X86_64_PLT32: u32 = 4;

/// Serialize a `CompiledModule` into a valid Linux x86_64 ELF64 `.o` byte buffer.
pub fn write_elf_object(module: &CompiledModule) -> Vec<u8> {
    // Section header string table (.shstrtab)
    let mut shstrtab: Vec<u8> = vec![0];
    let name_text = add_str(&mut shstrtab, ".text");
    let name_rodata = add_str(&mut shstrtab, ".rodata");
    let name_rela_text = add_str(&mut shstrtab, ".rela.text");
    let name_symtab = add_str(&mut shstrtab, ".symtab");
    let name_strtab = add_str(&mut shstrtab, ".strtab");
    let name_shstrtab = add_str(&mut shstrtab, ".shstrtab");
    let name_note_gnu = add_str(&mut shstrtab, ".note.GNU-stack");

    // Symbol string table (.strtab) and symbol table (.symtab)
    let mut strtab: Vec<u8> = vec![0];
    let mut symtab_bytes: Vec<u8> = Vec::new();
    let mut sym_indices: HashMap<String, u32> = HashMap::new();
    let mut sym_count: u32 = 0;

    // Index 0: STN_UNDEF
    push_elf_sym(&mut symtab_bytes, 0, 0, 0, 0, 0);
    sym_count += 1;

    // Local rodata symbols (section 2: .rodata)
    for rsym in &module.rodata_symbols {
        let name_off = add_str(&mut strtab, &rsym.name);
        sym_indices.insert(rsym.name.clone(), sym_count);
        push_elf_sym(
            &mut symtab_bytes,
            name_off,
            (STB_LOCAL << 4) | STT_OBJECT,
            2,
            rsym.offset as u64,
            0,
        );
        sym_count += 1;
    }

    let first_global_idx = sym_count;

    // Global defined functions (section 1: .text)
    for def in &module.symbols {
        let name_off = add_str(&mut strtab, &def.name);
        sym_indices.insert(def.name.clone(), sym_count);
        push_elf_sym(
            &mut symtab_bytes,
            name_off,
            (STB_GLOBAL << 4) | STT_FUNC,
            1,
            def.offset as u64,
            0,
        );
        sym_count += 1;
    }

    // Global undefined externs (SHN_UNDEF = 0)
    for ext in &module.extern_symbols {
        let name_off = add_str(&mut strtab, ext);
        sym_indices.insert(ext.clone(), sym_count);
        push_elf_sym(
            &mut symtab_bytes,
            name_off,
            (STB_GLOBAL << 4) | STT_NOTYPE,
            0,
            0,
            0,
        );
        sym_count += 1;
    }

    // .rela.text entries (Elf64_Rela: 24 bytes each)
    let mut rela_bytes: Vec<u8> = Vec::with_capacity(module.relocations.len() * 24);
    for rel in &module.relocations {
        let sym_idx = sym_indices[&rel.symbol] as u64;
        let r_type = match rel.kind {
            RelocKind::CallBranch => R_X86_64_PLT32,
            RelocKind::RipRelativeData => R_X86_64_PC32,
        } as u64;
        let r_info = (sym_idx << 32) | r_type;
        push_u64(&mut rela_bytes, rel.offset as u64);
        push_u64(&mut rela_bytes, r_info);
        push_i64(&mut rela_bytes, -4); // PC-relative addend for 4-byte disp at end of instruction
    }

    // File layout
    let ehdr_size = 64usize;
    let text_off = align_up(ehdr_size, 16);
    let rodata_off = align_up(text_off + module.code.len(), 8);
    let rela_off = align_up(rodata_off + module.rodata.len(), 8);
    let symtab_off = align_up(rela_off + rela_bytes.len(), 8);
    let strtab_off = symtab_off + symtab_bytes.len();
    let shstrtab_off = strtab_off + strtab.len();
    let shoff = align_up(shstrtab_off + shstrtab.len(), 8);

    let shnum: u16 = 8;
    let shstrndx: u16 = 6;

    let mut buf = Vec::with_capacity(shoff + (shnum as usize) * 64);

    // Elf64_Ehdr (64 bytes)
    buf.extend_from_slice(&[0x7f, b'E', b'L', b'F']); // e_ident[EI_MAG]
    buf.push(ELFCLASS64);
    buf.push(ELFDATA2LSB);
    buf.push(EV_CURRENT);
    buf.push(0); // ELFOSABI_NONE (System V)
    buf.extend_from_slice(&[0; 8]); // padding
    push_u16(&mut buf, ET_REL);
    push_u16(&mut buf, EM_X86_64);
    push_u32(&mut buf, EV_CURRENT as u32);
    push_u64(&mut buf, 0); // e_entry
    push_u64(&mut buf, 0); // e_phoff
    push_u64(&mut buf, shoff as u64); // e_shoff
    push_u32(&mut buf, 0); // e_flags
    push_u16(&mut buf, ehdr_size as u16); // e_ehsize
    push_u16(&mut buf, 0); // e_phentsize
    push_u16(&mut buf, 0); // e_phnum
    push_u16(&mut buf, 64); // e_shentsize
    push_u16(&mut buf, shnum); // e_shnum
    push_u16(&mut buf, shstrndx); // e_shstrndx
    debug_assert_eq!(buf.len(), ehdr_size);

    // Section payloads
    buf.resize(text_off, 0);
    buf.extend_from_slice(&module.code);

    buf.resize(rodata_off, 0);
    buf.extend_from_slice(&module.rodata);

    buf.resize(rela_off, 0);
    buf.extend_from_slice(&rela_bytes);

    buf.resize(symtab_off, 0);
    buf.extend_from_slice(&symtab_bytes);

    debug_assert_eq!(buf.len(), strtab_off);
    buf.extend_from_slice(&strtab);

    debug_assert_eq!(buf.len(), shstrtab_off);
    buf.extend_from_slice(&shstrtab);

    // Section headers (8 * 64 bytes)
    buf.resize(shoff, 0);

    // 0: SHT_NULL
    push_shdr(&mut buf, 0, SHT_NULL, 0, 0, 0, 0, 0, 0, 0);
    // 1: .text
    push_shdr(
        &mut buf,
        name_text,
        SHT_PROGBITS,
        SHF_ALLOC | SHF_EXECINSTR,
        text_off as u64,
        module.code.len() as u64,
        0,
        0,
        16,
        0,
    );
    // 2: .rodata
    push_shdr(
        &mut buf,
        name_rodata,
        SHT_PROGBITS,
        SHF_ALLOC,
        rodata_off as u64,
        module.rodata.len() as u64,
        0,
        0,
        8,
        0,
    );
    // 3: .rela.text
    push_shdr(
        &mut buf,
        name_rela_text,
        SHT_RELA,
        SHF_INFO_LINK,
        rela_off as u64,
        rela_bytes.len() as u64,
        4, // sh_link = .symtab
        1, // sh_info = .text
        8,
        24,
    );
    // 4: .symtab
    push_shdr(
        &mut buf,
        name_symtab,
        SHT_SYMTAB,
        0,
        symtab_off as u64,
        symtab_bytes.len() as u64,
        5, // sh_link = .strtab
        first_global_idx,
        8,
        24,
    );
    // 5: .strtab
    push_shdr(
        &mut buf,
        name_strtab,
        SHT_STRTAB,
        0,
        strtab_off as u64,
        strtab.len() as u64,
        0,
        0,
        1,
        0,
    );
    // 6: .shstrtab
    push_shdr(
        &mut buf,
        name_shstrtab,
        SHT_STRTAB,
        0,
        shstrtab_off as u64,
        shstrtab.len() as u64,
        0,
        0,
        1,
        0,
    );
    // 7: .note.GNU-stack (non-executable stack marker for Linux ld)
    push_shdr(
        &mut buf,
        name_note_gnu,
        SHT_PROGBITS,
        0,
        shoff as u64,
        0,
        0,
        0,
        1,
        0,
    );

    buf
}

fn add_str(table: &mut Vec<u8>, s: &str) -> u32 {
    let off = table.len() as u32;
    table.extend_from_slice(s.as_bytes());
    table.push(0);
    off
}

fn push_elf_sym(buf: &mut Vec<u8>, name: u32, info: u8, shndx: u16, value: u64, size: u64) {
    push_u32(buf, name);
    buf.push(info);
    buf.push(0); // st_other
    push_u16(buf, shndx);
    push_u64(buf, value);
    push_u64(buf, size);
}

#[allow(clippy::too_many_arguments)]
fn push_shdr(
    buf: &mut Vec<u8>,
    name: u32,
    sh_type: u32,
    flags: u64,
    offset: u64,
    size: u64,
    link: u32,
    info: u32,
    addralign: u64,
    entsize: u64,
) {
    push_u32(buf, name);
    push_u32(buf, sh_type);
    push_u64(buf, flags);
    push_u64(buf, 0); // sh_addr
    push_u64(buf, offset);
    push_u64(buf, size);
    push_u32(buf, link);
    push_u32(buf, info);
    push_u64(buf, addralign);
    push_u64(buf, entsize);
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

fn push_i64(buf: &mut Vec<u8>, v: i64) {
    buf.extend_from_slice(&v.to_le_bytes());
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::codegen::{Relocation, RodataSym, SymbolDef};

    #[test]
    fn emits_valid_elf64_header_and_relocs() {
        let module = CompiledModule {
            code: vec![0x48, 0x8D, 0x05, 0, 0, 0, 0, 0xE8, 0, 0, 0, 0, 0xC3],
            rodata: b"Salam\0".to_vec(),
            symbols: vec![SymbolDef {
                name: "main".into(),
                offset: 0,
            }],
            rodata_symbols: vec![RodataSym {
                name: "l_cho_str_0".into(),
                offset: 0,
            }],
            extern_symbols: vec!["puts".into()],
            relocations: vec![
                Relocation {
                    offset: 3,
                    symbol: "l_cho_str_0".into(),
                    kind: RelocKind::RipRelativeData,
                },
                Relocation {
                    offset: 8,
                    symbol: "puts".into(),
                    kind: RelocKind::CallBranch,
                },
            ],
        };

        let bytes = write_elf_object(&module);
        assert_eq!(&bytes[0..4], &[0x7f, b'E', b'L', b'F']);
        assert_eq!(bytes[4], ELFCLASS64);
        assert_eq!(bytes[5], ELFDATA2LSB);
        assert_eq!(u16::from_le_bytes([bytes[16], bytes[17]]), ET_REL);
        assert_eq!(u16::from_le_bytes([bytes[18], bytes[19]]), EM_X86_64);
        assert_eq!(u16::from_le_bytes([bytes[60], bytes[61]]), 8); // e_shnum
    }
}

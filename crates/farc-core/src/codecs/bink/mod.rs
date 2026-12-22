// bpku (Bink2 lossless recompressor decompressor) pure-Rust port.
// Translated from arc-bpku.dll (ClsMain 0x10017620, FUN_10017850,
// FUN_100207c0, FUN_100195c0, FUN_1001db50 and helpers).
use std::fmt;

#[derive(Debug)]
pub struct Error(pub String);
impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { write!(f, "{}", self.0) }
}
impl std::error::Error for Error {}
pub type Result<T> = std::result::Result<T, Error>;
fn err<T>(m: &str) -> Result<T> { Err(Error(m.to_string())) }

// ---------- range coder (prob16) ----------
#[derive(Clone)]
pub struct Coder {
    pub code: u32,
    pub range: u32,
    pub ptr: usize,
    pub data: Vec<u8>,
    pub probs: Vec<u16>,
}
impl Coder {
    pub fn new(data: &[u8], nprob: usize) -> Self {
        let mut code: u32 = 0;
        for i in 0..4 {
            let b = if i < data.len() { data[i] as u32 } else { 0 };
            code = (code << 8) | b;
        }
        // BE32: first byte is most significant
        let code = if data.len() >= 4 {
            u32::from_be_bytes([data[0], data[1], data[2], data[3]])
        } else { code };
        Coder { code, range: 0xffff_ffff, ptr: data.len().min(4), data: data.to_vec(), probs: vec![0x8000u16; nprob] }
    }
    #[inline]
    pub fn norm(&mut self) {
        while self.range < 0x100_0000 {
            let b = if self.ptr < self.data.len() { self.data[self.ptr] } else { 0 };
            self.ptr += 1;
            self.code = (self.code << 8) | b as u32;
            self.range <<= 8;
        }
    }
    // One prob16 bit. Returns 0 when code<bound, 1 otherwise.
    #[inline]
    pub fn bit(&mut self, idx: usize) -> Result<u32> {
        if idx >= self.probs.len() { return err("prob idx out of range"); }
        self.norm();
        let p = self.probs[idx] as u32;
        let bound = (((self.range as u64) * (p as u64)) >> 16) as u32;
        if self.code < bound {
            self.probs[idx] = (p + ((0xffff - p) >> 6)) as u16;
            self.range = bound;
            Ok(0)
        } else {
            self.probs[idx] = (p - (p >> 6)) as u16;
            self.range = self.range.wrapping_sub(bound);
            self.code = self.code.wrapping_sub(bound);
            Ok(1)
        }
    }
    // FUN_100195c0 signed decode with prob base `base` (entries).
    pub fn signed195(&mut self, base: usize, state: &mut u8) -> Result<i32> {
        let b = self.bit(base)?;
        if b == 1 { return Ok(0); }
        let sbit = self.bit(base + (*state as usize) + 1)?;
        *state = ((sbit as u8) + (*state) * 2) & 3;
        let mut m: usize = 1;
        for _ in 0..5 { let bit = self.bit(base + m + 5)?; m = m * 2 + bit as usize; }
        let nbits = (m & 0x1f) as u32;
        let mut val: u32 = 0;
        let mut m2: usize = 1;
        for i in 0..nbits {
            let bit = self.bit(base + m2 + 0x25)?;
            val |= bit << i;
            m2 = if m2 < 0x10 { m2 * 2 + bit as usize } else { (m2 & 0x1e) + bit as usize };
        }
        let mag = ((1u32 << nbits).wrapping_add(val)) as i32;
        Ok(if sbit != 0 { -mag } else { mag })
    }
}

// ---------- tables ----------
pub const DAT_1003119C: [u32; 16] = [0,0,1,3,7,15,31,63,127,255,511,1023,2047,4095,8191,16383];
pub const DAT_100311A0: [u32; 16] = [0,1,3,7,15,31,63,127,255,511,1023,2047,4095,8191,16383,32767];
pub const DAT_100311A4: [u32; 16] = [1,3,7,15,31,63,127,255,511,1023,2047,4095,8191,16383,32767,65535];
pub const DAT_100311AC: [u32; 16] = [7,15,31,63,127,255,511,1023,2047,4095,8191,16383,32767,65535,131071,262143];
pub const DAT_10031D5C: [u16; 16] = [422,17,67,4,132,37,807,165,294,935,1960,4008,1831,99,453,17];
pub const DAT_10031D78: [u16; 16] = [453,17,3,68,713,1737,199,1223,2761,3784,4809,5833,6857,34,100,200];
pub const DAT_10031E02: [u8; 16] = [0,0,0,15,0,15,15,15,0,15,15,15,15,15,15,15];
pub const DAT_10031E12: [u8; 16] = [2,3,4,8,80,114,111,102,114,97,103,101,114,0,128,24];
pub const DAT_10031DD4: [u16; 8] = [257,1539,3077,7173,6151,14343,22535,30727];
// FUN1e040 <8 branch indexes DAT_10031DD4 by RAW signed short (asm 0x1001e0c0): negative v reads preceding u16s.
pub const DAT_10031DD4_NEG: [u16; 7] = [26631,18439,10247,2055,5125,1029,515]; // indices -7..-1

// mode table @0x100318e0: per mode 21 strips: taps[16], fn addr
pub const MODE_TABLE: [[([u8; 12], u32); 21]; 2] = [
    [ // mode 0
        ([1,0,0,0,0,0,0,0,0,0,0,0], 0x10008510),
        ([2,3,4,5,6,7,8,9,10,11,12,13], 0x100032b0),
        ([0,0,0,0,0,0,0,0,0,0,0,0], 0),
        ([0,0,0,0,0,0,0,0,0,0,0,0], 0),
        ([0,0,0,0,0,0,0,0,0,0,0,0], 0),
        ([0,0,0,0,0,0,0,0,0,0,0,0], 0),
        ([0,0,0,0,0,0,0,0,0,0,0,0], 0),
        ([0,0,0,0,0,0,0,0,0,0,0,0], 0),
        ([0,0,0,0,0,0,0,0,0,0,0,0], 0),
        ([0,0,0,0,0,0,0,0,0,0,0,0], 0),
        ([0,0,0,0,0,0,0,0,0,0,0,0], 0),
        ([0,0,0,0,0,0,0,0,0,0,0,0], 0),
        ([0,0,0,0,0,0,0,0,0,0,0,0], 0),
        ([14,0,0,0,0,0,0,0,0,0,0,0], 0x10008010),
        ([15,16,17,0,0,0,0,0,0,0,0,0], 0x10001c90),
        ([0,0,0,0,0,0,0,0,0,0,0,0], 0),
        ([0,0,0,0,0,0,0,0,0,0,0,0], 0),
        ([18,19,20,0,0,0,0,0,0,0,0,0], 0x10001c90),
        ([0,0,0,0,0,0,0,0,0,0,0,0], 0),
        ([0,0,0,0,0,0,0,0,0,0,0,0], 0),
        ([21,0,0,0,0,0,0,0,0,0,0,0], 0x10021720),
    ],
    [ // mode 1
        ([1,0,0,0,0,0,0,0,0,0,0,0], 0x10021720),
        ([2,3,4,5,6,7,8,9,10,0,0,0], 0x1000ad50),
        ([0,0,0,0,0,0,0,0,0,0,0,0], 0),
        ([0,0,0,0,0,0,0,0,0,0,0,0], 0),
        ([0,0,0,0,0,0,0,0,0,0,0,0], 0),
        ([0,0,0,0,0,0,0,0,0,0,0,0], 0),
        ([0,0,0,0,0,0,0,0,0,0,0,0], 0),
        ([0,0,0,0,0,0,0,0,0,0,0,0], 0),
        ([0,0,0,0,0,0,0,0,0,0,0,0], 0),
        ([0,0,0,0,0,0,0,0,0,0,0,0], 0),
        ([0,0,0,0,0,0,0,0,0,0,0,0], 0),
        ([0,0,0,0,0,0,0,0,0,0,0,0], 0),
        ([0,0,0,0,0,0,0,0,0,0,0,0], 0),
        ([0,0,0,0,0,0,0,0,0,0,0,0], 0),
        ([0,0,0,0,0,0,0,0,0,0,0,0], 0),
        ([0,0,0,0,0,0,0,0,0,0,0,0], 0),
        ([0,0,0,0,0,0,0,0,0,0,0,0], 0),
        ([0,0,0,0,0,0,0,0,0,0,0,0], 0),
        ([0,0,0,0,0,0,0,0,0,0,0,0], 0),
        ([0,0,0,0,0,0,0,0,0,0,0,0], 0),
        ([0,0,0,0,0,0,0,0,0,0,0,0], 0),
    ],
];

// ---------- context ----------
#[derive(Default, Clone)]
pub struct Ctx {
    pub out_pos: usize,       // ctx[0] cursor into staging
    pub bit_acc: u32,         // ctx[2]
    pub bit_cnt: u32,         // ctx[3]
    pub w18: u32,             // ctx[6]  (+0x18) hdr@20
    pub c1c: u32,             // +0x1c hdr@24
    pub frames: u32,          // +0x20 = ctx20
    pub c24: u32,             // +0x24 hdr@40 (table1 count)
    pub c28: u8, pub c29: u8, pub c2a: u8,
    pub c2c: i32,             // +0x2c
    pub mode: u8,             // +0x31
    pub rev: u8,              // +0x32
    pub staging: Vec<u8>,     // +0x44 alloc
    pub table2b: Vec<[u32; 2]>, // +0x40 buffer entries (diff,bit)
    pub table1_ctx: Vec<u16>, // +0x38c shorts
    pub table1_ctx_b: Vec<u16>, // +0x38e bool shorts
    pub c164: u32, pub c168: u32, pub c16c: u32,
    pub c170: Vec<u32>,       // +0x170 plane stride cum array (8-byte entries: we store u32s)
    pub linebuf: Vec<u8>,     // +0x190
    pub c194: u32,            // +0x194 stride
    pub states: [u32; 8],     // ctx[0x66..0x6d] -> +0x198..
}

impl Ctx {
    pub fn put(&mut self, val: u32, n: u32) {
                if n == 0 { return; }
        let cnt = self.bit_cnt;
        let total = cnt + n;
        if total < 0x21 {
            self.bit_acc = self.bit_acc.wrapping_add(val << (cnt & 31));
            self.bit_cnt = total;
        } else {
            let part = if (32u32.wrapping_sub(cnt)) == 0 { 0 } else { val << (cnt & 31) };
            let w = self.bit_acc.wrapping_add(part);
            let b = w.to_le_bytes();
            if self.out_pos + 4 <= self.staging.len() {
                self.staging[self.out_pos..self.out_pos+4].copy_from_slice(&b);
            } else {
                // extend staging if needed (original would overflow; be safe)
                let need = self.out_pos + 4;
                if need > self.staging.len() { self.staging.resize(need, 0); }
                self.staging[self.out_pos..self.out_pos+4].copy_from_slice(&b);
            }
            self.out_pos += 4;
            self.bit_acc = val >> ((32u32.wrapping_sub(cnt)) & 31);
            self.bit_cnt = total - 32;
        }
    }
    pub fn put1(&mut self, bit: u32) { self.put(bit & 1, 1); }
    pub fn flush_word(&mut self) {
        let w = self.bit_acc;
        let b = w.to_le_bytes();
        if self.out_pos + 4 <= self.staging.len() {
            self.staging[self.out_pos..self.out_pos+4].copy_from_slice(&b);
        } else {
            let need = self.out_pos + 4;
            if need > self.staging.len() { self.staging.resize(need, 0); }
            self.staging[self.out_pos..self.out_pos+4].copy_from_slice(&b);
        }
        self.out_pos += 4;
        self.bit_acc = 0; self.bit_cnt = 0;
    }
}

pub fn zigzag(v: i32) -> u32 { ((v ^ (v >> 31)) - (v >> 31)) as u32 }

// Bink VLC encode of a signed short value (FUN_1001f7a0 step1 variant: abs<3 ...)
pub fn put_vlc_byte(ctx: &mut Ctx, orig: i32) {
    let a = zigzag(orig);
    if a < 3 {
        ctx.put(1u32 << a, a + 1);
    } else {
        ctx.put(0, 3);
        if a < 5 { ctx.put(a * 2 - 5, 2); } else { ctx.put(a * 2 - 10, 6); }
    }
    if orig != 0 { ctx.put1((orig >> 31) as u32 & 1); }
}
// VLC variant used for shorts arrays (abs<4 ...)
pub fn put_vlc_short(ctx: &mut Ctx, orig: i32) {
    let a0 = zigzag(orig);
            if a0 < 4 {
        let code = (!((1u32 << a0) ) ) & DAT_100311A4[a0 as usize];
        ctx.put(code, a0 + 1);
    } else {
        let mut v = a0 - 2;
        let bits = if v == 0 { 0 } else { 32 - v.leading_zeros() }; // position+1
        let code1 = (!((1u32) << ((bits + 2) & 31))) & DAT_100311AC[bits as usize];
        ctx.put(code1, bits + 3);
        let code2 = v & DAT_1003119C[bits as usize];
        ctx.put(code2, bits - 1);
        let _ = &mut v;
    }
    if orig != 0 { ctx.put1(((orig as u32) >> 31) & 1); }
}

// ---------- FUN_100207c0 ----------
pub fn fun207c0(payload: &[u8], ctx: &mut Ctx, out: &mut Vec<u8>) -> Result<()> {
    let mut c = Coder::new(payload, 0x484);
    // skip 6-bit chunks until zero chunk
    loop {
        let mut m: usize = 1;
        for _ in 0..6 { let b = c.bit(m)?; m = m * 2 + b as usize; }
        if (m & 0x3f) == 0 { break; }
    }
    let decode_byte = |c: &mut Coder, state: &mut u32| -> Result<u8> {
        let mut acc: u32 = 0;
        for _ in 0..8 {
            let bit = c.bit(64 + (*state as usize))?;
            acc = acc * 2 + bit;
            *state = (bit + (*state) * 2) & 3;
        }
        Ok(acc as u8)
    };
    let mut state: u32 = 0;
    let mut hdr = [0u8; 44];
    for i in 0..44 { hdr[i] = decode_byte(&mut c, &mut state)?; }
    out.extend_from_slice(&hdr);
    ctx.rev = hdr[0];
    let first3 = (hdr[0] as u32) | ((hdr[1] as u32) << 8) | ((hdr[2] as u32) << 16);
    let mut _hdrlen_extra = false;
    if first3 == 0x32424b {
        ctx.mode = 1;
        if hdr[3] >= 0x69 {
            let mut ex = [0u8; 4];
            for i in 0..4 { ex[i] = decode_byte(&mut c, &mut state)?; }
            out.extend_from_slice(&ex);
            _hdrlen_extra = true;
            let _ = _hdrlen_extra;
        }
    } else {
        ctx.mode = 0;
    }
    let get32 = |off: usize| -> u32 { u32::from_le_bytes([hdr[off], hdr[off+1], hdr[off+2], hdr[off+3]]) };
    let alloc_sz = ((get32(12).wrapping_add(0x200)) & 0xffff_fe00) as usize;
    if alloc_sz > 64*1024*1024 { return err("staging alloc too large"); }
    ctx.staging = vec![0u8; alloc_sz];
    ctx.w18 = get32(20);
    ctx.c1c = get32(24);
    ctx.frames = get32(8);
    ctx.c24 = get32(40);
    ctx.c2a = 0;
        let flags = get32(36); // uStack_78 = hdr@36
    // mode branches
    let do_tables = if ctx.mode == 0 {
        (flags & 0x8fed_ffff) == 0
    } else {
        (flags & 0x8fe8_ffe8) == 0
    };
    if ctx.mode != 0 && (flags & 0x8fe8_ffe8) == 0 {
        // plane setup (mask2 branch)
        let pv = (ctx.c1c.wrapping_add(0x1f)) & 0xffff_ffe0;
        if pv < 0x80 {
            ctx.c170 = vec![pv];
            ctx.c16c = 1;
        } else {
            let cnt = DAT_10031E12[(flags & 3) as usize] as u32;
            ctx.c16c = cnt;
            ctx.c170.clear();
            let mut cum: u32 = 0;
            let mut i: i32 = 0;
            loop {
                i += 1;
                let pv23: i32 = cnt as i32 - 2 * i;
                // uVar16 += (((pv + (-1-uVar16)) / (pv23+2)) + 0x20) & ~0x1f
                let d1 = (pv23 + 2) as u32;
                cum = cum.wrapping_add((((pv.wrapping_add(0u32.wrapping_sub(1).wrapping_sub(cum))) / d1).wrapping_add(0x20)) & 0xffff_ffe0);
                ctx.c170.push(cum);
                if pv23 + 1 < 2 { break; }
                let d2 = (pv23 + 1) as u32;
                cum = cum.wrapping_add((((pv.wrapping_add(0u32.wrapping_sub(1).wrapping_sub(cum))) / d2).wrapping_add(0x20)) & 0xffff_ffe0);
                ctx.c170.push(cum);
                if !(1 < pv23) { break; }
            }
            ctx.c170.push(pv);
        }
        ctx.c168 = (((ctx.c1c.wrapping_add(15)) & 0xffff_fff0) >> 3).wrapping_sub(1);
        let t = ctx.w18.wrapping_add(31);
        let u18 = (t >> 4) & 0xffff_fffe;
        ctx.c164 = ((t & 0xffff_ffe0) >> 3).wrapping_sub(1);
        ctx.c194 = u18.wrapping_add(2);
        ctx.linebuf = vec![0u8; (u18 * 2 + 4) as usize];
    }
    if !do_tables {
        // original returns -4 here (caller ignores); tables skipped
        return Ok(());
    }
    // LAB tables
    ctx.c28 = if (flags & 0x100000) != 0 { 1 } else { 0 };
    ctx.c29 = if (flags & 0x20000) != 0 { 1 } else { 0 };
    ctx.c2c = (if ctx.c28 != 0 { 0 } else { 1 }) + if ctx.c29 != 0 { 1 } else { 3 };
    let count1 = ctx.c24 as usize;
    let mut table1: Vec<u8> = vec![0u8; count1 * 12];
    if count1 != 0 {
        // loop1: u32s
        let mut st40: u32 = 0;
        let mut vals: Vec<u32> = Vec::new();
        for _ in 0..count1 {
            let mut v: u32 = 0;
            for _ in 0..32 {
                let bit = c.bit(64 + (st40 as usize))?;
                v = v * 2 + bit;
                st40 = (bit + st40 * 2) & 3;
            }
            vals.push(v);
        }
        for (i, v) in vals.iter().enumerate() {
            table1[i*4..i*4+4].copy_from_slice(&v.to_le_bytes());
        }
        // loop2
        let mut st2c: u32 = 0;
        ctx.table1_ctx = vec![0u16; count1];
        ctx.table1_ctx_b = vec![0u16; count1];
        for i in 0..count1 {
            let mut m1: usize = 1;
            for _ in 0..8 { let b = c.bit(0x88/2 + m1)?; m1 = m1*2 + b as usize; }
            let mut m2: usize = 1;
            for _ in 0..8 { let b = c.bit(0x288/2 + m2)?; m2 = m2*2 + b as usize; }
            let s17 = ((m1 & 0xff) as u16) | (((m2 & 0xff) as u16) << 8);
            let off6 = i * 4 + (count1.saturating_sub(1)) * 4 + 4;
            if off6 + 2 <= table1.len() { table1[off6..off6+2].copy_from_slice(&s17.to_le_bytes()); }
            let mut v16: u32 = 0;
            for _ in 0..16 {
                let bit = c.bit(64 + (st2c as usize))?;
                v16 = v16 * 2 + bit;
                st2c = (bit + st2c * 2) & 3;
            }
            let off7 = i * 4 + (count1.saturating_sub(1)) * 4 + 6;
            if off7 + 2 <= table1.len() { table1[off7..off7+2].copy_from_slice(&(v16 as u16).to_le_bytes()); }
            ctx.table1_ctx[i] = s17;
            if (v16 & 0x1000) == 0 { ctx.c2a = 1; }
            ctx.table1_ctx_b[i] = if (v16 & 0x2000) != 0 { 1 } else { 0 };
            let _ = i;
        }
        // loop3: another u32 per entry stored at pv+8+i*4 (for count1==1 matches; general: local_64=pv+(count-1)*4+8)
        // oracle: local_64 = pv + (count-1)*4 (uVar16*4) + (count-1)*4 (iVar19) + 8 = pv + count*8
        let mut st3c: u32 = 0;
        let base3 = count1 * 8;
        for i in 0..count1 {
            let mut v: u32 = 0;
            for _ in 0..32 {
                let bit = c.bit(64 + (st3c as usize))?;
                v = v * 2 + bit;
                st3c = (bit + st3c * 2) & 3;
            }
            let off = base3 + i * 4;
            if off + 4 <= table1.len() { table1[off..off+4].copy_from_slice(&v.to_le_bytes()); }
        }
    }
    out.extend_from_slice(&table1);
    // table2
    if ctx.frames > 10_000_000 { return err("frame count too large"); }
    let count2 = ctx.frames as usize;
    let nent = count2 + 1;
    let mut table2out: Vec<u8> = vec![0u8; nent * 4];
    let mut pv2: Vec<[u32;2]> = vec![[0,0]; nent];
    let mut cum: u32 = 0;
    for i in 0..nent {
        let mut node: u32 = 0;
        let mut chunk: u32 = 0;
        loop {
            let bit = c.bit(0x888/2 + (node as usize))?;
            if bit == 0 { node &= 0xfe; } else { node |= 1; }
            chunk = chunk * 2 + bit;
            node += 2;
            if node >= 0x40 { break; }
        }
        let prev = cum;
        cum = cum.wrapping_add(chunk);
        pv2[i] = [(cum & 0xffff_fffe).wrapping_sub(prev & 0xffff_fffe), cum & 1];
        table2out[i*4..i*4+4].copy_from_slice(&cum.to_le_bytes());
    }
    ctx.table2b = pv2;
    out.extend_from_slice(&table2out);
    Ok(())
}

// ---------- tap buffers ----------
#[derive(Clone)]
pub struct BufDesc {
    pub size: u32,
    pub bufs: [Vec<u8>; 2], // +0x14 = bufs[0], +0x18 = bufs[1]
    pub toggle: u8,         // byte +0x1d
    pub cur_buf: usize,     // field0 selected buffer index (by toggle at toggle-time)
    pub cur_off: usize,     // field0 cursor offset
}
impl BufDesc {
    pub fn new(size: usize) -> Self {
        BufDesc { size: size as u32, bufs: [vec![0u8; size], vec![0u8; size]], toggle: 0, cur_buf: 0, cur_off: 0 }
    }
    pub fn cur_byte(&self) -> u8 {
        let b = &self.bufs[self.cur_buf];
        if self.cur_off < b.len() { b[self.cur_off] } else { 0 }
    }
    pub fn cur_u32(&self) -> u32 {
        let b = &self.bufs[self.cur_buf];
        let o = self.cur_off;
        let mut v = 0u32;
        for i in 0..4 { let byte = if o + i < b.len() { b[o+i] } else { 0 }; v |= (byte as u32) << (8*i); }
        v
    }
    pub fn read_u8(&mut self) -> u8 { let v = self.cur_byte(); self.cur_off += 1; v }
    pub fn read_i16(&mut self) -> i16 {
        let b = &self.bufs[self.cur_buf]; let o = self.cur_off;
        let lo = if o < b.len() { b[o] as u16 } else { 0 };
        let hi = if o + 1 < b.len() { b[o+1] as u16 } else { 0 };
        self.cur_off += 2;
        ((hi << 8) | lo) as i16
    }
    pub fn peek_groups(&self, ngroups: usize) -> u32 {
        let mut mask: u32 = 0;
        let mut pos = self.cur_off;
        let b = &self.bufs[self.cur_buf];
        for g in 0..ngroups {
            let n = if pos < b.len() { b[pos] } else { 0 };
            if n != 0 { mask |= 1 << g; }
            pos += 1 + (n as usize) * 2;
        }
        mask
    }
    // write helpers for workers (ad50): buffer index selected by toggle^1 at call time handled by caller passing buf idx
    pub fn wbyte(&mut self, buf: usize, v: u8) {
        let b = &mut self.bufs[buf];
        // offset tracked externally via write cursors in worker; here use cur_off field2? use dedicated counters below
        let _ = (b, v);
    }
}

// Worker descriptor
pub struct Desc {
    pub size: u32,          // desc[2] (first-loop strip size)
    pub buf: Vec<u8>,       // desc[1] input chunk buffer
    pub chunk: u32,         // desc[0x11] (+0x44)
    pub taps: Vec<usize>,   // bufdesc indices
    pub fn_addr: u32,
    pub has_worker: bool,
    pub stop: u8,           // byte +0x3c
}

// ---------- FUN_1001f320 ----------
pub fn peek16_groups(bd: &BufDesc) -> u32 {
    let mut mask: u32 = 0;
    let mut pos = bd.cur_off;
    let b = &bd.bufs[bd.cur_buf];
    for g in 0..16 {
        let n = if pos < b.len() { b[pos] } else { 0 };
        if n != 0 { mask |= 1 << g; }
        pos += 1 + (n as usize) * 2;
    }
    mask
}

pub fn fun1f320(ctx: &mut Ctx, param2: u32, param3: u32, descs: &mut [BufDesc], a0_entry: usize, c0_entry: usize) -> Result<u32> {
    let mask = {
        let bd = &mut descs[c0_entry];
        let mut m: u32 = 0;
        let mut pos = bd.cur_off;
        let b = &bd.bufs[bd.cur_buf];
        for g in 0..16 {
            let n = if pos < b.len() { b[pos] } else { 0 };
            if n != 0 { m |= 1 << g; }
            pos += 1 + (n as usize) * 2;
        }
        let _ = pos;
        m
    };
    let pop = (param2 & 0xffff).count_ones();
    let mut u11: u32 = 16 - pop;
    let mut u10: u32 = 0xffff;
    if pop < 8 { u10 = 0; u11 = pop; }
    u10 ^= mask;
    ctx.put1(if u10 == 0 { 1 } else { 0 });
    if u10 != 0 {
        if u11 < 4 {
            // 4 nibbles low to high
            let mut v = u10;
            for _ in 0..4 {
                let nib = v & 0xf;
                if nib == 0 { ctx.put1(1); } else { ctx.put(nib * 2, 5); }
                v >>= 4;
            }
        } else {
            ctx.put(u10, 16);
        }
    }
    let mut ret = mask;
    if (param3 & 0x40000) == 0 || mask != 0 {
        let byte = descs[a0_entry].read_u8() as i8 as i32;
        ctx.put(byte as u32, 1);
        if byte != 0 { ret = mask.wrapping_add(mask << 16); }
    }
    Ok(ret)
}

// FUN10001000-specific VLC (helpers.c LAB_10001201): DAT_9c for <4, DAT_a4 plain code1 width bits+2, always sign bit.
pub fn put_vlc_g1000(ctx: &mut Ctx, orig: i32) {
    let a = zigzag(orig);
    if a < 4 {
        ctx.put(DAT_1003119C[a as usize], a);
    } else {
        let v = a - 2;
        let bits = if v == 0 { 0 } else { 32 - v.leading_zeros() };
        ctx.put(DAT_100311A4[bits as usize], bits + 2);
        ctx.put(v & DAT_1003119C[bits as usize], bits - 1);
    }
    ctx.put1(((orig as u32) >> 31) & 1);
}

// ---------- FUN_10001000 ----------
pub fn fun10001000(ctx: &mut Ctx, param2: u32, descs: &mut [BufDesc], c0_entry: usize) -> Result<()> {
    let table: &[u16; 16] = if (param2 & 0xffff_0000) != 0 { &DAT_10031D5C } else { &DAT_10031D78 };
    // oracle FUN10001000 loops up to 4 groups per call (LAB_10001040 counter)
    for _grp in 0..4 {
    let n = descs[c0_entry].read_u8() as usize;
    if n == 0 { continue; }
    let mut shorts: Vec<i16> = Vec::with_capacity(n);
    for _ in 0..n { shorts.push(descs[c0_entry].read_i16()); }
    // literal translation with 1-based idx1 (local_44), local_30 run counter
    let mut local_30: i32 = -1;
    let mut local_44: usize = 1; // 1-based
    let local_34: usize = n;
    let exit_l2c: usize = loop {
        local_30 -= 1;
        let p = local_44 - 1; // 0-based current
        let local_2c: usize;
        let local_28: i32;
        if local_30 < 1 {
            let cur = shorts.get(p).copied().unwrap_or(0) as i32;
            if cur == 0 {
                // count zero run starting at p
                let mut l2c: usize = local_44 + 1; // 1-based-ish as in pseudocode
                let mut i9: usize = 0;
                loop {
                    let u15 = l2c + 1;
                    let idx = local_44 + i9; // 0-based index into shorts (p+1+i9)
                    let v = shorts.get(idx).copied().unwrap_or(0);
                    if v != 0 { break; }
                    l2c = u15; i9 += 1;
                    if u15 > local_34 { break; }
                }
                let runlen = l2c - local_44;
                local_44 = runlen;
                if runlen > 10 {
                    let e = table[0x18/2] as u32;
                    ctx.put(e >> 4, e & 0xf);
                    ctx.put(runlen as u32, 6);
                    local_30 = 0;
                    local_28 = shorts.get(l2c - 1).copied().unwrap_or(0) as i32;
                    local_2c = l2c + 1;
                    // encode val, then advance
                    put_vlc_g1000(ctx, local_28);
                    if local_2c > local_34 { break local_2c; }
                    local_44 = local_2c;
                    continue;
                }
                local_30 = 0;
                local_28 = shorts.get(l2c - 1).copied().unwrap_or(0) as i32;
                local_2c = l2c + 1;
                // fallthrough to table-code put with local_44=runlen
                let eidx = (1 + local_44) as usize;
                let e = if eidx < 16 { table[eidx] as u32 } else { 0 };
                ctx.put(e >> 4, e & 0xf);
                put_vlc_g1000(ctx, local_28);
                if local_2c > local_34 { break local_2c; }
                local_44 = local_2c;
                continue;
            } else {
                // nonzero: look ahead 6
                let u15 = local_44 + 6;
                let mut u13 = local_44 + 1;
                local_2c = u13;
                if u15 <= local_34 {
                    let mut uu: usize = 0;
                    loop {
                        if shorts.get(local_44 + uu).copied().unwrap_or(0) == 0 { break; }
                        u13 = uu + 2 + local_44;
                        uu += 1;
                        if uu >= 6 { break; }
                    }
                }
                local_30 = 7;
                if u13 <= u15 { local_30 = 0; }
                let t44: i32 = if u15 < u13 { -1 } else { 0 };
                let e = if t44 < 0 { table[0] as u32 } else { table[1] as u32 };
                ctx.put(e >> 4, e & 0xf);
                local_28 = cur;
                put_vlc_g1000(ctx, local_28);
                if local_2c > local_34 { break local_2c; }
                local_44 = local_2c;
                continue;
            }
        } else {
            local_2c = local_44 + 1;
            local_28 = shorts.get(p).copied().unwrap_or(0) as i32;
            put_vlc_g1000(ctx, local_28);
            if local_2c > local_34 { break local_2c; }
            local_44 = local_2c;
            continue;
        }
    };
    // end marker: LAB_1000133f checks local_2c (next-index at exit) < 0x40, NOT n.
    // For n=63 exiting with local_2c=64/65 oracle puts NO marker (previously used n<0x40).
    if exit_l2c < 0x40 {
        let e = table[0x1a/2] as u32;
        ctx.put(e >> 4, e & 0xf);
    }
    }
    Ok(())
}

// ---------- FUN_1001e040 ----------
pub fn fun1e040(ctx: &mut Ctx, descs: &mut [BufDesc], e2: usize) -> Result<()> {
    let flag = descs[e2].read_u8() as i32;
        ctx.put1(flag as u32 & 1);
    let groups: u32 = if flag != 0 { 1 } else { 4 };
    for _ in 0..2 {
        for _ in 0..groups {
            let v = descs[e2].read_i16() as i32;
                        let a = zigzag(v);
            if a < 8 {
                let e = (if v < 0 { DAT_10031DD4_NEG[(v + 7) as usize] } else { DAT_10031DD4[v as usize] }) as u32;
                ctx.put(e >> 8, e & 7);
            } else {
                let bits = 32 - a.leading_zeros() - 1; // position of highest bit
                if bits + 1 < 15 {
                    ctx.put(1u32 << (bits + 1), bits + 2);
                    let val2 = ((if v >= 0 { 1 } else { 0 }) + (a - (1u32 << bits)) * 2) as u32;
                    ctx.put(val2, bits + 1);
                } else {
                    let val = (((if v >= 0 { 1 } else { 0 }) + a * 2) as u32).wrapping_shl(16);
                    ctx.put(val, 32);
                }
            }
        }
    }
    Ok(())
}

// ---------- FUN_10001700 ----------
// bit-reader based copy over entry e3 stream. param2 = bit count.
pub fn fun1700(ctx: &mut Ctx, descs: &mut [BufDesc], e3: usize, mut param2: u32) -> Result<()> {
        let flag = descs[e3].read_u8() as i8 as i32;
    ctx.put(flag as u32, 1);
    if flag == 0 {
        while param2 != 0 {
            let chunk = param2.min(8);
            let b = descs[e3].read_u8() as u32;
            ctx.put(b, chunk);
            param2 -= chunk;
            if param2 == 0 { return Ok(()); }
            let chunk2 = param2.min(8);
            let b2 = descs[e3].read_u8() as u32;
            ctx.put(b2, chunk2);
            param2 -= chunk2;
        }
        return Ok(());
    }
    // RLE bit copy (flag!=0): faithful translation of FUN_10001700 else-branch.
    let start_off = descs[e3].cur_off;
    descs[e3].cur_off = start_off + ((param2 + 7) >> 3) as usize;
    fn rd_word(bd: &BufDesc, off: usize) -> u32 {
        let b = &bd.bufs[bd.cur_buf];
        let mut v = 0u32;
        for i in 0..4 { let byte = if off + i < b.len() { b[off+i] } else { 0 }; v |= (byte as u32) << (8*i); }
        v
    }
    let mut local_38: u32 = 0;
    let mut i11: i32 = 0;
    let mut local_20: i32 = 0;
    let mut local_1c: u32 = 0;
    let mut cursor: usize = start_off;
    while param2 != 0 {
        let local_14: u32 = if param2 < 4 { 2 } else if param2 < 0x10 { 4 } else { 5 };
        let mut u10: u32 = local_14 + 1;
        let mut local_28: u32;
        let u5: i32;
        if local_20 == 3 {
            local_1c ^= 1;
            let mut u5v = i11 - 1;
            if u5v < 0 {
                u5v = i11 + 0x1f;
                local_28 = rd_word(&descs[e3], cursor); cursor += 4;
                local_28 >>= ((1 - i11) as u32) & 0x1f;
            } else {
                local_28 = local_38 >> 1;
            }
            u10 = local_14;
            u5 = u5v;
        } else if i11 == 0 {
            local_1c = rd_word(&descs[e3], cursor); cursor += 4;
            local_28 = local_1c >> 1;
            local_1c &= 1;
            u5 = 0x1f;
        } else {
            u5 = i11 - 1;
            local_1c = local_38 & 1;
            local_28 = local_38 >> 1;
        }
        let mut u7: u32 = param2 - 1;
        if u7 <= u10 { u10 = u7; }
        let mut local_18: u32 = local_28;
        if u5 < u10 as i32 {
            local_18 = (rd_word(&descs[e3], cursor) << ((u5 as u32) & 0x1f)) | local_28;
        }
        local_18 &= DAT_100311A0[u10 as usize];
        let mask = DAT_100311A0[u10 as usize];
                if (((local_1c << 31) as i32 >> 31) as u32 & mask) == local_18 {
            ctx.put1(1);
            if local_20 != 3 { ctx.put1(local_1c); }
            let i6: i32 = u5 - u10 as i32;
            if i6 < 0 {
                i11 = i6 + 0x20;
                local_38 = rd_word(&descs[e3], cursor); cursor += 4;
                local_38 >>= ((-(i6 as i8)) as u32) & 0x1f;
            } else {
                local_38 = local_28 >> (u10 & 0x1f);
                i11 = i6;
            }
            u7 = u7.wrapping_sub(u10);
            if u7 == 0 { return Ok(()); }
            let mut local40: u32 = 0;
            let mut u10c: u32 = DAT_100311A0[local_14 as usize];
            if u7 <= DAT_100311A0[local_14 as usize] { u10c = u7; }
            if u10c == 0 {
                local_20 = 1;
            } else {
                let mut i6b: i32 = i11;
                loop {
                    let mut u5b: u32 = local_38;
                    if i6b == 0 { u5b = rd_word(&descs[e3], cursor) | local_38; }
                    if (u5b & 1) != local_1c { i11 = i6b; break; }
                    let mut ni11: i32 = i6b - 1;
                    if ni11 < 0 {
                        ni11 = i6b + 0x1f;
                        local_38 = rd_word(&descs[e3], cursor); cursor += 4;
                        local_38 >>= ((1 - i6b) as u32) & 0x1f;
                    } else {
                        local_38 >>= 1;
                    }
                    i11 = ni11;
                    local40 += 1;
                    i6b = i11;
                    if local40 >= u10c { break; }
                }
                local_20 = if u10c <= local40 { 1 } else { 3 };
            }
            ctx.put(local40, local_14);
            param2 = u7.wrapping_sub(local40);
        } else {
            ctx.put1(0);
            if local_20 != 3 { ctx.put1(local_1c); }
            let mut u9: u32 = 4;
            if u7 < 5 { u9 = u7; }
            param2 = u7.wrapping_sub(u9);
            let i6: i32 = u5 - u9 as i32;
            let local_30: u32;
            if i6 < 0 {
                i11 = i6 + 0x20;
                let w = rd_word(&descs[e3], cursor); cursor += 4;
                local_30 = (local_28 | (w << ((u5 as u32) & 0x1f))) & DAT_100311A0[u9 as usize];
                local_38 = w >> (((-(i6 as i8)) as u32) & 0x1f);
            } else {
                local_30 = DAT_100311A0[u9 as usize] & local_28;
                local_38 = local_28 >> (u9 & 0x1f);
                i11 = i6;
            }
            ctx.put(local_30, u9);
            local_20 = 2;
        }
    }
    Ok(())
}

// ---------- shared segments for FUN_1001f7a0 / FUN_1001e2b0 ----------
fn encode_shorts(ctx: &mut Ctx, descs: &mut [BufDesc], entry: usize, count: usize) -> Result<()> {
    let mut vals = [0i16; 16];
    for i in 0..count { vals[i] = descs[entry].read_i16(); }
        let mut flag: u32 = if vals[0] != 0 { 1 } else { 0 };
    if vals[..count].iter().any(|&v| v != 0) { if count > 1 { flag = 1; } }
    // original: flag = first!=0; for i>=1 if vals[i]!=0 flag=1
    if count >= 1 && vals[..count].iter().any(|&v| v != 0) { flag = 1; }
    ctx.put1(flag);
    if flag != 0 {
        for i in 0..count { put_vlc_short(ctx, vals[i] as i32); }
    }
    Ok(())
}

fn seg_mask_byte(ctx: &mut Ctx, descs: &mut [BufDesc], state_idx: usize, a0_entry: usize, c0_entry: usize) -> Result<u32> {
    let mask8 = descs[c0_entry].peek_groups(4);
    // oracle: peek4 only, no advance (consumption by following FUN10001000)
    let old = ctx.states[state_idx];
    let base = (DAT_10031E02[(old & 0xf) as usize] as u32).wrapping_add(old & 0xf0000);
    let b = descs[a0_entry].read_u8() as i8 as i32;
    let newstate: u32;
    if b == 0 {
        ctx.put(mask8 * 2, 5);
        let b2 = descs[a0_entry].read_u8() as i8 as i32;
        ctx.put(b2 as u32, 1);
        newstate = mask8.wrapping_add(if b2 != 0 { mask8 << 16 } else { 0 });
    } else {
        ctx.put1(1);
        newstate = base;
    }
    ctx.states[state_idx] = newstate;
    Ok(newstate)
}

fn seg_f320(ctx: &mut Ctx, descs: &mut [BufDesc], state_idx: usize, param3: u32, a0_entry: usize, c0_entry: usize) -> Result<u32> {
    let ret = fun1f320(ctx, ctx.states[state_idx], param3, descs, a0_entry, c0_entry)?;
    ctx.states[state_idx] = ret;
    encode_shorts(ctx, descs, a0_entry, 16)?;
    let mut v = ret;
    for _ in 0..4 { fun10001000(ctx, v, descs, c0_entry)?; v >>= 4; }
    Ok(ret)
}

// ---------- FUN_1001f7a0 (byte0) ----------
pub fn fun1f7a0(ctx: &mut Ctx, descs: &mut [BufDesc], pix_off: usize, param3: u32) -> Result<()> {
    // entries: +0x80=4 (byte), +0xa0=5 (shorts), +0xc0=6 (groups)
    let b = descs[4].read_u8();
    let residual = (b as i8) as i32 - ctx.linebuf[pix_off] as i32;
    put_vlc_byte(ctx, residual);
    ctx.linebuf[pix_off] = b;
    seg_f320(ctx, descs, 0, param3, 5, 6)?;
    let st1 = seg_mask_byte(ctx, descs, 1, 5, 6)?;
    encode_shorts(ctx, descs, 5, 4)?;
    fun10001000(ctx, st1, descs, 6)?;
    let st2 = seg_mask_byte(ctx, descs, 2, 5, 6)?;
    encode_shorts(ctx, descs, 5, 4)?;
    fun10001000(ctx, st2, descs, 6)?;
    if ctx.c28 != 0 {
        seg_f320(ctx, descs, 3, param3, 5, 6)?;
    }
    Ok(())
}

// ---------- FUN_1001e2b0 (byte1) ----------
pub fn fun1e2b0(ctx: &mut Ctx, descs: &mut [BufDesc], pix_off: usize, param3: u32) -> Result<()> {
    // entries: +0xe0=7 (byte), +0x100=8 (shorts), +0x120=9 (groups)
    let b = descs[7].read_u8();
    let residual = (b as i8) as i32 - ctx.linebuf[pix_off + 1] as i32;
    put_vlc_byte(ctx, residual);
    ctx.linebuf[pix_off + 1] = b;
    seg_f320(ctx, descs, 4, param3, 8, 9)?;
    let flag = descs[7].read_u8() as i32;
    ctx.put1(flag as u32 & 1);
    if flag == 0 {
        ctx.states[5] = 0;
        ctx.states[6] = 0;
    } else {
        let st5 = seg_mask_byte(ctx, descs, 5, 8, 9)?;
        encode_shorts(ctx, descs, 8, 4)?;
        fun10001000(ctx, st5, descs, 9)?;
        let st6 = seg_mask_byte(ctx, descs, 6, 8, 9)?;
        encode_shorts(ctx, descs, 8, 4)?;
        fun10001000(ctx, st6, descs, 9)?;
    }
    if ctx.c28 != 0 {
        seg_f320(ctx, descs, 7, param3, 8, 9)?;
    }
    Ok(())
}

fn median3(a: u8, b: u8, c: u8) -> u8 {
    let mut lo = a.min(b);
    if lo < c { lo = c; }
    let mut hi = a.max(b);
    if lo < hi { hi = lo; }
    hi
}

// ---------- FUN_1001db50 ----------
pub fn fun1db50(ctx: &mut Ctx, descs: &mut [BufDesc], param2: i32, param3: u32) -> Result<()> {
    if (param3 & 0x10000) != 0 {
        if (param3 & 0x8000) == 0 { fun1700(ctx, descs, 3, ctx.c168)?; }
        if (param3 & 0x4000) == 0 { fun1700(ctx, descs, 3, ctx.c164)?; }
    }
    let stride = ctx.c194 as usize;
    if param2 == 0 {
        if ctx.c16c == 0 { return Ok(()); }
        let mut u8_off: u32 = 0;
        for seg in 0..(ctx.c16c as usize) {
            if ctx.linebuf.len() > 1 { ctx.linebuf[0] = 0x10; ctx.linebuf[1] = 0x10; }
            let limit = if seg < ctx.c170.len() { ctx.c170[seg] } else { 0 };
            if u8_off < limit {
                let mut first_row = true;
                let mut cur_row: usize = 0;
                let mut prev_row: usize = stride;
                loop {
                    for s in ctx.states.iter_mut() { *s = 0; }
                    if ctx.w18 != 0 {
                        let mut hist: [u8; 3] = [2, 3, 1];
                        let mut xoff: usize = 0;
                        let mut iter: u32 = 0;
                        while iter * 32 < ctx.w18 {
                            iter += 1;
                            let ctl = descs[1].read_u8();
                                                        if ctl == hist[0] {
                                ctx.put1(1);
                            } else if ctl == hist[1] {
                                ctx.put(2, 2);
                                hist = [ctl, hist[0], hist[2]];
                            } else if ctl == hist[2] {
                                ctx.put(0, 3);
                                hist = [hist[0], ctl, hist[1]];
                            } else {
                                ctx.put(4, 3);
                                hist = [hist[0], hist[1], ctl];
                            }
                            if ctl == 0 {
                                fun1f7a0(ctx, descs, cur_row + xoff, param3)?;
                            } else if ctl != 1 {
                                if ctl == 2 {
                                    fun1e040(ctx, descs, 2)?;
                                } else if ctl == 3 {
                                    fun1e040(ctx, descs, 2)?;
                                    fun1e2b0(ctx, descs, cur_row + xoff, param3)?;
                                }
                            }
                            if first_row {
                                let a = ctx.linebuf[cur_row + xoff];
                                let b = ctx.linebuf[cur_row + xoff + 1];
                                ctx.linebuf[cur_row + xoff + 2] = a;
                                ctx.linebuf[cur_row + xoff + 3] = b;
                            } else {
                                let a0 = ctx.linebuf[prev_row + xoff];
                                let b0 = ctx.linebuf[prev_row + xoff + 2];
                                let c0 = ctx.linebuf[cur_row + xoff];
                                ctx.linebuf[cur_row + xoff + 2] = median3(a0, b0, c0);
                                let a1 = ctx.linebuf[prev_row + xoff + 1];
                                let b1 = ctx.linebuf[prev_row + xoff + 3];
                                let c1 = ctx.linebuf[cur_row + xoff + 1];
                                ctx.linebuf[cur_row + xoff + 3] = median3(a1, b1, c1);
                            }
                            xoff += 2;
                        }
                    }
                    first_row = false;
                    u8_off = u8_off.wrapping_add(32);
                    // copy first 2 bytes cur -> other row buffer
                    if prev_row + 1 < ctx.linebuf.len() && cur_row + 1 < ctx.linebuf.len() {
                        let v0 = ctx.linebuf[cur_row]; let v1 = ctx.linebuf[cur_row + 1];
                        ctx.linebuf[prev_row] = v0; ctx.linebuf[prev_row + 1] = v1;
                    }
                    if limit <= u8_off { break; }
                    // next row: cur = prev, prev = old cur
                    let tmp = cur_row; cur_row = prev_row; prev_row = tmp;
                }
            }
            ctx.flush_word();
        }
    } else if ctx.c16c != 0 {
        let mut u8_off: u32 = 0;
        for seg in 0..(ctx.c16c as usize) {
            if ctx.linebuf.len() > 1 { ctx.linebuf[0] = 0x10; }
            let limit = if seg < ctx.c170.len() { ctx.c170[seg] } else { 0 };
            if u8_off < limit {
                let mut first_row = true;
                let mut cur_row: usize = 0;
                let mut prev_row: usize = stride;
                loop {
                    for s in ctx.states[0..4].iter_mut() { *s = 0; }
                    if ctx.w18 != 0 {
                        let mut xoff: usize = 0;
                        let mut iter: u32 = 0;
                        while iter * 32 < ctx.w18 {
                            iter += 1;
                            fun1f7a0(ctx, descs, cur_row + xoff, param3)?;
                            if first_row {
                                let a = ctx.linebuf[cur_row + xoff];
                                let b = ctx.linebuf[cur_row + xoff + 1];
                                ctx.linebuf[cur_row + xoff + 2] = a;
                                ctx.linebuf[cur_row + xoff + 3] = b;
                            } else {
                                let a0 = ctx.linebuf[prev_row + xoff];
                                let b0 = ctx.linebuf[prev_row + xoff + 2];
                                let c0 = ctx.linebuf[cur_row + xoff];
                                ctx.linebuf[cur_row + xoff + 2] = median3(a0, b0, c0);
                            }
                            xoff += 2;
                        }
                    }
                    u8_off = u8_off.wrapping_add(32);
                    if prev_row + 1 < ctx.linebuf.len() && cur_row + 1 < ctx.linebuf.len() {
                        let v0 = ctx.linebuf[cur_row]; let v1 = ctx.linebuf[cur_row + 1];
                        ctx.linebuf[prev_row] = v0; ctx.linebuf[prev_row + 1] = v1;
                    }
                    if limit <= u8_off { break; }
                    first_row = false;
                    let tmp = cur_row; cur_row = prev_row; prev_row = tmp;
                }
            }
            ctx.flush_word();
        }
    }
    Ok(())
}

// ---------- ad50 worker (FUN_1000ad50) ----------
#[derive(Default)]
pub struct Ad50State {
    pub probs: Vec<u16>,
    pub ab8c4: [u8; 8],
    pub cum988: [u32; 8],
    pub initialized: bool,
    // ad50.rs persistent worker buffers (minimal extension)
    pub frame_idx: usize,
    pub hist14: Vec<u8>,
    pub hist15: Vec<u8>,
    pub work16: Vec<u8>,
    pub buf4e0: Vec<u8>,
    pub buf4dc: Vec<u8>,
}
impl Ad50State {
    pub fn init(&mut self) {
        if !self.initialized {
            self.probs = vec![0x8000u16; 0x2a24930];
            self.initialized = true;
        }
    }
}

// ---------- block decoder (FUN_10017850 mode1 path) ----------
pub struct Decoder {
    pub input: Vec<u8>,
    pub pos: usize,
    pub ctx: Ctx,
    pub bufdescs: Vec<BufDesc>,
    pub descs: Vec<Desc>,
    pub coder_b: Coder,
    pub ai: [i32; 21],
    pub state_bytes: [u8; 21],
    pub global_stop: bool,
    pub output: Vec<u8>,
    pub ad50: Ad50State,
}

impl Decoder {
    fn fun195c0_loop(&mut self) -> Result<()> {
        for i in 0..21 {
            if !self.descs[i].has_worker { break; }
            if self.global_stop { self.descs[i].stop = 1; continue; }
            let v = self.coder_b.signed195(i * 69, &mut self.state_bytes[i])?;
            self.ai[i] = self.ai[i].wrapping_add(v);
            let cum = self.ai[i];
            if cum == -1 {
                self.global_stop = true;
                self.descs[i].stop = 1;
            } else if cum < 0 {
                return err("negative chunk size");
            } else {
                if cum != 0 {
                    let n = cum as usize;
                    if self.pos + n > self.input.len() { return err("chunk overruns input"); }
                    if n > self.descs[i].buf.len() { return err("chunk exceeds desc buffer"); }
                    let chunk: Vec<u8> = self.input[self.pos..self.pos+n].to_vec();
                    self.pos += n;
                    self.descs[i].buf[..n].copy_from_slice(&chunk);
                }
                self.descs[i].chunk = cum as u32;
                            }
        }
        Ok(())
    }
    fn toggle_all(&mut self) {
        for bd in self.bufdescs.iter_mut() {
            bd.toggle ^= 1;
            bd.cur_buf = bd.toggle as usize;
            bd.cur_off = 0;
        }
            }
    fn run_workers(&mut self) -> Result<()> {
        for di in 0..self.descs.len() {
            if !self.descs[di].has_worker { continue; }
            if self.descs[di].stop != 0 { continue; }
            match self.descs[di].fn_addr {
                0x10021720 => {
                    let tap0 = self.descs[di].taps[0];
                    let n = self.descs[di].chunk as usize;
                    let src: Vec<u8> = self.descs[di].buf[..n.min(self.descs[di].buf.len())].to_vec();
                    let bd = &mut self.bufdescs[tap0];
                    let bi = (bd.toggle ^ 1) as usize;
                    let m = n.min(bd.bufs[bi].len()).min(src.len());
                    bd.bufs[bi][..m].copy_from_slice(&src[..m]);
                }
                0x1000ad50 => {
                    self.ad50_process(di)?;
                }
                other => return Err(Error(format!("unsupported worker fn {:#x}", other))),
            }
        }
        Ok(())
    }
    fn ad50_process(&mut self, di: usize) -> Result<()> {
        ad50::process(self, di)
    }

    pub fn decode_block(&mut self) -> Result<()> {
        // 5B header
        if self.pos + 5 > self.input.len() { return err("truncated block header"); }
        if self.input[self.pos..self.pos+4] != [0x42, 0x50, 0x4b, 0x01] { return err("bad BPK1 magic"); }
        let hlen = self.input[self.pos+4] as usize;
        self.pos += 5;
        if self.pos + hlen > self.input.len() { return err("truncated header1"); }
        let header1: Vec<u8> = self.input[self.pos..self.pos+hlen].to_vec();
        self.pos += hlen;
        let mut coder_a = Coder::new(&header1, 1518);
        let mut state_a: u8 = 0;
        let mut cum_a: i32 = 0;
        let mut desc_sizes = [0u32; 21];
        for i in 0..21 {
            let v = coder_a.signed195(0, &mut state_a)?;
            cum_a = cum_a.wrapping_add(v);
            desc_sizes[i] = cum_a.wrapping_mul(0x200) as u32;
        }
        if self.pos + 3 > self.input.len() { return err("truncated coded1 len"); }
        let coded1_len = (self.input[self.pos] as usize) | ((self.input[self.pos+1] as usize) << 8) | ((self.input[self.pos+2] as usize) << 16);
        self.pos += 3;
        if self.pos + coded1_len > self.input.len() { return err("truncated coded1"); }
        let coded1: Vec<u8> = self.input[self.pos..self.pos+coded1_len].to_vec();
        self.pos += coded1_len;
        let mut coder_b = Coder::new(&coded1, 1518);
        let mut st_b: u8 = 0;
        let delta = coder_b.signed195(1449, &mut st_b)?;
        if delta < 0 { return err("negative payload2 len"); }
        let plen = delta as usize;
        if self.pos + plen > self.input.len() { return err("truncated payload2"); }
        let payload2: Vec<u8> = self.input[self.pos..self.pos+plen].to_vec();
        self.pos += plen;
        self.coder_b = coder_b;
        fun207c0(&payload2, &mut self.ctx, &mut self.output)?;
                if self.ctx.mode == 0 { return err("mode0 blocks unsupported"); }
        // second strip-size loop continuing coderA + cum
        let mut tap_sizes = [0u32; 21];
        for i in 0..21 {
            let v = coder_a.signed195(0, &mut state_a)?;
            cum_a = cum_a.wrapping_add(v);
            tap_sizes[i] = cum_a.wrapping_mul(0x200) as u32;
        }
        if tap_sizes.iter().any(|&v| v > 256*1024*1024) || desc_sizes.iter().any(|&v| v > 256*1024*1024) { return err("strip size too large"); }
        self.bufdescs = (0..21).map(|i| BufDesc::new(tap_sizes[i] as usize)).collect();
        self.descs = Vec::new();
        for i in 0..21 {
            let (taps_arr, fna) = MODE_TABLE[self.ctx.mode as usize][i];
            let mut taps: Vec<usize> = Vec::new();
            for &t in taps_arr.iter() { if t == 0 { break; } taps.push((t - 1) as usize); }
            let has = !taps.is_empty();
            let buf = if has { vec![0u8; desc_sizes[i] as usize] } else { Vec::new() };
            self.descs.push(Desc { size: desc_sizes[i], buf, chunk: 0, taps, fn_addr: fna, has_worker: has, stop: 0 });
        }
        self.ai = [0; 21];
        self.state_bytes = [0; 21];
        self.global_stop = false;
        // phase A
        self.fun195c0_loop()?;
                self.toggle_all();
        self.run_workers()?;
        // phase B
        let frames = self.ctx.frames as usize;
        for frame in 0..frames {
            self.fun195c0_loop()?;
            self.toggle_all();
            self.run_workers()?;
            self.ctx.out_pos = 0;
                        // copy block (pseudo 11685): c24 entries from bufdescs[0] consumer slot
            for _ in 0..self.ctx.c24 {
                let count = {
                    let bd = &self.bufdescs[0];
                    let slot = bd.cur_buf; let off = bd.cur_off;
                    let b = &bd.bufs[slot];
                    let mut cnt = 0u32;
                    for i in 0..4 { if off + i < b.len() { cnt |= (b[off+i] as u32) << (8*i); } }
                    cnt
                };
                if self.ctx.staging.len() < self.ctx.out_pos + 4 { self.ctx.staging.resize(self.ctx.out_pos + 4, 0); }
                self.ctx.staging[self.ctx.out_pos..self.ctx.out_pos+4].copy_from_slice(&count.to_le_bytes());
                self.ctx.out_pos += 4;
                let n = count as usize;
                {
                    let bd = &mut self.bufdescs[0];
                    let slot = bd.cur_buf; let src_off = bd.cur_off + 4;
                    if self.ctx.staging.len() < self.ctx.out_pos + n { self.ctx.staging.resize(self.ctx.out_pos + n, 0); }
                    for i in 0..n {
                        self.ctx.staging[self.ctx.out_pos + i] = bd.bufs[slot].get(src_off + i).copied().unwrap_or(0);
                    }
                    bd.cur_off += 4 + n;
                }
                self.ctx.out_pos += n;
            }
            // word-copy (pseudo 11746): uStack_644 words from bufdescs[3] consumer cursor.
            // uStack_644 is ctx+0x16c (c16c: DAT_10031E12[flags&3], or 1 if pv<0x80).
            // (Previously guessed 2*c2c, which coincided only for flags 0x...13 with c2c=4.)
            let nwords = self.ctx.c16c as usize;
            let mut param3: u32 = 0;
            for w in 0..nwords {
                let word = {
                    let bd = &mut self.bufdescs[3];
                    let v = bd.cur_u32(); bd.cur_off += 4; v
                };
                if w == 0 { param3 = word; }
                if self.ctx.staging.len() < self.ctx.out_pos + 4 { self.ctx.staging.resize(self.ctx.out_pos + 4, 0); }
                self.ctx.staging[self.ctx.out_pos..self.ctx.out_pos+4].copy_from_slice(&word.to_le_bytes());
                self.ctx.out_pos += 4;
            }
            let param2 = if frame < self.ctx.table2b.len() { self.ctx.table2b[frame][1] as i32 } else { 0 };
            fun1db50(&mut self.ctx, &mut self.bufdescs, param2, param3)?;
                        let n = self.ctx.out_pos.min(self.ctx.staging.len());
            let seg: Vec<u8> = self.ctx.staging[..n].to_vec();
            self.output.extend_from_slice(&seg);
        }
        Ok(())
    }
}

// Ext semantics (xtool.exe bink external codec, memory mode; verified
// byte-exact vs xtool decode on streams 0/1/2): the bpku payload is first
// decoded standalone (no-ext output N). clsw's captured stdout under xtool
// pipes is N + b"EInOutError: Disk Full\r\n" (24B printed by the clsw host
// after decode). The ext tail segment is a zstd frame that xtool
// decompresses with that captured stdout as preset dictionary; the result
// replaces the output. Empty ext (or zero-length file) leaves output exact.
fn decode_noext(main: &[u8]) -> Result<Vec<u8>> {
    if main.len() < 4 || main[0..4] != [0x42, 0x50, 0x4b, 0x02] { return err("bad BPK2 magic"); }
    let mut dec = Decoder {
        input: main.to_vec(), pos: 4,
        ctx: Ctx::default(), bufdescs: Vec::new(), descs: Vec::new(),
        coder_b: Coder::new(&[], 1518), ai: [0; 21], state_bytes: [0; 21],
        global_stop: false, output: Vec::new(), ad50: Ad50State::default(),
    };
    loop {
        if dec.pos >= dec.input.len() { return err("missing end tag"); }
        let tag = dec.input[dec.pos]; dec.pos += 1;
        match tag & 3 {
            0 => {
                let n = 0x400000usize;
                if dec.pos + n > dec.input.len() { return err("raw copy overrun"); }
                let seg: Vec<u8> = dec.input[dec.pos..dec.pos+n].to_vec();
                dec.output.extend_from_slice(&seg);
                dec.pos += n;
            }
            1 => {
                if dec.pos + 2 > dec.input.len() { return err("truncated raw tag"); }
                let u24 = (tag as u32) | ((dec.input[dec.pos] as u32) << 8) | ((dec.input[dec.pos+1] as u32) << 16);
                dec.pos += 2;
                let n = (u24 >> 2) as usize;
                if dec.pos + n > dec.input.len() { return err("raw copy overrun"); }
                let seg: Vec<u8> = dec.input[dec.pos..dec.pos+n].to_vec();
                dec.output.extend_from_slice(&seg);
                dec.pos += n;
            }
            2 => dec.decode_block()?,
            _ => break,
        }
    }
    Ok(dec.output)
}

/// XTool `bink` (codec_id 4) restorer. Memory mode (option sign bit set):
/// bpku-decode `main` to N, then zstd-decompress `ext` with dictionary
/// N + b"EInOutError: Disk Full\r\n" (the captured clsw stdout under
/// xtool's pipes); the result must be exactly `old_size` bytes.
/// Streaming mode (option >= 0): plain bpku pass-through, ext ignored.
pub fn restore_bink(
    input: &[u8],
    ext: Option<&[u8]>,
    old_size: usize,
    option: i32,
) -> crate::error::Result<Vec<u8>> {
    use crate::error::FarcError;
    let bad = |r: Error| FarcError::CorruptedBlock { offset: 0, reason: format!("xtool bink: {r}") };
    let n = decode_noext(input).map_err(bad)?;
    if option < 0 {
        let ext = ext.ok_or_else(|| FarcError::CorruptedBlock {
            offset: 0,
            reason: "xtool bink memory-mode stream without ext".to_string(),
        })?;
        let mut dict = n;
        dict.extend_from_slice(b"EInOutError: Disk Full\r\n");
        let mut dec = zstd::bulk::Decompressor::with_dictionary(&dict)
            .map_err(|e| FarcError::CorruptedBlock { offset: 0, reason: format!("xtool bink ext zstd dict init: {e}") })?;
        let out = dec.decompress(ext, old_size)
            .map_err(|e| FarcError::CorruptedBlock { offset: 0, reason: format!("xtool bink ext zstd decompress: {e}") })?;
        if out.len() != old_size {
            return Err(FarcError::CorruptedBlock { offset: 0, reason: format!("xtool bink restored size mismatch: got {} expected {old_size}", out.len()) });
        }
        Ok(out)
    } else {
        if n.len() != old_size {
            return Err(FarcError::CorruptedBlock { offset: 0, reason: format!("xtool bink restored size mismatch: got {} expected {old_size}", n.len()) });
        }
        Ok(n)
    }
}



pub mod ad50;




#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stream0_fixtures_decode_byte_exact() {
        // Fixtures extracted from the fg-04 srep sample (stream0); skipped
        // when absent (dev-machine fixtures, not committed).
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../../build");
        let main = match std::fs::read(root.join("bk2_main0.bin")) {
            Ok(v) => v,
            Err(_) => return,
        };
        let ext = std::fs::read(root.join("bk2_ext0.bin")).unwrap();
        let with_ext = restore_bink(&main, Some(&ext), 3_838_212, 0xBBBC7B89u32 as i32)
            .expect("restore_bink with ext");
        let ref0 = std::fs::read(root.join("bk2_stream0_ref.bin")).unwrap();
        assert_eq!(with_ext, ref0, "ext-mode stream0 mismatch");
        let noext = restore_bink(&main, None, 3_838_208, 0).expect("restore_bink streaming");
        if let Ok(expect) = std::fs::read(root.join("bk2_main0_out.bin")) {
            assert_eq!(noext, expect, "no-ext stream0 mismatch");
        }
    }
}

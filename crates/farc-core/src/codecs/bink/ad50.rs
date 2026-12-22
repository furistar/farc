// FUN_1000ad50 (bpku strip worker, mode1 strip1) — partial faithful port.
// Translated sections (notes/workers.c line refs):
//   init          640-704   probs 0x2a24930 x u16=0x8000; pvVar14/pvVar15/pbVar16
//                           memset0 persist; pbStack_4e0/4dc alloc (w18>>5)+0x10
//   frame head    705-733   iStack_180=table2b[frame].bit; code=BE first chunk bytes
//   section A     734-788   32 bits, prob byte-off 0x2000+i*4 (idx 0x1000+2i) -> tap2 u32
//   section B     790-969   c16c-1 signed195-like values, prob base idx 0x1040,
//                           cum988[j]+=v, tap2 u32[j]=cum988[j]
//   section C1    978-1079  if flags&0x10000 && !flags&0x8000: flag bit idx 0x162e,
//                           then c168 history bits idx 0x162f+((prevbit<<8)|state) -> tap2 bytes + pvVar14
//   section C2    1081-1186 elif !flags&0x4000: flag bit idx 0x182f,
//                           then c164 history bits idx 0x1830+((prevbit<<8)|state) -> tap2 bytes + pvVar15
//   main entry    1188-1241 memset pb4e0/pb4dc per frame; segment/row skeleton
//   main loop     1191-2554 stage machine (enum Stage, all LAB_/code_r labels):
//                 LAB_1000be0d/be26/bf53 skeleton, LAB_1000c245 tap4 signed
//                 (1246-1506), LAB_1000ca79+cb68 tap5/tap6 loop incl.
//                 d544 inner loop (2496-2782), else branch 1790-1940 incl.
//                 FUN_100171e0 calls (helper translated below), tap7 signed
//                 + tap8 flag 1941-2201, LAB_10016d8e tail (5466-5509),
//                 LAB_10016e4b/e6a/76 row/segment advance (7104-7118).
//   tap4 phase-2+ (2783-7120) via generic group_block/preamble_p2/preamble_flag:
//                 B db47/dece (2783-3437, 4 groups), C eea9/f22d (3438-4096, 4),
//                 D 101fa/10580 (4097-4764, 16, skipped if ctx.c28==0),
//                 E 120a5/1219b (2202-2495+4765-5051, 16, tap8/tap9),
//                 F 13115/1364a (5052-5461+5864-6075, 4, gate bit -> skip F/G),
//                 G 14625/149bc (6148-6796, 4), H 159ed/15d78 (5462-5601+
//                 5602-5863+6808-7091, 16 if c28). Prob byte-consts literal /2.
//                 Fixes to earlier cb68: d544 tap6 u16 stride 1->2 bytes
//                 (short* +1, 2779); inner1 const 0x7ab430->0x7a3430 (0xf46860/2).
// Remaining stages (norm-exit labels) return Err("ad50 stage <label>
// untranslated") at runtime, never silent wrong taps.
//   No-work cases (c16c==0, all segment limits 0, or w18==0) complete Ok.
//   NOTE: LAB_1000be26 re-inits buf4dc/buf4e0/work16 cursors on every row
//   entry (asm 0x1000be26, tail goto at 7110), not only at segment start;
//   buffer contents persist (memset only per frame at 1188-1190).
// Ext dict: no ext pointer/use exists anywhere in FUN_1000ad50 pseudocode
//   (ctx has no such field; pvVar14/15/pbVar16 are memset0 at init). ASSUMPTION:
//   at worker init, `dec.ext` is copied over the prefix of hist14, hist15,
//   work16 and of every tap buffer (both slots). Main-loop check (this port):
//   work16 reads at LAB_10016d8e (5472-5494) are of bytes written earlier in
//   the same frame (first row at s17c==0 skips the read-ahead entirely), and
//   buf4e0 look-ahead reads (1865-1871) read bytes written by previous inner
//   iterations (frame-memset0 on first). The only pre-write reads found are
//   hist14/hist15 prev-byte reads in C1/C2 decode_history. So the hist-prefix
//   part of the assumption remains plausible; work16/tap parts have no main-
//   loop support. ext is never silently discarded. 2783-7120 adds no new
//   ext entry: only work16 read-ahead at LAB_10016d8e (5466-5509). Tap
//   buffers are write-only here (consumers read them).
// Range-norm past end of chunk feeds 0 bytes (C would read adjacent memory).
use super::{Decoder, Error, Result};

const NPROB: usize = 0x2a24930;
const BASE_B: usize = 0x1040; // byte 0x2080

struct RC {
    code: u32,
    range: u32,
    ptr: usize,
    data: Vec<u8>,
    probs: Vec<u16>,
    trace171: bool,
}
impl RC {
    fn new(data: &[u8], probs: Vec<u16>) -> Self {
        let mut code: u32 = 0;
        for i in 0..4 {
            let b = if i < data.len() { data[i] as u32 } else { 0 };
            code = (code << 8) | b;
        }
        // loop 723-732 shifts each consumed byte in MSB-first; if chunk<4 the
        // remaining low bytes stay 0, ptr stops at chunk end. Same result.
        RC { code, range: 0xffff_ffff, ptr: data.len().min(4), data: data.to_vec(), probs, trace171: false }
    }
    #[inline]
    fn norm(&mut self) {
        while self.range < 0x1000000 {
            let b = if self.ptr < self.data.len() { self.data[self.ptr] } else { 0 };
            self.ptr += 1;
            self.code = (self.code << 8) | b as u32;
            self.range <<= 8;
        }
    }
    // prob16 bit at prob index idx. 0 if code<bound else 1 (bound<=code).
    #[inline]
    fn bit(&mut self, idx: usize) -> Result<u32> {
                if self.trace171 { eprintln!("  bit idx={} prob={:#x} ptr={} range={:#x} code={:#x}", idx, self.probs.get(idx).copied().unwrap_or(0), self.ptr, self.range, self.code); }
        if idx >= self.probs.len() {  return Err(Error(format!("ad50 prob idx {idx:#x} out of range"))); }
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
    // signed value as in section B (814-952); same shape as lib Coder::signed195.
    fn signed(&mut self, base: usize, state: &mut u8) -> Result<i32> {
        if self.bit(base)? == 1 { return Ok(0); }
        let sbit = self.bit(base + (*state as usize) + 1)?;
        *state = ((sbit as u8) + (*state) * 2) & 3;
        let mut m: usize = 1;
        for _ in 0..5 { let b = self.bit(base + m + 5)?; m = m * 2 + b as usize; }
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

struct Persist {
    ab: [u8; 8],
    cum: [u32; 8],
    hist14: Vec<u8>, // pvVar14
    hist15: Vec<u8>, // pvVar15
    work16: Vec<u8>, // pbVar16 / pbStack_4d8
    buf4e0: Vec<u8>, // pbStack_4e0
    buf4dc: Vec<u8>, // pbStack_4dc
}

fn ensure(b: &mut Vec<u8>, off: usize, n: usize) {
    if off + n > b.len() { b.resize(off + n, 0); }
}
fn put_bytes_at(dec: &mut Decoder, bd: usize, buf: usize, off: usize, bytes: &[u8]) {
    let b = &mut dec.bufdescs[bd].bufs[buf];
    ensure(b, off, bytes.len());
    b[off..off + bytes.len()].copy_from_slice(bytes);
}
// Decode `nbits` history bits in 8-bit chunks (C1/C2 inner loops 1017-1076 /
// 1123-1181): per output byte, ctxbit = LSB-first bits of previous hist byte,
// prob idx = prob_base + (ctxbit<<8 | state), state=(bit+2*state)&0xff reset
// per section. Writes bytes into hist[out_i..] and tap2 at tap_off+out_i.
fn decode_history(
    rc: &mut RC, hist: &mut Vec<u8>, nbits: u32, prob_base: usize,
    dec: &mut Decoder, tap_bd: usize, tbuf: usize, tap_off: usize,
) -> Result<usize> {
    let mut remaining = nbits;
    let mut out_i: usize = 0;
    let mut state: u32 = 0;
    while remaining != 0 {
        let chunk = remaining.min(8);
        ensure(hist, out_i, 1);
        let prev = hist[out_i] as u32;
        let mut val: u32 = 0;
        for pos in 0..chunk {
            let ctxbit = (prev >> pos) & 1;
            let idx = prob_base + ((ctxbit << 8) | state) as usize;
            let bit = rc.bit(idx)?;
            state = (bit + state * 2) & 0xff;
            val |= bit << pos;
        }
        hist[out_i] = val as u8;
        put_bytes_at(dec, tap_bd, tbuf, tap_off + out_i, &[val as u8]);
        remaining -= chunk;
        out_i += 1;
    }
    Ok(out_i)
}

fn run_sections(
    dec: &mut Decoder, rc: &mut RC, p: &mut Persist,
    taps: &[usize], tbuf: usize, frame_bit: u32,
    w18: u32, c164: u32, c168: u32, c16c: u32, c170: &[u32], c28: u8,
) -> Result<()> {
    let _ = frame_bit; // iStack_180: only consumed by untranslated main loop (1244)
    let tap2 = taps[2];

    // --- section A (748-788): 32 bits -> tap2 u32[0]
    // prob addr = base + prev_bit*2 + i*4 + 0x2000 (pvStack_3e0 carries prev bit,
    // workers.c:749-750,781); prev_bit=0 first iteration.
    let mut flags32: u32 = 0;
    let mut prev_bit: usize = 0;
    for i in 0..32u32 {
        let b = rc.bit(0x1000 + 2 * i as usize + prev_bit)?;
        prev_bit = b as usize;
        flags32 = flags32 * 2 + b;
    }
    put_bytes_at(dec, tap2, tbuf, 0, &flags32.to_le_bytes());
    let mut pu968: usize = 4; // byte offset in tap2: puStack_6fc+1

    // --- section B (790-969): signed cum values -> tap2 u32[j]
    if c16c > 1 {
        for j in 1..c16c {
            let ju = j as usize;
            if ju >= 8 { return Err(Error("ad50 ab8c4/cum988 index >=8 (c16c>8) unsupported".into())); }
            let v = rc.signed(BASE_B, &mut p.ab[ju])?;
            p.cum[ju] = p.cum[ju].wrapping_add(v as u32);
            put_bytes_at(dec, tap2, tbuf, ju * 4, &p.cum[ju].to_le_bytes());
        }
        pu968 = (c16c as usize) * 4;
    }

    // --- sections C1/C2 (970-1187)
    if (flags32 & 0x10000) != 0 {
        if (flags32 & 0x8000) == 0 {
            // C1: flag byte at pu968, history bytes at pu968+1..
            let fb = rc.bit(0x162e)?; // byte 0x2c5c
            put_bytes_at(dec, tap2, tbuf, pu968, &[fb as u8]);
            let flag_pos = pu968;
            pu968 = flag_pos + 1;
            if c168 != 0 {
                let n = decode_history(rc, &mut p.hist14, c168, 0x162f, dec, tap2, tbuf, pu968)?;
                pu968 += n; // puStack_968 = puVar27 + last_i + 1
            }
        }
        if (flags32 & 0x4000) == 0 {
            // C2: flag byte at pu968, history bytes at pu968+1..
            let fb = rc.bit(0x182f)?; // byte 0x305e
            put_bytes_at(dec, tap2, tbuf, pu968, &[fb as u8]);
            if c164 != 0 {
                decode_history(rc, &mut p.hist15, c164, 0x1830, dec, tap2, tbuf, pu968 + 1)?;
            }
        }
    }

    // --- main loop (1188-7120): per-frame memset above, then stage machine.
    for b in p.buf4e0.iter_mut() { *b = 0; }
    for b in p.buf4dc.iter_mut() { *b = 0; }
    if c16c == 0 { return Ok(()); }
    main_loop(rc, p, dec, taps, tbuf, frame_bit, flags32, w18, c16c, &c170, c28)
}

// ---------- FUN_100171e0 helper (notes/helper171e0.c) ----------
// param1=coder (RC), param2=probs base idx argument, param3=ctx, param4=state[3],
// param5, param6. Call-site asm (0x10011716/0x1001173d, __fastcall):
//   ECX=coder struct, EDX=probs ptr, stack param3..param6.
//   call1: EDX=slot0x86c=probs+0x5309060 (idx 0x2984830), param3=s454>>6,
//          param4=&state424, param5=bit164, param6=0.
//   call2: EDX=slot0x870=probs+0x53a9160 (idx 0x29d48b0), param3=s454>>6,
//          param4=&state420, param5=bit164, param6=state424[2] (slot 0x5c4,
//          read after call1 updated it). Ghidra arg lists at workers.c:1932/1934
//   mislabel param5/param6; asm slots above win.
fn func171e0(rc: &mut RC, base: i64, param3: i32, st: &mut [u32; 3], param5: i32, param6: i32) -> Result<i32> {
        let p3 = param3 as i64; let p5 = param5 as i64; let p6 = param6 as i64;
    let s0 = st[0] as i64; let s2o = st[2] as i64;
    let idx1 = base + p5 * 0x10 + p3 * 0x200 + p6 * 0x2000 + s0 + s2o * 0x20;
    let b1 = rc.bit(idx1 as usize)?;
    if b1 == 1 {
        st[0] = (st[0] * 2 + 1) & 0xf;
        st[2] = 0;
        st[1] = (st[1] * 2) & 7;
        rc.trace171 = false;
                return Ok(0);
    }
    st[0] = (st[0] * 2) & 0xf;
    let s1o = st[1];
    let b2 = rc.bit((base + 0x20000 + s1o as i64 + p3 * 8) as usize)?;
    st[1] = (b2 + s1o * 2) & 7;
    // 4-bit tree
    let mut node: u32 = 1;
    for _ in 0..4 {
        let idx = base + 0x20080 + p3 * 0x100 + p5 * 0x1000 + s2o * 0x10 + p6 * 0x2000 + node as i64;
        let b = rc.bit(idx as usize)?;
        node = b + node * 2;
    }
    node &= 0xf;
    st[2] = node;
    let result: i32 = if node == 0 {
        1
    } else {
        let mut acc: u32 = 0;
        for c in 0..node {
            let idx = base + 0x40080 + p3 * 0x10 + p6 * 0x1000 + node as i64 * 0x100 + c as i64;
            let b = rc.bit(idx as usize)?;
            acc = b + acc * 2;
        }
        (1i32 << node) + acc as i32
    };
    rc.trace171 = false;
        Ok(if b2 == 1 { -result } else { result })
}

fn bitlen32(mut v: u32) -> u32 {
    if v == 0 { return 0; }
    let mut n = 0; while v != 0 { n += 1; v >>= 1; } n
}
fn idxof(v: i64) -> usize { ((v as u32) as i32) as i64 as usize }

// ---------- main loop (workers.c:1191-7121) stage machine ----------
// One continuous RC coder: uStack_234/238/230 and spills uStack_66c/670/13c,
// uStack_588/674 etc. are copies of the same coder; all decodes go via RC::bit.
// Norm-loop exit labels (LAB_1000c2e3, LAB_1000c53d, ...) are folded into the
// RC::bit calls that contain them; their stage variants return Err if reached.
#[allow(non_camel_case_types)]
#[derive(Clone, Copy, Debug, PartialEq)]
#[allow(dead_code)]
enum Stage {
    LAB_1000be0d, LAB_1000be26, LAB_1000bf53, LAB_1000c245, LAB_1000c2e3, LAB_1000c3e7,
    LAB_1000c53d, LAB_1000c6b9, LAB_1000ca79, LAB_1000cb68, LAB_1000c016, LAB_1000c0ec,
    LAB_10011614, LAB_1001188a, LAB_10011990, LAB_10011af6, LAB_10011c90, LAB_100120a5,
    LAB_1001219b, LAB_10016e76, code_r0x1000d245, LAB_1000d287, LAB_1000d4a9, LAB_1000d544,
    LAB_1000d89d, LAB_1000db2f, code_r0x1000d8b8, LAB_1000d8f0, LAB_1000da61, LAB_1000db0c,
    code_r0x1000db47, LAB_1000dece, code_r0x1000e5ab, LAB_1000e5ed, LAB_1000e80f, LAB_1000e8aa,
    LAB_1000ee91, code_r0x1000ec1a, LAB_1000ec52, LAB_1000edc3, LAB_1000ee6e, code_r0x1000eea9,
    LAB_1000f22d, code_r0x1000f90a, LAB_1000f94c, LAB_1000fb60, LAB_1000fbfb, LAB_100101e2,
    code_r0x1000ff6b, LAB_1000ffa3, LAB_10010114, LAB_100101bf, code_r0x100101fa, LAB_100104a2,
    LAB_10010580, code_r0x10010c5d, LAB_10010c9f, LAB_10010eb3, LAB_10010f4e, LAB_10011535,
    code_r0x100112be, LAB_100112f6, LAB_10011467, LAB_10011512, code_r0x1001154d, code_r0x10012871,
    LAB_1001289e, LAB_10012a8d, LAB_10012b28, LAB_100130fd, code_r0x10012e9b, LAB_10012ecf,
    LAB_10013032, LAB_100130da, code_r0x10013115, LAB_1001364a, LAB_100159ed, LAB_10016d8e,
    LAB_10015ca1, LAB_10015d78, code_r0x10013d27, LAB_10013d69, LAB_10013f8b, LAB_10014026,
    LAB_1001460d, code_r0x10014396, LAB_100143ce, LAB_1001453f, LAB_100145ea, code_r0x10014625,
    LAB_100149bc, code_r0x10015099, LAB_100150db, LAB_100152fd, LAB_10015395, LAB_1001597c,
    code_r0x10015705, LAB_1001573d, LAB_100158ae, LAB_10015959, code_r0x10015994, code_r0x10016455,
    LAB_10016497, LAB_100166ab, LAB_10016746, LAB_10016d2d, code_r0x10016ab6, LAB_10016aee,
    LAB_10016c5f, LAB_10016d0a, code_r0x10016d45, code_r0x10016e2f, LAB_10016e4b, code_r0x10016e56,
    LAB_10016e6a,
}

#[derive(Default)]
struct M {
    st41c: [u32; 3], st420: [u32; 3], st424: [u32; 3],
    s408: u32, s40c: u32, s410: u32,
    s454: u32, s4fc: u32, s574: u32, s570: u32, s56c: u32, s568: u32, s564: u32,
    s560: u32, s55c: u32, s558: u32, s554: u32, s550: u32, s54c: u32, s548: u32,
    s544: u32, s540: u32, s53c: u32, s538: u32, s534: u32, s520: u32, s530: u32,
    s52c: u32, s528: u32, s524: u32, s178: u32, s450: u32, s17c: u32,
    s304: i32, s300: i32,
    flags18: u32,
    seg: usize, cum20: u32, limit26: u32, s51c: usize,
    off23c: usize, off458: usize, off16: usize,
    t1: usize, t2: usize, t4: usize, t5: usize, t6: usize, t7: usize, t8: usize, t9: usize,
    // cb68 / ca79 locals
    s59c: u32, s5bc: u32, s1bc: u32, s598: u32, s278: u32, s214: u32, s1c0: u32, s218: u32,
    s4f8: u32, f20: u32, s774: u32, s16c_tmp: u32, s710_tmp: u32, d20: u32, b260: i64, b5ac: i64, b210: i64, b5d4: i64, b5d0: i64, t5base: usize,
    // db47-onward blocks (2783-7120)
    c28: u8,
    s590: u32, s58c: u32, s808: u32, s770: u32, s920: u32, s91c: u32, s918: u32,
    t5cur: usize, s594: u32, s924: u32,
}

// clamp(z,1,13) used at every block preamble (e.g. 2784-2791).
fn clamp13(z: u32) -> u32 { let v = z.min(13); if v > 1 { v } else { 1 } }

// Prob byte-constants of one group block (idx = byte_const/2, literal /2 conv.).
struct Pb { c1: i64, c2: i64, ceq: i64, cmid: i64, csign: i64, cun: i64, cex: i64, ci1: i64, ci2: i64, ciun: i64, citr: i64 }
const PB_BC: Pb = Pb { c1: 0x1bf6c60, c2: 0x1c16c60, ceq: 0x1c26c60, cmid: 0x1c27260, csign: 0x1c67260, cun: 0x1ce7260, cex: 0x1cf7260, ci1: 0x1d07260, ci2: 0x1d87260, ciun: 0x2187260, citr: 0x2987260 };
const PB_D: Pb = Pb { c1: 0x75860, c2: 0x95860, ceq: 0xa5860, cmid: 0xa5e60, csign: 0xe5e60, cun: 0x165e60, cex: 0x175e60, ci1: 0x185e60, ci2: 0x205e60, ciun: 0x605e60, citr: 0xe05e60 };
const PB_E: Pb = Pb { c1: 0x3798060, c2: 0x37b8060, ceq: 0x37c8060, cmid: 0x37c8660, csign: 0x3808660, cun: 0x3888660, cex: 0x3898660, ci1: 0x38a8660, ci2: 0x3928660, ciun: 0x3d28660, citr: 0x4528660 };
const PB_FG: Pb = Pb { c1: 0x4558a60, c2: 0x4578a60, ceq: 0x4588a60, cmid: 0x4589060, csign: 0x45c9060, cun: 0x4649060, cex: 0x4659060, ci1: 0x4669060, ci2: 0x46e9060, ciun: 0x4ae9060, citr: 0x52e9060 };
const PB_H: Pb = Pb { c1: 0x29d7660, c2: 0x29f7660, ceq: 0x2a07660, cmid: 0x2a07c60, csign: 0x2a47c60, cun: 0x2ac7c60, cex: 0x2ad7c60, ci1: 0x2ae7c60, ci2: 0x2b67c60, ciun: 0x2f67c60, citr: 0x3767c60 };

// Two-bit preamble (db47 2783-2888, eea9, 14625, FF second preamble 5109-5180):
// bit at p1*0x100+pair+ctx_val*4+stored + cpre1/2, pair=(bit+2*pair)&3,
// bool written at tap_cur; if bit==0 second bool at +1 (flat prob cpre2/2),
// f20 = second bit, else f20 = 2. Returns (f20, cursor after preamble bytes).
fn preamble_p2(rc: &mut RC, dec: &mut Decoder, tapx: usize, tbuf: usize, tap_cur: usize,
               p1: u32, pair: &mut u32, ctx_val: u32, stored: u32, cpre1: i64, cpre2: i64) -> Result<(u32, usize)> {
    let idx = p1 as i64 * 0x100 + *pair as i64 + ctx_val as i64 * 4 + stored as i64;
    let b1 = rc.bit(idxof(idx + cpre1 / 2))?;
    *pair = (b1 + *pair * 2) & 3;
    put_bytes_at(dec, tapx, tbuf, tap_cur, &[b1 as u8]);
    if b1 == 0 {
        let b2 = rc.bit(idxof(cpre2 / 2))?;
        put_bytes_at(dec, tapx, tbuf, tap_cur + 1, &[b2 as u8]);
        Ok((b2, tap_cur + 2))
    } else {
        Ok((2, tap_cur + 1))
    }
}

// Flag preamble (D 101fa, H 159ed; same shape as c245 tail): if flags18 and
// bit(hash_a*0x10+hist4 + cff1/2)==1 then f20=2, no tap write; else bit at
// cff2/2 written at tap_cur (cursor+1), f20=bit. hist4=(f20+4*hist4)&0xf.
fn preamble_flag(rc: &mut RC, dec: &mut Decoder, tapx: usize, tbuf: usize, tap_cur: usize,
                 hash_a: u32, hist4: &mut u32, flags18: u32, cff1: i64, cff2: i64) -> Result<(u32, usize)> {
    let i804 = hash_a as i64 * 0x10 + *hist4 as i64;
    let f20: u32;
    let mut cur = tap_cur;
    if flags18 != 0 {
        let b = rc.bit(idxof(i804 + cff1 / 2))?;
        if b == 1 {
            f20 = 2;
            *hist4 = (f20 + *hist4 * 4) & 0xf;
            return Ok((f20, cur));
        }
    }
    let b2 = rc.bit(idxof(i804 + cff2 / 2))?;
    put_bytes_at(dec, tapx, tbuf, tap_cur, &[b2 as u8]);
    cur += 1;
    f20 = b2;
    *hist4 = (f20 + *hist4 * 4) & 0xf;
    Ok((f20, cur))
}

// One group block (dece/f22d/10580/1219b/1364a/149bc/15d78 bodies): ngroups
// iterations of [count+tapY group, signed tapx u16, tapY u16s]. Returns the
// zero-bit count (feeds next preamble clamp). tapy cursor is m.t9 if use9
// else m.t6 (read at entry, written back at exit).
#[allow(clippy::too_many_arguments)]
fn group_block(rc: &mut RC, dec: &mut Decoder, m: &mut M, tbuf: usize, pb: &Pb,
               hash_a: u32, ctx59c: u32, bitlen: u32, ctx_val: u32, f20: u32,
               ngroups: u32, tapx_bd: usize, tapx_base: usize, tapy_bd: usize, use9: bool) -> Result<u32> {
    let mut tyc = if use9 { m.t9 } else { m.t6 };
    let pv1 = (hash_a as i64) * 0x200 + ctx59c as i64 + bitlen as i64 * 0x2000 + f20 as i64 * 0x80 + pb.c1 / 2;
    let pv2 = ((hash_a as i64) * 0x20 + bitlen as i64 * 0x200 + f20 as i64 * 8) * 8 + pb.c2 / 2;
    let mut typ: u32 = 0;
    let mut zero: u32 = 0;
    let mut hist: u32 = 0;
    let mut nctx: u32 = 6;
    let mut mid: u32 = 1;
    for g in 0..ngroups {
        let ba = rc.bit(idxof(pv1 + typ as i64))?;
        let count: u32;
        if ba == 0 {
            zero += 1;
            let mut node: u32 = 1;
            for _ in 0..3 {
                let b = rc.bit(idxof(pv2 + node as i64 + typ as i64 * 8))?;
                node = b + node * 2;
            }
            typ = node & 7;
            if typ == 0 {
                count = 1;
            } else {
                let base_eq = typ as i64 * 0x20 + f20 as i64 * 0x100 + pb.ceq / 2;
                let mut node2: u32 = 1;
                for _ in 0..typ {
                    let b = rc.bit(idxof(base_eq + node2 as i64))?;
                    node2 = b + node2 * 2;
                }
                count = (1u32 << typ) + (node2 & ((1u32 << typ) - 1));
            }
        } else {
            typ = 6; count = 0;
        }
        put_bytes_at(dec, tapy_bd, tbuf, tyc, &[count as u8]); tyc += 1;
        let idx_mid = nctx as i64 * 0x800 + mid as i64 + typ as i64 * 0x4000 + pb.cmid / 2;
        let bb = rc.bit(idxof(idx_mid))?;
        let d20v: u32;
        if bb == 0 {
            mid *= 2;
            if mid > 0x7ff { mid = (mid & 0x3ff) + 0x400; }
            let idx21 = g as i64 * 0x800 + nctx as i64 * 0x100 + hist as i64 + typ as i64 * 0x8000 + pb.csign / 2;
            let bc = rc.bit(idxof(idx21))?;
            hist = bc + hist * 2;
            let pun = (nctx as i64 * 0x40 + ctx_val as i64 + typ as i64 * 0x200) * 8 + pb.cun / 2;
            let bd = rc.bit(idxof(pun))?;
            let u25: u32;
            if bd == 1 {
                u25 = 0;
            } else {
                let mut k: i64 = 1;
                loop {
                    let b = rc.bit(idxof(pun + k))?;
                    if b == 1 { break; }
                    k += 1;
                    if k > 1_000_000 { return Err(Error("ad50 unary loop too long".into())); }
                }
                u25 = k as u32;
            }
            let s4f4: u32;
            if u25 == 0 { nctx = 0; s4f4 = 1; } else {
                let base_ex = ctx_val as i64 * 8 + u25 as i64 * 0x200 + typ as i64 * 0x1000 + pb.cex / 2;
                let mut acc: u32 = 0;
                for j in 0..u25 {
                    let b = rc.bit(idxof(base_ex + j as i64))?;
                    acc = b + acc * 2;
                }
                s4f4 = (1u32 << u25) + acc;
                nctx = u25;
            }
            let val16: u16 = if bc != 0 { (s4f4 as u16).wrapping_neg() } else { s4f4 as u16 };
            put_bytes_at(dec, tapx_bd, tbuf, tapx_base + g as usize * 2, &val16.to_le_bytes());
            d20v = bc;
        } else {
            mid = mid * 2 + 1;
            if mid > 0x7ff { mid = (mid & 0x3ff) + 0x400; }
            hist *= 2;
            put_bytes_at(dec, tapx_bd, tbuf, tapx_base + g as usize * 2, &0u16.to_le_bytes());
            d20v = 2; nctx = 7;
        }
        hist &= 0xff;
        if count != 0 {
            let pv84 = count as i64 * 0x10 + f20 as i64 * 0x10000 + pb.ci1 / 2;
            let pv108 = typ as i64 * 0x400 + d20v as i64 * 0x80000 + pb.ci2 / 2;
            let pv264 = ctx_val as i64 * 0x2000;
            let i250 = typ as i64 * 0x100;
            let mut ic: u32 = 4;
            let mut ihist: u32 = 0;
            let mut iun: u32 = 0;
            let mut iz: u32 = 0;
            loop {
                let ba2 = rc.bit(idxof(pv84 + iz as i64 * 0x400 + ic as i64))?;
                if ba2 == 1 {
                    ihist *= 2;
                    if ic < 5 { ic = 5; } else if ic < 0xf { ic += 1; }
                    iun = 7;
                    put_bytes_at(dec, tapy_bd, tbuf, tyc, &0u16.to_le_bytes());
                } else {
                    if ic < 5 { ic = if ic != 0 { ic - 1 } else { 0 }; } else { ic = 4; }
                    let bb2 = rc.bit(idxof(pv108 + iz as i64 * 0x2000 + ihist as i64))?;
                    ihist = bb2 + ihist * 2;
                    let puni = pv264 + typ as i64 * 0x10 + (iun as i64 * 0x8000 + iz as i64 * 8) * 0x10 + pb.ciun / 2;
                    let bc2 = rc.bit(idxof(puni))?;
                    let val: u16;
                    if bc2 == 0 {
                        let mut k: i64 = 1;
                        loop {
                            let b = rc.bit(idxof(puni + k))?;
                            if b == 1 { break; }
                            k += 1;
                            if k > 1_000_000 { return Err(Error("ad50 unary loop too long".into())); }
                        }
                        let u24 = k as u32;
                        if u24 < 5 { iun = u24; val = (iun as u16).wrapping_add(1); }
                        else {
                            if u24 < 7 { iun = u24; } else { iun = 6; }
                            let base_d4 = u24 as i64 * 0x800 + i250 + pb.citr / 2;
                            let mut node: u32 = 1;
                            for _ in 0..u24.wrapping_sub(4) {
                                let b = rc.bit(idxof(base_d4 + node as i64))?;
                                node = b + node * 2;
                            }
                            let sh = ((u24 as u8).wrapping_add(0x1c)) & 0x1f;
                            let s6 = (1u32 << sh) as u16;
                            val = s6.wrapping_add(4).wrapping_add((node as u16) & s6.wrapping_sub(1));
                        }
                    } else {
                        iun = 0; val = 1;
                    }
                    let outv: u16 = if bb2 != 0 { val.wrapping_neg() } else { val };
                    put_bytes_at(dec, tapy_bd, tbuf, tyc, &outv.to_le_bytes());
                }
                tyc += 2;
                ihist &= 0x3ff;
                iz += 1;
                if iz >= count { break; }
            }
        }
    }
    if use9 { m.t9 = tyc; } else { m.t6 = tyc; }
    Ok(zero)
}

fn main_loop(
    rc: &mut RC, p: &mut Persist, dec: &mut Decoder,
    taps: &[usize], tbuf: usize, frame_bit: u32, flags32: u32,
    w18: u32, c16c: u32, c170: &[u32], c28: u8,
) -> Result<()> {
    let mut m = M::default();
    m.c28 = c28;
    m.flags18 = flags32 & 0x40000; // uStack_3e8 & 0x40000 at 1193
    let (tap1, tap2b, tap4, tap5, tap6, tap7, tap8, tap9) = (taps[0], taps[1], taps[3], taps[4], taps[5], taps[6], taps[7], taps[8]);
    let mut stage = Stage::LAB_1000be0d;
    m.cum20 = 0; m.seg = 0;
    let mut guard: u64 = 0;
    let _prev_stage: Option<Stage> = None;
    loop {
        guard += 1;
        if guard > 20_000_000 { return Err(Error("ad50 main loop guard exceeded".into())); }
                match stage {
            Stage::LAB_1000be0d => {
                // 1197-1201
                m.limit26 = c170.get(m.seg).copied().unwrap_or(0);
                if m.cum20 < m.limit26 {
                    m.s51c = m.seg;
                    stage = Stage::LAB_1000be26;
                } else {
                    stage = Stage::LAB_10016e6a;
                }
            }
            Stage::LAB_10016e6a => {
                // 7115-7118
                m.seg = m.seg.wrapping_add(1);
                if c16c as usize <= m.seg { stage = Stage::LAB_10016e76; }
                else { stage = Stage::LAB_1000be0d; }
            }
            Stage::LAB_10016e76 => { return Ok(()); }
            Stage::LAB_1000be26 => {
                // 1203-1241 per-c170-row init (also re-entered per row from LAB_10016e4b)
                m.st41c = [0; 3]; m.st420 = [0; 3]; m.st424 = [0; 3];
                m.s408 = 0; m.s40c = 0; m.s410 = 0;
                if w18 != 0 {
                    m.s454 = 0; m.s4fc = 0; m.s574 = 0; m.s570 = 0; m.s56c = 0; m.s568 = 0;
                    m.s564 = 0; m.s560 = 0; m.s55c = 0; m.s558 = 0; m.s554 = 0; m.s550 = 0;
                    m.s54c = 0; m.s548 = 0; m.s544 = 0; m.s540 = 0; m.s53c = 0; m.s538 = 0;
                    m.s534 = 0; m.s520 = 0; m.s530 = 0; m.s52c = 0; m.s528 = 0; m.s524 = 4;
                    m.s304 = 0x10; m.s300 = 0x10; m.s178 = 0; m.s450 = 0;
                    m.off23c = 0; m.off458 = 0; m.off16 = 0; // pb23c=buf4dc, pb458=buf4e0, pbVar16=work16 bases
                    m.s17c = m.cum20;
                    stage = Stage::LAB_1000bf53;
                } else {
                    stage = Stage::LAB_10016e4b; // asm 0x1000be69: w18==0 skips row body
                }
            }
            Stage::LAB_1000bf53 => {
                                // 1242-1244
                if frame_bit != 0 {
                    ensure(&mut p.buf4dc, m.off23c, 1); p.buf4dc[m.off23c] = 1;
                    stage = Stage::LAB_1000c245;
                } else {
                    stage = Stage::LAB_1000c016; // else entry at 1790 folded into this label's arm
                }
            }
            Stage::LAB_1000c245 => {
                // 1246-1428 tap4 signed decode (s304), then flag decode 1440-1506.
                // Labels c2e3/c3e7/c53d/c6b9 are norm exits folded into RC::bit.
                m.off23c += 1;
                m.s408 = 0xf; m.st41c[0] = 0xf; m.st424[2] = 0xf; m.st420[2] = 0xf; // asm slots ad50+0x5c4/0x5d8 alias st424[2]/st420[2]
                m.s59c = (m.s454 >> 3) & 0xffff_fff8;
                let s57c = m.s304.wrapping_mul(0x80) as i64 + m.s570 as i64 + m.s59c as i64;
                let b0 = rc.bit(idxof(s57c + 0x1a30))?; // +0x3460 bytes
                let mut iv21: i32;
                if b0 == 0 {
                    m.s570 = m.s570.wrapping_mul(2);
                    let idx6a8 = m.s304.wrapping_mul(0x20) as i64 + m.s574 as i64;
                    let b1 = rc.bit(idxof(idx6a8 + 0x3a30))?; // +0x7460
                    m.s574 = b1 + m.s574 * 2;
                    let s4fc_in = m.s4fc;
                    m.s4fc = 1;
                    let pv4e8 = (s4fc_in as i64 + (m.s304 as i64) * 8 + ((m.s574 & 3) as i64) * 0x200) * 8 + 0x4230;
                    for _ in 0..3 {
                        let b = rc.bit(idxof(pv4e8 + m.s4fc as i64))?;
                        m.s4fc = b + m.s4fc * 2;
                    }
                    m.s4fc &= 7;
                    if m.s4fc == 0 { iv21 = 1; } else {
                        let base7cc = (m.s4fc as i64) * 0x80 + (b1 as i64) * 0x40 + (m.s304 as i64) * 0x400;
                        let mut node: u32 = 1;
                        for _ in 0..m.s4fc {
                            let b = rc.bit(idxof(base7cc + node as i64 + 0x6230))?;
                            node = b + node * 2;
                        }
                        let n = m.s4fc;
                        iv21 = (1i32 << n) + (node & ((1u32 << n) - 1)) as i32;
                    }
                    if b1 != 0 { iv21 = -iv21; }
                } else {
                    m.s570 = m.s570 * 2 + 1; m.s574 = m.s574 * 2; m.s4fc = 0; iv21 = 0;
                }
                m.s570 &= 7; m.s574 &= 0x1f;
                m.s304 = m.s304.wrapping_add(iv21);
                                                m.s4f8 = 8; if (m.s304 as u32) > 7 { m.s4f8 = m.s304 as u32; }
                put_bytes_at(dec, tap4, tbuf, m.t4, &[(m.s304 as u8)]); m.t4 += 1;
                m.s5bc = bitlen32(m.s4f8);
                let s580 = (m.s560 as i64) * 0x10 + m.s55c as i64;
                let f20: u32;
                if m.flags18 != 0 {
                    let b = rc.bit(idxof(s580 + 0x70b030))?; // +0xe16060
                    if b == 1 { f20 = 2; m.f20 = f20; stage = Stage::LAB_1000ca79; continue; }
                }
                let b2 = rc.bit(idxof(s580 + 0x70af30))?; // +0xe15e60
                put_bytes_at(dec, tap5, tbuf, m.t5, &[b2 as u8]); m.t5 += 1;
                f20 = b2; m.f20 = f20;
                stage = Stage::LAB_1000ca79;
            }
            Stage::LAB_1000ca79 => {
                // 1507-1523
                m.s1bc = 0; m.s598 = 0; m.s278 = 0;
                m.s55c = (m.f20 + m.s55c * 4) & 0xf;
                m.s214 = 0;
                m.b5ac = ((m.s560 as i64) * 0x20 + (m.s5bc as i64) * 0x200 + (m.f20 as i64) * 8) * 8;
                m.b210 = (m.s560 as i64) * 0x200 + m.s59c as i64 + (m.s5bc as i64) * 0x2000 + (m.f20 as i64) * 0x80;
                m.b5d4 = ((m.s4f8.wrapping_mul(0x10)) as i32 as i64) / 2;
                m.b5d0 = (m.f20 as i64) * 0x100;
                m.b260 = (m.f20 as i64) * 0x10000;
                m.t5base = m.t5;
                m.t5cur = m.t5base;
                m.s1c0 = 6; m.s218 = 1;
                stage = Stage::LAB_1000cb68;
            }
            Stage::LAB_1000cb68 => {
                // 1524-1775 first segment + 2496-2554 d245/d287/d4a9, looped while a8==0.
                // a8!=0 path enters LAB_1000d544 inner loop: untranslated Err below.
                loop {
                    let ba = rc.bit(idxof(m.b210 + m.s1bc as i64 + 0x71b130))?; // +0xe36260 via pvStack_210
                                        let a8: u32;
                    if ba == 0 {
                        m.s598 = m.s598.wrapping_add(1);
                        let mut node: u32 = 1;
                        for _ in 0..3 {
                            let b = rc.bit(idxof(m.b5ac + node as i64 + (m.s1bc as i64) * 8 + 0x72b130))?;
                            node = b + node * 2;
                        }
                        m.s1bc = node & 7;
                        if m.s1bc == 0 { a8 = 1; } else {
                            let base494 = m.b5d0 + (m.s1bc as i64) * 0x20;
                            let mut node2: u32 = 1;
                            for _ in 0..m.s1bc {
                                let b = rc.bit(idxof(base494 + node2 as i64 + 0x733130))?;
                                node2 = b + node2 * 2;
                            }
                            let n = m.s1bc;
                            a8 = (1u32 << n) + (node2 & ((1u32 << n) - 1));
                        }
                    } else {
                        m.s1bc = 6; a8 = 0;
                    }
                    put_bytes_at(dec, tap6, tbuf, m.t6, &[a8 as u8]); m.t6 += 1;
                    let s1f0 = (m.s1c0 as i64) * 0x800 + m.s218 as i64 + (m.s1bc as i64) * 0x4000;
                    let bb = rc.bit(idxof(s1f0 + 7_550_000))?; // +15100000 bytes
                                        if bb == 0 {
                        m.s218 *= 2;
                        if m.s218 > 0x7ff { m.s218 = (m.s218 & 0x3ff) + 0x400; }
                        let idx21 = (m.s214 as i64) * 0x800 + (m.s1c0 as i64) * 0x100 + m.s278 as i64 + (m.s1bc as i64) * 0x8000;
                        let bc = rc.bit(idxof(idx21 + 0x753430))?; // +0xea6860
                        m.d20 = bc;
                        m.s278 = bc + m.s278 * 2;
                        let pu1a8 = ((((m.s1c0.wrapping_mul(0x40)).wrapping_add(m.s4f8).wrapping_add((m.s1bc as u32).wrapping_mul(0x200))).wrapping_mul(0x10).wrapping_add(0xf26860)) as i32 as i64) / 2;
                        let bd = rc.bit(idxof(pu1a8))?;
                        let u25: u32;
                        if bd == 1 { u25 = 0; } else {
                            let mut k: i64 = 1;
                            loop {
                                let b = rc.bit(idxof(pu1a8 + k))?;
                                if b == 1 { break; }
                                k += 1;
                                if k > 1_000_000 { return Err(Error("ad50 unary loop too long".into())); }
                            }
                            u25 = k as u32;
                        }
                        let s4f4: u32;
                        if u25 == 0 { m.s1c0 = 0; s4f4 = 1; } else {
                            let base2e4 = ((m.b5d4 + (u25 as i64) * 0x200 + (m.s1bc as i64) * 0x1000 + 0x79b430) as i32) as i64;
                            let mut acc: u32 = 0;
                            for j in 0..u25 {
                                let b = rc.bit(idxof(base2e4 + j as i64))?;
                                acc = b + acc * 2;
                            }
                            s4f4 = (1u32 << u25) + acc;
                            m.s1c0 = u25;
                        }
                        let val16: u16 = if bc != 0 { (s4f4 as u16).wrapping_neg() } else { s4f4 as u16 };
                                                let off = m.t5base + (m.s214 as usize) * 2;
                        put_bytes_at(dec, tap5, tbuf, off, &val16.to_le_bytes());
                    } else {
                        m.s218 = m.s218 * 2 + 1;
                        if m.s218 > 0x7ff { m.s218 = (m.s218 & 0x3ff) + 0x400; }
                        m.s278 = m.s278 * 2;
                        let off = m.t5base + (m.s214 as usize) * 2;
                        put_bytes_at(dec, tap5, tbuf, off, &0u16.to_le_bytes());
                        m.f20 = 2; m.d20 = 2; m.s1c0 = 7;
                    }
                    m.s278 &= 0xff; // LAB_1000d4a9
                    if a8 != 0 {
                        // LAB_1000d544 loop (2566-2782): a8 iterations writing tap6 u16s (cursor +1 byte each)
                        let pv94 = m.b260 + (a8 as i64) * 0x10;
                        let mut s9c: u32 = 4; let mut s120: u32 = 0; let mut s98: u32 = 0;
                        let pv11c = (m.s1bc as i64) * 0x400 + (m.d20 as i64) * 0x80000;
                        let pv118 = (((m.s4f8.wrapping_mul(0x4000)).wrapping_add((m.s1bc as u32).wrapping_mul(0x20))) as i32 as i64) / 2;
                        let i254 = (m.s1bc as i64) * 0x200;
                        let mut s124: u32 = 0;
                        loop {
                            let s90 = (s98 as i64) * 0x400 + s9c as i64;
                            let ba2 = rc.bit(idxof(pv94 + s90 + 0x7a3430))?; // +0xf46860 bytes /2 (was 0x7ab430)
                            if ba2 == 1 {
                                s120 = s120.wrapping_mul(2);
                                if s9c < 5 { s9c = 5; } else if s9c < 0xf { s9c += 1; }
                                s124 = 7;
                                put_bytes_at(dec, tap6, tbuf, m.t6, &0u16.to_le_bytes());
                            } else {
                                if s9c < 5 { s9c = s9c.wrapping_sub(if s9c != 0 { 1 } else { 0 }); } else { s9c = 4; }
                                let idx21 = (s98 as i64) * 0x2000 + s120 as i64;
                                let bb2 = rc.bit(idxof(pv11c + idx21 + 0x7e3430))?; // +0xfc6860
                                s120 = bb2 + s120 * 2;
                                let pu34 = pv118 + ((s124 as i64) * 0x8000 + (s98 as i64) * 8) * 0x10 + 0x9e3430;
                                let bc2 = rc.bit(idxof(pu34))?;
                                let val: u16;
                                if bc2 == 0 {
                                    let mut k: i64 = 1;
                                    loop {
                                        let b = rc.bit(idxof(pu34 + k))?;
                                        if b == 1 { break; }
                                        k += 1;
                                        if k > 1_000_000 { return Err(Error("ad50 unary loop too long".into())); }
                                    }
                                    let u24 = k as u32;
                                    if u24 < 5 { s124 = u24; val = (s124 as u16).wrapping_add(1); }
                                    else {
                                        if u24 < 7 { s124 = u24; } else { s124 = 6; }
                                        let base_d4 = (u24 as i64) * 0x800 + i254 / 2 + 0xde3430;
                                        let mut node: u32 = 1;
                                        for _ in 0..u24.wrapping_sub(4) {
                                            let b = rc.bit(idxof(base_d4 + node as i64))?;
                                            node = b + node * 2;
                                        }
                                        let sh = ((u24 as u8).wrapping_add(0x1c)) & 0x1f;
                                        let s6 = (1u32 << sh) as u16;
                                        val = s6.wrapping_add(4).wrapping_add((node as u16) & s6.wrapping_sub(1));
                                    }
                                } else {
                                    s124 = 0; val = 1;
                                }
                                let outv: u16 = if bb2 != 0 { val.wrapping_neg() } else { val };
                                put_bytes_at(dec, tap6, tbuf, m.t6, &outv.to_le_bytes());
                            }
                            m.t6 += 2; // psStack_128 is short*: +1 slot = +2 bytes (2779)
                            s120 &= 0x3ff;
                            s98 += 1;
                            if a8 <= s98 { break; }
                        }
                    }
                    m.s214 += 1;
                    if m.s214 > 0xf {
                        // LAB_1000db2f -> code_r0x1000db47; tap5 cursor = t5base+32 (2556)
                        m.t5cur = m.t5base + 32;
                        stage = Stage::code_r0x1000db47;
                        break;
                    }
                }
            }
            Stage::code_r0x1000db47 => {
                // 2783-3437 block B: 4 groups (s208), tap5/tap6, PB_BC.
                m.s560 = clamp13(m.s598);
                m.s594 = m.s560 * 0x1000;
                let bitlen = bitlen32(m.s4f8);
                let (f20b, gbase) = preamble_p2(rc, dec, tap5, tbuf, m.t5cur, m.s550, &mut m.s54c, m.s4f8, m.s594, 0x1bd6c60, 0x1bd6860)?;
                let (ha, c59, cv) = (m.s550, m.s59c, m.s4f8);
                let zero = group_block(rc, dec, &mut m, tbuf, &PB_BC, ha, c59, bitlen, cv, f20b, 4, tap5, gbase, tap6, false)?;
                m.s590 = zero;
                m.t5cur = gbase + 8;
                stage = Stage::code_r0x1000eea9;
            }
            Stage::code_r0x1000eea9 => {
                // 3438-4096 block C: 4 groups (s1fc), tap5/tap6, PB_BC.
                m.s550 = clamp13(m.s590);
                let bitlen = bitlen32(m.s4f8);
                let (f20c, gbase) = preamble_p2(rc, dec, tap5, tbuf, m.t5cur, m.s548, &mut m.s544, m.s4f8, m.s594, 0x1bd6c60, 0x1bd6860)?;
                let (ha, c59, cv) = (m.s548, m.s59c, m.s4f8);
                let zero = group_block(rc, dec, &mut m, tbuf, &PB_BC, ha, c59, bitlen, cv, f20c, 4, tap5, gbase, tap6, false)?;
                m.s58c = zero;
                m.t5cur = gbase + 8;
                stage = Stage::code_r0x100101fa;
            }
            Stage::code_r0x100101fa => {
                // 4097-4764 block D: 16 groups (s50c) if c28, else tail.
                m.s548 = clamp13(m.s58c);
                if m.c28 == 0 {
                    stage = Stage::LAB_10016d8e;
                } else {
                    let bitlen = bitlen32(m.s4f8);
                    let (f20d, gbase) = preamble_flag(rc, dec, tap5, tbuf, m.t5cur, m.s558, &mut m.s554, m.flags18, 0x55660, 0x55460)?;
                    let (ha, c59, cv) = (m.s558, m.s59c, m.s4f8);
                    let zero = group_block(rc, dec, &mut m, tbuf, &PB_D, ha, c59, bitlen, cv, f20d, 16, tap5, gbase, tap6, false)?;
                    m.s808 = zero;
                    m.s558 = clamp13(zero);
                    m.t5cur = gbase + 32;
                    stage = Stage::LAB_10016d8e;
                }
            }
            Stage::LAB_1000c016 => {
                // else entry 1790-1940 (labels c016/c0ec/11614 are norm exits folded in)
                let pu430 = (m.s454 as i64) * 4; // pvStack_21c + s454*8 bytes
                                let bit0 = rc.bit(idxof(pu430))?;
                let s444 = bit0;
                let bit1 = rc.bit(idxof(pu430 + s444 as i64 + 2))?;
                let s44c = bit1 + s444 * 2;
                                put_bytes_at(dec, tap1, tbuf, m.t1, &[s44c as u8]); m.t1 += 1;
                ensure(&mut p.buf4e0, m.off458 + 3, 1);
                let bold = p.buf4e0[m.off458] as u32;
                let b1 = p.buf4e0[m.off458 + 1] as u32;
                let b2 = p.buf4e0[m.off458 + 2] as u32;
                p.buf4e0[m.off458] = s44c as u8;
                m.off458 += 1;
                m.s454 = b2 * 0x10 + b1 * 4 + (m.s454 & 3) * 0x100 + bold * 0x40 + s44c;
                if (s44c & 2) == 0 {
                    m.st41c[0] = 0xf; m.s408 = 0xf; m.st424[2] = 0xf; m.st420[2] = 0xf; // slot alias, see c245
                    // NOTE: pseudocode 1876 writes *pbStack_23c=1 without advancing here;
                    // advance happens in LAB_1000c245 (s44c==0) or at 1879 (s44c==1).
                    ensure(&mut p.buf4dc, m.off23c, 1); p.buf4dc[m.off23c] = 1;
                    if s44c == 0 { stage = Stage::LAB_1000c245; }
                    else { m.off23c += 1; stage = Stage::LAB_10016d8e; } // asm 0x1000c240 jmp 16d8e (Ghidra 16e4b wrong)
                } else {
                    let s434 = (m.s450 as i64) * 0x400 + m.s454 as i64 + (p.buf4dc.get(m.off23c).copied().unwrap_or(0) as i64) * 0x4000;
                    let bit164 = rc.bit(idxof(s434 + 0x29f830))?; // +0x52f9060
                    put_bytes_at(dec, tap2b, tbuf, m.t2, &[bit164 as u8]);
                    let t2u16 = m.t2 + 1;
                    m.s16c_tmp = if bit164 != 0 { 1 } else { 4 };
                    let s16c = m.s16c_tmp;
                    m.s450 = (bit164 + m.s450 * 2) & 0xf;
                    ensure(&mut p.buf4dc, m.off23c, 1); p.buf4dc[m.off23c] = bit164 as u8;
                    m.off23c += 1;
                    let param3h = (m.s454 >> 6) as i32;
                    for it in 0..s16c as usize {
                        let r1 = func171e0(rc, 0x2984830, param3h, &mut m.st424, bit164 as i32, 0)?;
                        put_bytes_at(dec, tap2b, tbuf, t2u16 + it * 2, &(r1 as u16).to_le_bytes());
                        let p6 = m.st424[2] as i32;
                        let r2 = func171e0(rc, 0x29d48b0, param3h, &mut m.st420, bit164 as i32, p6)?;
                        put_bytes_at(dec, tap2b, tbuf, t2u16 + (s16c as usize) * 2 + it * 2, &(r2 as u16).to_le_bytes());
                    }
                    m.t2 = t2u16 + (s16c as usize) * 4;
                    if s44c == 3 {
                        // tap7 signed decode 1941-2134 + tap8 flag 2136-2201, then Err at LAB_100120a5.
                        m.s774 = (m.s454 >> 3) & 0xffff_fff8;
                        let s75c = (m.s300 as i64) * 0x80 + m.s564 as i64 + m.s774 as i64;
                        let tb0 = rc.bit(idxof(s75c + 0x16230))?; // +0x2c460
                        let mut iv21: i32;
                        if tb0 == 0 {
                            m.s564 = m.s564.wrapping_mul(2);
                            let idx888 = (m.s300 as i64) * 0x20 + m.s568 as i64;
                            let tb1 = rc.bit(idxof(idx888 + 0x18230))?; // +0x30460
                            m.s568 = tb1 + m.s568 * 2;
                            let pv70c = ((m.s56c as i64) + (m.s300 as i64) * 8 + ((m.s568 & 3) as i64) * 0x200) * 8 + 0x18a30;
                            m.s56c = 1;
                            for _ in 0..3 {
                                let b = rc.bit(idxof(pv70c + m.s56c as i64))?;
                                m.s56c = b + m.s56c * 2;
                            }
                            m.s56c &= 7;
                            if m.s56c == 0 { iv21 = 1; } else {
                                let base8f8 = (m.s56c as i64) * 0x80 + (tb1 as i64) * 0x40 + (m.s300 as i64) * 0x400;
                                let mut node: u32 = 1;
                                for _ in 0..m.s56c {
                                    let b = rc.bit(idxof(base8f8 + node as i64 + 0x1aa30))?;
                                    node = b + node * 2;
                                }
                                iv21 = (1i32 << m.s56c) + (node & ((1u32 << m.s56c) - 1)) as i32;
                            }
                            if tb1 != 0 { iv21 = -iv21; }
                        } else {
                            m.s568 = m.s568.wrapping_mul(2); m.s564 = m.s564 * 2 + 1; m.s56c = 0; iv21 = 0;
                        }
                        m.s564 &= 7; m.s568 &= 0x1f;
                        m.s300 = m.s300.wrapping_add(iv21);
                        let s710 = if (m.s300 as u32) > 7 { m.s300 as u32 } else { 8 };
                        m.s710_tmp = s710;
                        put_bytes_at(dec, tap7, tbuf, m.t7, &[(m.s300 as u8)]); m.t7 += 1;
                        let _s7b0 = bitlen32(s710);
                        let s768 = (m.s540 as i64) * 0x10 + m.s53c as i64;
                        if m.flags18 != 0 {
                            let b = rc.bit(idxof(s768 + 0x1bbbf30))?; // +0x3777e60
                            if b == 1 { m.f20 = 2; stage = Stage::LAB_100120a5; continue; }
                        }
                        let b2 = rc.bit(idxof(s768 + 0x1bbbe30))?; // +0x3777c60
                        put_bytes_at(dec, tap8, tbuf, m.t8, &[b2 as u8]); m.t8 += 1;
                        m.f20 = b2;
                        stage = Stage::LAB_100120a5;
                    } else {
                        stage = Stage::LAB_10016d8e; // 2486 (s44c==2)
                    }
                }
            }
            Stage::LAB_10016d8e => {
                // Single tap5 cursor (iStack_220 in pseudocode): B/C/D advanced
                // t5cur; c245 of next iteration writes at t5. Sync here.
                m.t5 = m.t5cur;
                // 5466-5509 inner-iteration tail (work16 s304/s300 clamp vs history at +2)
                ensure(&mut p.work16, m.off16 + 4, 1);
                if m.s17c == 0 {
                    p.work16[m.off16] = m.s304 as u8;
                    p.work16[m.off16 + 1] = m.s300 as u8;
                } else {
                    let v2 = p.work16[m.off16 + 2] as i32;
                    let v0 = p.work16[m.off16] as i32;
                    let mut lo = v0.min(v2);
                    p.work16[m.off16] = m.s304 as u8;
                    if m.s304 < lo { m.s304 = lo; }
                    let v3 = p.work16[m.off16 + 3] as i32;
                    let mut hi = v0.max(v2);
                    let v1 = p.work16[m.off16 + 1] as i32;
                    if hi <= m.s304 { m.s304 = hi; }
                    let mut lo2 = v3; if v1 < v3 { lo2 = v1; }
                    p.work16[m.off16 + 1] = m.s300 as u8;
                    if m.s300 < lo2 { m.s300 = lo2; }
                    let mut hi2 = v1.max(v3);
                    if hi2 <= m.s300 { m.s300 = hi2; }
                    let _ = (&mut lo, &mut hi, &mut lo2, &mut hi2);
                }
                m.off16 += 2;
                m.s178 = m.s178.wrapping_add(0x20);
                if w18 <= m.s178 { stage = Stage::code_r0x10016e2f; }
                else { stage = Stage::LAB_1000bf53; }
            }
            Stage::LAB_100120a5 => {
                // 2202-2495 + 4765-5051 block E: 16 groups (s3f8), tap8/tap9, PB_E.
                m.s53c = (m.f20 + m.s53c * 4) & 0xf;
                let bitlen = bitlen32(m.s710_tmp);
                let (ha, c59, cv, f20e, gb) = (m.s540, m.s774, m.s710_tmp, m.f20, m.t8);
                let zero = group_block(rc, dec, &mut m, tbuf, &PB_E, ha, c59, bitlen, cv, f20e, 16, tap8, gb, tap9, true)?;
                m.s770 = zero;
                m.t8 = gb + 32;
                stage = Stage::code_r0x10013115;
            }
            Stage::code_r0x10013115 => {
                // 5052-5461 block F (4 groups s750) + gate; tap8/tap9, PB_FG.
                m.s540 = clamp13(m.s770);
                let idx758 = ((m.s454 >> 5) & 0xffff_fff8) as i64 + m.s524 as i64 + m.s540 as i64 * 0x20;
                let b = rc.bit(idxof(idx758 + 0x2997260 / 2))?;
                put_bytes_at(dec, tap7, tbuf, m.t7, &[b as u8]); m.t7 += 1; // pu778[1], cursor+=2 from pre-tap7 base (5094-95)
                m.s524 = (b + m.s524 * 2) & 3;
                if b == 0 {
                    m.s530 = 0; m.s520 = 0; m.s528 = 0; m.s52c = 0;
                    stage = Stage::LAB_100159ed;
                } else {
                    m.s924 = m.s540 * 0x1000;
                    let bitlen = bitlen32(m.s710_tmp);
                    let (f20f, gbase) = preamble_p2(rc, dec, tap8, tbuf, m.t8, m.s520, &mut m.s530, m.s710_tmp, m.s924, 0x4538a60, 0x4538660)?;
                    let (ha, c59, cv) = (m.s520, m.s774, m.s710_tmp);
                    let zero = group_block(rc, dec, &mut m, tbuf, &PB_FG, ha, c59, bitlen, cv, f20f, 4, tap8, gbase, tap9, true)?;
                    m.s920 = zero;
                    m.t8 = gbase + 8;
                    stage = Stage::code_r0x10014625;
                }
            }
            Stage::code_r0x10014625 => {
                // 6148-6796 block G: 4 groups (s744), tap8/tap9, PB_FG.
                m.s520 = clamp13(m.s920);
                let bitlen = bitlen32(m.s710_tmp);
                let (f20g, gbase) = preamble_p2(rc, dec, tap8, tbuf, m.t8, m.s52c, &mut m.s528, m.s710_tmp, m.s924, 0x4538a60, 0x4538660)?;
                let (ha, c59, cv) = (m.s52c, m.s774, m.s710_tmp);
                let zero = group_block(rc, dec, &mut m, tbuf, &PB_FG, ha, c59, bitlen, cv, f20g, 4, tap8, gbase, tap9, true)?;
                m.s91c = zero;
                m.t8 = gbase + 8;
                m.s52c = clamp13(zero);
                stage = Stage::LAB_100159ed;
            }
            Stage::LAB_100159ed => {
                // 5462-5601 + 5602-7091 block H: 16 groups (s738) if c28, else tail.
                if m.c28 == 0 {
                    stage = Stage::LAB_10016d8e;
                } else {
                    let bitlen = bitlen32(m.s710_tmp);
                    let (f20h, gbase) = preamble_flag(rc, dec, tap8, tbuf, m.t8, m.s538, &mut m.s534, m.flags18, 0x29b7460, 0x29b7260)?;
                    let (ha, c59, cv) = (m.s538, m.s774, m.s710_tmp);
                    let zero = group_block(rc, dec, &mut m, tbuf, &PB_H, ha, c59, bitlen, cv, f20h, 16, tap8, gbase, tap9, true)?;
                    m.s918 = zero;
                    m.s538 = clamp13(zero);
                    m.t8 = gbase + 32;
                    stage = Stage::LAB_10016d8e;
                }
            }
            Stage::code_r0x10016e2f => {
                m.limit26 = c170.get(m.s51c).copied().unwrap_or(0);
                m.cum20 = m.s17c;
                stage = Stage::LAB_10016e4b;
            }
            Stage::LAB_10016e4b => {
                // 7107-7110
                m.cum20 = m.cum20.wrapping_add(0x20);
                if m.limit26 <= m.cum20 { stage = Stage::code_r0x10016e56; }
                else { stage = Stage::LAB_1000be26; }
            }
            Stage::code_r0x10016e56 => {
                m.seg = m.s51c;
                stage = Stage::LAB_10016e6a;
            }
            other => {
                return Err(Error(format!("ad50 stage {:?} untranslated", other)));
            }
        }
    }
}

pub fn process(dec: &mut Decoder, di: usize) -> Result<()> {
    let taps: Vec<usize> = dec.descs[di].taps.clone();
    if taps.len() < 9 {
        return Err(Error(format!("ad50: desc {di} has {} taps, need 9", taps.len())));
    }
    let n = dec.descs[di].chunk as usize;
    let avail = n.min(dec.descs[di].buf.len());
    let data: Vec<u8> = dec.descs[di].buf[..avail].to_vec();

    let (w18, c164, c168, c16c) = (dec.ctx.w18, dec.ctx.c164, dec.ctx.c168, dec.ctx.c16c);
    let c170: Vec<u32> = dec.ctx.c170.clone();
    let frame_bit = dec.ctx.table2b.get(dec.ad50.frame_idx).map(|e| e[1]).unwrap_or(0);

    // --- worker init (640-704), once. Ext assumption documented at top.
    let need_init = !dec.ad50.initialized
        || (dec.ad50.hist14.is_empty() && dec.ad50.hist15.is_empty() && dec.ad50.work16.is_empty());
    if need_init {
        if !dec.ad50.initialized { dec.ad50.init(); }
        let s14 = ((c168.wrapping_add(7)) >> 3) as usize;
        let s15 = ((c164.wrapping_add(7)) >> 3) as usize;
        let s16 = ((w18 >> 4) + 0x10) as usize;
        let s4 = ((w18 >> 5) + 0x10) as usize;
        if dec.ad50.hist14.len() < s14 { dec.ad50.hist14.resize(s14, 0); }
        if dec.ad50.hist15.len() < s15 { dec.ad50.hist15.resize(s15, 0); }
        if dec.ad50.work16.len() < s16 { dec.ad50.work16.resize(s16, 0); }
        if dec.ad50.buf4e0.len() < s4 { dec.ad50.buf4e0.resize(s4, 0); }
        if dec.ad50.buf4dc.len() < s4 { dec.ad50.buf4dc.resize(s4, 0); }
        
    }

    // toggle: taps[0]'s bufdesc toggle ^ 1, used for ALL taps (734-744)
    let tbuf = (dec.bufdescs[taps[0]].toggle ^ 1) as usize;

    // take persistent state out (disjoint-field borrows), restore after.
    let mut probs = std::mem::take(&mut dec.ad50.probs);
    if probs.is_empty() { probs = vec![0x8000u16; NPROB]; }
    let mut p = Persist {
        ab: dec.ad50.ab8c4,
        cum: dec.ad50.cum988,
        hist14: std::mem::take(&mut dec.ad50.hist14),
        hist15: std::mem::take(&mut dec.ad50.hist15),
        work16: std::mem::take(&mut dec.ad50.work16),
        buf4e0: std::mem::take(&mut dec.ad50.buf4e0),
        buf4dc: std::mem::take(&mut dec.ad50.buf4dc),
    };
    let mut rc = RC::new(&data, probs);
    let c28 = dec.ctx.c28;
    let res = run_sections(dec, &mut rc, &mut p, &taps, tbuf, frame_bit, w18, c164, c168, c16c, &c170, c28);
    dec.ad50.probs = rc.probs;
    dec.ad50.ab8c4 = p.ab;
    dec.ad50.cum988 = p.cum;
    dec.ad50.hist14 = p.hist14;
    dec.ad50.hist15 = p.hist15;
    dec.ad50.work16 = p.work16;
    dec.ad50.buf4e0 = p.buf4e0;
    dec.ad50.buf4dc = p.buf4dc;
            if res.is_ok() {
        // piStack_934 += 2 at end of frame processing (line 2494)
        dec.ad50.frame_idx += 1;
    }
    res
}

//! The step into a function of C, whose values are known only when the program runs.
//! `library/outside.kin` does the rest.

// Puts every value where whole numbers go and where fractions go, so it fits any function of C:
// kin_dll_call(address, values, count).
std::arch::global_asm!(
    ".globl kin_dll_call",
    ".def kin_dll_call; .scl 2; .type 32; .endef",
    ".seh_proc kin_dll_call",
    "kin_dll_call:",
    "push rbp",
    ".seh_pushreg rbp",
    "push rsi",
    ".seh_pushreg rsi",
    "push rdi",
    ".seh_pushreg rdi",
    "mov rbp, rsp",
    ".seh_setframe rbp, 0",
    ".seh_endprologue",
    "mov r10, rcx",
    "mov rsi, rdx",
    "mov rcx, r8",
    "lea rax, [r8 + 5]",
    "and rax, -2",
    "shl rax, 3",
    "sub rsp, rax",
    "mov rdi, rsp",
    "cld",
    "rep movsq",
    "mov rcx, [rsp]",
    "mov rdx, [rsp + 8]",
    "mov r8, [rsp + 16]",
    "mov r9, [rsp + 24]",
    "movsd xmm0, qword ptr [rsp]",
    "movsd xmm1, qword ptr [rsp + 8]",
    "movsd xmm2, qword ptr [rsp + 16]",
    "movsd xmm3, qword ptr [rsp + 24]",
    "call r10",
    "mov rsp, rbp",
    "pop rdi",
    "pop rsi",
    "pop rbp",
    "ret",
    ".seh_endproc",
);
unsafe extern "C" {
    fn kin_dll_call(f: usize, values: *const i64, n: usize) -> i64;
}

/// Calls a function of a `.dll` with values from memory.
pub extern "C" fn mem_dll(f: usize, values: *const i64, n: i64) -> i64 {
    unsafe { kin_dll_call(f, values, n as usize) }
}
pub extern "C" fn mem_dll_num(f: usize, values: *const i64, n: i64) -> f64 {
    let call: unsafe extern "C" fn(usize, *const i64, usize) -> f64 = unsafe { std::mem::transmute(kin_dll_call as *const ()) };
    unsafe { call(f, values, n as usize) }
}

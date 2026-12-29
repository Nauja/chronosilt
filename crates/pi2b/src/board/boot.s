// Entry point of all four cores. Core 0 starts here from the Raspberry Pi firmware; it later sends
// the others here too. Leaves hypervisor mode, turns on the caches, the MMU and floating point,
// then calls Rust.

.arch_extension virt

.section .text.boot, "ax"
.arm
.global _start
_start:
    cpsid   aif

    // Until core 0 has set up the memory, the others wait. The Raspberry Pi firmware already holds them
    // back, but emulators start all cores at once.
    mrc     p15, 0, r0, c0, c0, 5   // MPIDR
    tst     r0, #3
    beq     8f
    ldr     r1, =cores_released
7:
    ldr     r0, [r1]
    cmp     r0, #0
    wfeeq
    beq     7b
8:
    mrs     r0, cpsr
    and     r1, r0, #0x1f
    cmp     r1, #0x1a               // Hypervisor mode?
    bne     1f
    mov     r1, #0
    mcr     p15, 4, r1, c1, c1, 0   // HCR: no traps
    ldr     r1, =0x33ff
    mcr     p15, 4, r1, c1, c1, 2   // HCPTR: allow floating point
    bic     r0, r0, #0x1f
    orr     r0, r0, #0xd3           // Supervisor mode, IRQ and FIQ masked
    msr     spsr_cxsf, r0
    ldr     r1, =1f
    msr     elr_hyp, r1
    eret
1:
    ldr     r0, =vectors
    mcr     p15, 0, r0, c12, c0, 0  // VBAR

    // Floating point.
    mrc     p15, 0, r0, c1, c0, 2
    orr     r0, r0, #(0xf << 20)
    mcr     p15, 0, r0, c1, c0, 2   // CPACR
    isb
    mov     r0, #0x40000000
    vmsr    fpexc, r0
    mov     r0, #0
    vmsr    fpscr, r0

    // A Cortex-A7 (board revision 1.1) only shares its cache with the other cores once ACTLR.SMP is
    // set. The firmware normally did it; on the Cortex-A53 (revision 1.2) it always does.
    mrc     p15, 0, r0, c0, c0, 0   // MIDR
    ubfx    r0, r0, #4, #12
    ldr     r1, =0xc07
    cmp     r0, r1
    bne     2f
    mrc     p15, 0, r0, c1, c0, 1
    tst     r0, #(1 << 6)
    orreq   r0, r0, #(1 << 6)
    mcreq   p15, 0, r0, c1, c0, 1
2:
    mrc     p15, 0, r4, c0, c0, 5   // MPIDR
    and     r4, r4, #3              // r4: core number
    cmp     r4, #0
    bne     4f

    // Core 0 writes the page table: 4096 sections of 1 MB, mapped to themselves.
    ldr     r0, =__page_table
    mov     r1, #0
3:
    cmp     r1, #0x100              // Up to 256 MB, normal cached memory: code, data, stacks.
    ldrlo   r2, =0x11c0e
    blo     5f
    cmp     r1, #0x3f0              // Up to the peripherals, uncached memory: mailbox, framebuffer.
    ldrlo   r2, =0x11c12
    blo     5f
    ldr     r3, =0x401              // Peripherals, then the per-core ones at 0x40000000.
    cmp     r1, r3
    ldrlo   r2, =0x10c16
    movhs   r2, #0                  // Nothing: any access faults.
5:
    orr     r2, r2, r1, lsl #20
    str     r2, [r0, r1, lsl #2]
    add     r1, r1, #1
    cmp     r1, #0x1000
    blo     3b
4:
    dsb
    mov     r0, #0
    mcr     p15, 0, r0, c8, c7, 0   // Invalidate the TLB,
    mcr     p15, 0, r0, c7, c5, 0   // the instruction cache
    mcr     p15, 0, r0, c7, c5, 6   // and the branch predictor.
    mcr     p15, 0, r0, c2, c0, 2   // TTBCR: a single table
    ldr     r0, =__page_table
    orr     r0, r0, #0x4a           // Shareable, cached table walks
    mcr     p15, 0, r0, c2, c0, 0   // TTBR0
    mov     r0, #1
    mcr     p15, 0, r0, c3, c0, 0   // DACR: check permissions
    dsb
    isb
    mrc     p15, 0, r0, c1, c0, 0   // SCTLR
    ldr     r1, =0x30002002         // Access flag, TEX remap, high vectors, alignment checks: off
    bic     r0, r0, r1
    ldr     r1, =0x1805             // Instruction cache, branch prediction, data cache, MMU: on
    orr     r0, r0, r1
    mcr     p15, 0, r0, c1, c0, 0
    dsb
    isb

    ldr     sp, =__stacks           // 256 KB per core
    add     r0, r4, #1
    add     sp, sp, r0, lsl #18
    cmp     r4, #0
    bne     core_main

    ldr     r0, =__bss_start
    ldr     r1, =__bss_end
    mov     r2, #0
    mov     r3, #0
6:
    cmp     r0, r1
    strdlo  r2, r3, [r0], #8
    blo     6b
    b       main
core_main:
    mov     r0, r4
    b       secondary_main

// Lets the other cores in. They read the flag without their cache, so it has to reach the memory.
.global release_cores
release_cores:
    ldr     r0, =cores_released
    mov     r1, #1
    str     r1, [r0]
    dsb
    mcr     p15, 0, r0, c7, c10, 1  // Clean this cache line.
    dsb
    sev
    bx      lr

// Nothing here uses interrupts, so any exception is a bug.
.balign 32
vectors:
    b       .
    b       undefined
    b       .
    b       prefetch_abort
    b       data_abort
    b       .
    b       .
    b       .
undefined:
    mov     r0, #0
    b       report
prefetch_abort:
    mov     r0, #1
    b       report
data_abort:
    mov     r0, #2
report:
    mov     r1, lr
    ldr     sp, =__fault_stack
    b       exception
.ltorg

.section .data.boot, "aw"
.balign 64
cores_released:
    .word   0
    .balign 64

/* The Raspberry Pi firmware loads kernel7.img at 0x8000 and jumps to its first byte. */
ENTRY(_start)

SECTIONS
{
    . = 0x8000;
    .text : { KEEP(*(.text.boot)) *(.text .text.*) }
    .rodata : ALIGN(8) { *(.rodata .rodata.*) }
    .ARM.exidx : { *(.ARM.exidx .ARM.exidx.*) }
    .data : ALIGN(8) { *(.data .data.*) }

    .bss (NOLOAD) : ALIGN(8) {
        __bss_start = .;
        *(.bss .bss.*) *(COMMON)
        . = ALIGN(8);
        __bss_end = .;
    }

    /* Not cleared at boot: the page table is fully written before use, and stacks need no initial value. */
    .noinit (NOLOAD) : ALIGN(16K) {
        __page_table = .;
        . += 16K;
        __stacks = .;
        . += 4 * 256K;
        __fault_stack = .;
    }
    /* boot.s maps only the first 256 MB as cached memory. */
    ASSERT(. < 0x10000000, "firmware too large")

    /DISCARD/ : { *(.ARM.attributes) *(.comment) }
}

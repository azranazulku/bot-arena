/* Places a test in guest memory as described in docs/DESIGN.md. */

OUTPUT_ARCH(riscv)
ENTRY(_start)

PHDRS
{
    text PT_LOAD FLAGS(5); /* R-X */
    data PT_LOAD FLAGS(6); /* RW- */
}

SECTIONS
{
    . = 0x00010000;
    .text : { *(.text.init) *(.text .text.*) } :text
    . = ALIGN(16);
    .data : { *(.rodata .rodata.*) *(.data .data.*) } :data
    .bss : { *(.bss .bss.*) *(COMMON) } :data
    /DISCARD/ : { *(.comment) *(.note .note.*) }
}

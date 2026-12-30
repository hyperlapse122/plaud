@ Synthetic Cortex-M4 probe. Each received byte increments GPIO DIR.
@ Return the counter and the transformed byte on the same UART.
.syntax unified
.cpu cortex-m4
.thumb
.section .text
.global boot
.word 0x20001000
.word boot
.org 0x100
.thumb_func
boot:
    ldr r0, =0x4000C000
    movs r1, #0x70     @ 8-bit words, FIFO enabled
    str r1, [r0, #0x2c]
    ldr r1, =0x301     @ Enable UART, TX and RX
    str r1, [r0, #0x30]
    ldr r4, =0x50000514
    movs r3, #0
again:
    ldr r1, [r0, #0x18]
    tst r1, #16        @ RX FIFO empty
    bne again
    ldr r2, [r0]
    adds r3, #1
    str r3, [r4]
    str r3, [r0]
    eor r2, #0xa5
    str r2, [r0]
    b again

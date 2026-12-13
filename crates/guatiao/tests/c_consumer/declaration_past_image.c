/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

/*
 * A library in C for the system C library, built by tests/foreign.rs: its
 * symbol table gives its declaration a size of 256 MiB, far past the end of
 * its image, so a reader that takes `st_size` at its word reads memory the
 * library does not hold.
 */

__asm__(".section .rodata\n"
        ".globl guatiao_declares\n"
        ".type guatiao_declares, %object\n"
        "guatiao_declares:\n"
        ".asciz \"kind=fixture\"\n"
        ".asciz \"name=declaration_past_image\"\n"
        ".byte 0\n"
        ".size guatiao_declares, 0x10000000\n"
        ".text\n");

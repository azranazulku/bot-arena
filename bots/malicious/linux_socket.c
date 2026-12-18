// Asks for an internet connection the way a Linux program for RISC-V does.

#include "arena.h"

#define LINUX_SOCKET 198
#define AF_INET 2
#define SOCK_STREAM 1

int main(void) {
    arena_call(LINUX_SOCKET, AF_INET, SOCK_STREAM);
    for (;;) arena_yield(ACT_FIRE);
}

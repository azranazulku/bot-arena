# RISC-V toolchain settings, shared by the SDK and the test Makefiles.
#
# On macOS, Apple's clang has no RISC-V target, so LLVM and LLD from Homebrew are used.
# Elsewhere clang and ld.lld are taken from PATH. Override CLANG or LD_LLD to use others:
#   make CLANG=/path/to/clang LD_LLD=/path/to/ld.lld

ifeq ($(shell uname -s),Darwin)
BREW := $(firstword $(wildcard /opt/homebrew/bin/brew /usr/local/bin/brew) brew)
CLANG ?= $(shell $(BREW) --prefix llvm)/bin/clang
LD_LLD ?= $(shell $(BREW) --prefix lld)/bin/ld.lld
else
CLANG ?= clang
LD_LLD ?= ld.lld
endif

RISCV_FLAGS := --target=riscv32 -march=rv32im -mabi=ilp32

# Builds the C smoke test as an ELF file for the Bot Arena emulator.

include ../../sdk/c/toolchain.mk

BUILD_DIR := build
CFLAGS := -std=c11 -O1 -Wall -Wextra -Werror -ffreestanding -fno-builtin

.PHONY: all clean
.DELETE_ON_ERROR:

all: $(BUILD_DIR)/smoke.elf

$(BUILD_DIR)/smoke.o: smoke.c | $(BUILD_DIR)
	$(CLANG) $(RISCV_FLAGS) $(CFLAGS) -c $< -o $@

$(BUILD_DIR)/smoke.elf: $(BUILD_DIR)/smoke.o link.ld
	$(LD_LLD) -T link.ld $< -o $@

$(BUILD_DIR):
	mkdir -p $@

clean:
	rm -rf $(BUILD_DIR)

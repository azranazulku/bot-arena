# Rules for building bots. Include this file, then ask for $(BUILD_DIR)/<name>.elf, which
# is built from <name>.c.

SDK_DIR := $(patsubst %/,%,$(dir $(lastword $(MAKEFILE_LIST))))
include $(SDK_DIR)/toolchain.mk

BUILD_DIR ?= build
BOT_CFLAGS ?= -O2 -Wall -Wextra
SDK_CFLAGS := $(RISCV_FLAGS) -std=c11 -ffreestanding -ffunction-sections -fdata-sections \
              -I$(SDK_DIR)
SDK_OBJECTS := $(BUILD_DIR)/sdk/start.o $(BUILD_DIR)/sdk/memory.o

.DELETE_ON_ERROR:
.SECONDARY:

$(BUILD_DIR)/%.elf: $(BUILD_DIR)/%.o $(SDK_OBJECTS) $(SDK_DIR)/link.ld
	$(LD_LLD) --gc-sections -T $(SDK_DIR)/link.ld $< $(SDK_OBJECTS) -o $@

$(BUILD_DIR)/sdk/start.o: $(SDK_DIR)/start.S
	@mkdir -p $(@D)
	$(CLANG) $(RISCV_FLAGS) -c $< -o $@

# Without -fno-builtin, the compiler could turn memcpy into a call to itself.
$(BUILD_DIR)/sdk/memory.o: $(SDK_DIR)/memory.c
	@mkdir -p $(@D)
	$(CLANG) $(SDK_CFLAGS) -O2 -fno-builtin -c $< -o $@

$(BUILD_DIR)/%.o: %.c $(SDK_DIR)/arena.h
	@mkdir -p $(@D)
	$(CLANG) $(SDK_CFLAGS) $(BOT_CFLAGS) -c $< -o $@

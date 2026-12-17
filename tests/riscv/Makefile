# Builds the official rv32ui and rv32um tests as ELF files for the Bot Arena emulator.

include ../../sdk/c/toolchain.mk

ISA_DIR := ../riscv-tests/isa
BUILD_DIR := build

ifeq ($(wildcard $(ISA_DIR)/rv32ui/Makefrag),)
$(error riscv-tests is missing; run "git submodule update --init")
endif

# These define rv32ui_sc_tests and rv32um_sc_tests, the upstream lists of test names.
include $(ISA_DIR)/rv32ui/Makefrag
include $(ISA_DIR)/rv32um/Makefrag

# Tests for features that the emulator deliberately does not support:
#   fence_i  needs the Zifencei extension; only RV32IM is supported
#   ma_data  expects misaligned loads and stores to work; here they trap
EXCLUDED := fence_i ma_data

TESTS := $(addprefix rv32ui-,$(filter-out $(EXCLUDED),$(rv32ui_sc_tests))) \
         $(addprefix rv32um-,$(filter-out $(EXCLUDED),$(rv32um_sc_tests)))
ELFS := $(TESTS:%=$(BUILD_DIR)/%.elf)

.PHONY: all clean
.DELETE_ON_ERROR:
.SECONDARY:

all: $(ELFS)

# rv32ui-add.o is built from rv32ui/add.S.
.SECONDEXPANSION:
$(BUILD_DIR)/%.o: $$(ISA_DIR)/$$(subst -,/,$$*).S env/riscv_test.h | $(BUILD_DIR)
	$(CLANG) $(RISCV_FLAGS) -Ienv -I$(ISA_DIR)/macros/scalar -c $< -o $@

$(BUILD_DIR)/%.elf: $(BUILD_DIR)/%.o env/link.ld
	$(LD_LLD) -T env/link.ld $< -o $@

$(BUILD_DIR):
	mkdir -p $@

clean:
	rm -rf $(BUILD_DIR)

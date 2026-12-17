# Builds the built-in bots, and the malicious ones used to test the engine.

BOTS := spinner wanderer hunter \
        malicious/infinite_loop malicious/wild_write malicious/bad_pointer \
        malicious/unknown_call

BUILD_DIR := build
BOT_CFLAGS := -O2 -Wall -Wextra -Werror

all: $(BOTS:%=$(BUILD_DIR)/%.elf)

include ../sdk/c/arena.mk

clean:
	rm -rf $(BUILD_DIR)

.PHONY: all clean

# Builds the built-in bots, and the malicious ones used to test the engine.

BOTS := spinner wanderer hunter \
        malicious/infinite_loop malicious/wild_write malicious/bad_pointer \
        malicious/unknown_call malicious/linux_socket

# Written in Rust; the names are those of the binaries in Cargo.toml.
RUST_BOTS := sniper malicious/panic

BUILD_DIR := build
BOT_CFLAGS := -O2 -Wall -Wextra -Werror

all: $(BOTS:%=$(BUILD_DIR)/%.elf) rust-bots

include ../sdk/c/arena.mk

# Cargo finds out itself what has to be built again.
rust-bots:
	cargo build --release --quiet
	@mkdir -p $(BUILD_DIR)/malicious
	@$(foreach bot,$(RUST_BOTS),cp target/riscv32im-unknown-none-elf/release/$(notdir $(bot)) \
		$(BUILD_DIR)/$(bot).elf &&) true

clean:
	rm -rf $(BUILD_DIR) target

.PHONY: all rust-bots clean

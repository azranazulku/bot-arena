# Builds bot.c as build/bot.elf. If you copy this directory elsewhere, set SDK to the
# location of sdk/c.

SDK ?= ..

all: build/bot.elf

include $(SDK)/arena.mk

clean:
	rm -rf build

.PHONY: all clean

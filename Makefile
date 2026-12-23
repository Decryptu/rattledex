# rattledex: `make` builds out/rattledex (verified, O3), `make dev` a quicker dev build,
# `make test` checks every sprite, `make run ARGS="pikachu --shiny"` runs it.
# Needs x86-64 Linux and Rattle's checkout at ../rattle/rattle with its compiler built.

BAZEL ?= bazel
OUT := out
DATA := src/pokedex.rs
# The directories are listed too: their times change when a sprite is added or removed.
ASSETS := assets/pokemon.json $(shell find assets/colorscripts ! -name .DS_Store)
SOURCES := $(filter-out $(DATA),$(wildcard src/*.rs)) BUILD.bazel MODULE.bazel $(wildcard proofs/*.antt)

all: $(OUT)/rattledex

$(OUT):
	mkdir -p $@

$(OUT)/generate: tools/generate/src/main.rs tools/generate/BUILD.bazel | $(OUT)
	$(BAZEL) build //tools/generate
	install -m 755 bazel-bin/tools/generate/generate $@

$(DATA): $(OUT)/generate $(ASSETS)
	$(OUT)/generate assets/pokemon.json assets/colorscripts $@

$(OUT)/rattledex: $(SOURCES) $(DATA) | $(OUT)
	$(BAZEL) build //:rattledex.o3
	install -m 755 bazel-bin/rattledex.o3 $@

dev: $(SOURCES) $(DATA) | $(OUT)
	$(BAZEL) build //:rattledex
	install -m 755 bazel-bin/rattledex $(OUT)/rattledex-dev

test: $(OUT)/rattledex
	./test.sh $(OUT)/rattledex

run: $(OUT)/rattledex
	$(OUT)/rattledex $(ARGS)

clean:
	rm -rf $(OUT) $(DATA)
	$(BAZEL) clean

.PHONY: all dev test run clean

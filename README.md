<div align="center">

# rattledex

[![Rattle](https://img.shields.io/badge/Rattle-research%20preview-8a2be2)](https://github.com/anthropics/rattle)
[![License](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)

A fast, lightweight Pokemon sprite viewer for your terminal written in [Rattle](https://github.com/anthropics/rattle).

A port of [zigdex](https://github.com/Decryptu/zigdex), [goosedex](https://github.com/Decryptu/goosedex) and [blooddex](https://github.com/Decryptu/blooddex) to compare the languages on the same program: same assets, same sprite format, byte-for-byte the same output. Rattle is Anthropic's Rust-like, verified language, so rattledex is also a proved program: the build fails unless the compiler can show it has no undefined behavior.

</div>

## Features

- Random Pokemon with 1/128 shiny chance
- Shiny variant support
- Sprites embedded in binary (works offline)
- Single static executable: no libc, no dynamic loader
- Proved memory safe by the compiler, which refuses to build it otherwise
- Optimized for shell startup scripts

## Rattle vs Zig vs Goose

Same machine, same assets, byte-for-byte the same output (all 1472 sprites, regular and shiny, are checked by `test.sh`). Mean wall time of 5,000 runs with `hyperfine -N`, peak memory with GNU `time`:

| Command | rattledex | zigdex | goosedex |
|---|---|---|---|
| `random` | 0.209 ms | **0.187 ms** | 0.464 ms |
| `pikachu` | 0.203 ms | **0.168 ms** | 0.456 ms |
| `charizard-mega-x --shiny` | 0.220 ms | **0.185 ms** | 0.480 ms |
| `1 25 150` | 0.239 ms | **0.198 ms** | 0.479 ms |
| Peak memory | **0.38 MiB** | **0.38 MiB** | 1.05 MiB |
| Binary size | 1.22 MB | **1.20 MB** | 2.04 MB |

Hetzner CCX43 (AMD EPYC Milan, dedicated vCPUs), Ubuntu 26.04, Linux 7.0. zigdex built with Zig 0.17.1 `ReleaseFast`, goosedex with its Makefile (GCC 15.2, `-O2 -static`). On this machine an empty static program already takes about 0.16 ms to start and exit, so most of every column is the kernel's.

rattledex is within 35 µs of zigdex and 2.2 times faster than goosedex, at the same memory as zigdex and well under goosedex's binary size. Of the gap with zigdex, about 15 µs is the Rattle runtime's own start (four system calls that size the stack and set up signals), and the rest is six more page faults and bounds checks. Run `./bench.sh` to measure your own machine; `ARGS="pikachu" ./bench.sh` picks the command.

### And Blood, on macOS

[blooddex](https://github.com/Decryptu/blooddex) ports the same program to Blood (`anomalyco/blood`). Measured on macOS 27, Apple Silicon (`hyperfine -N`, 3,000 runs of `random`, 2,000 runs for the rest):

| | blooddex | zigdex | goosedex |
|:---|---:|---:|---:|
| `random` | 1.29 ms | **1.17 ms** | 1.23 ms |
| `pikachu` | 1.22 ms | **1.15 ms** | 1.38 ms |
| `charizard-mega-x --shiny` | 1.44 ms | **1.11 ms** | 1.21 ms |
| `1 25 150` | 1.23 ms | **1.18 ms** | 1.31 ms |
| Peak memory | 1.61 MiB | **1.56 MiB** | **1.56 MiB** |
| Binary size | 1.22 MB | 1.23 MB | **1.21 MB** |

<sub>blooddex with Blood 0.0.19 (`--opt s --lto full`, zero heap allocations), zigdex with Zig 0.17.1 `-Doptimize=fast`, goosedex with its Makefile (`cc -O2`).</sub>

## Installation

rattledex runs on **x86-64 Linux** only, the one target Rattle supports. It is a single static file: download it from the [releases page](https://github.com/Decryptu/rattledex/releases) when one is published, or [build it](#building), and put it in your PATH.

## Building

Rattle has no prebuilt compiler yet. Clone [Rattle](https://github.com/anthropics/rattle) beside this repository and [bootstrap its compiler](https://github.com/anthropics/rattle/blob/main/rattle/README.md#building-from-source), which takes a few hours and 32 GiB of memory on x86-64 Linux. Then, with [Bazelisk](https://bazel.build/install/bazelisk) as `bazel`:

```bash
make        # out/rattledex, proved and optimized at O3
make test   # every sprite against zigdex's and goosedex's output, and the CLI
make dev    # a quicker, unoptimized build
```

This will:

1. Build the sprite generator and run it over the `assets/` directory, writing `src/pokedex.rs`
2. Prove the program and the standard library, then compile it at O3 as one program
3. Embed all 1025 Pokemon sprites and 447 alternate forms directly into the binary

If Rattle lives elsewhere, put `common --override_module=rattle=/path/to/rattle/rattle` in `user.bazelrc`.

## Usage

```bash
# Random Pokemon among the 1025 species, not their alternate forms (1/128 chance for shiny)
rattledex random
rattledex --random

# Specific Pokemon by name
rattledex pikachu
rattledex bulbasaur charmander squirtle

# By Pokedex number
rattledex 25
rattledex 1 4 7

# Force shiny variant
rattledex pikachu --shiny
rattledex random --shiny

# Hide Pokemon name
rattledex pikachu --hide-name
rattledex random --hide-name
```

## Shell Integration

Add to your `.zshrc` or `.bashrc`:

```bash
# Show random Pokemon on terminal start, but not in scripts, scp or sftp
[[ $- == *i* ]] && rattledex --random --hide-name

# Or with fastfetch
alias fastfetch='rattledex --random --hide-name | command fastfetch --logo-type file-raw --logo -'
```

## Project Structure

```tree
rattledex/
├── src/
│   ├── main.rs          # Entry point: arguments, output, random seed
│   ├── cli.rs           # Argument parser
│   ├── dex.rs           # Pokemon lookup and display
│   ├── inflate.rs       # Deflate decoder, with its tables on the stack
│   ├── out.rs           # Buffered output
│   └── pokedex.rs       # Generated: sprite data and its tables
├── proofs/Lib.antt      # Hands the few goals the compiler leaves to its standard tactic
├── tools/generate/      # Build-time sprite embedder
├── assets/
│   ├── pokemon.json
│   └── colorscripts/
│       ├── regular/     # Normal sprites
│       └── shiny/       # Shiny variants
├── test.sh
├── bench.sh
├── Makefile
└── MODULE.bazel
```

## Implementation Details

### Compile-Time Sprite Embedding

- `tools/generate` runs during the build and replays each ANSI sprite into a pixel grid
- Every sprite is stored as a palette plus two pixels per cell, with 256-color sprites converted to truecolor and transparent borders cropped
- Each Pokemon's regular and shiny sprites share one deflate stream, compressed by the encoder of [Rattle's verified zlib](https://github.com/anthropics/rattle/tree/main/rattle/examples/zlib) at its highest level, which plans each block for the fewest bytes
- Rattle has no `include_bytes!`, so the generator writes the data as byte strings in `src/pokedex.rs`, beside the tables that index it. The prover reads a constant of at most 64 KiB, so the data is split into 17 chunks that no sprite or name crosses
- At runtime the sprite is inflated and drawn with half blocks, emitting only the color changes each cell needs and resetting colors at every line end

### Pokemon Lookup

- Case-insensitive name matching (`pikachu`, `FLABÉBÉ`, `"Charizard (Mega X)"`), with a straight or curly apostrophe (`"Farfetch'd"`)
- Slug matching (`charizard-mega-x`)
- Pokedex number (`25`, `150`)

Names and slugs are resolved with a binary search over a table sorted at build time. Unknown names and options are reported on stderr and make `rattledex` exit with status 1.

### What Rattle proves

The program is written in Rattle's Rust dialect, where a bad index or an overflow stops the program instead of corrupting memory, and the compiler proves the rest: no use after free, no dangling pointer, no out-of-bounds access in the library's `unsafe` code, and a runtime that does what the compiled code expects. The build fails if any proof doesn't check, and nothing in rattledex is exempt.

The sprites are compressed by the encoder of Rattle's zlib example, which is proved, but decoded by `src/inflate.rs`, a port of goosedex's decoder. Rattle's verified decoder gives the same bytes and is proved to decode exactly what RFC 1951 says, but it keeps its tables in `Vec`s, and in a run this short the first heap allocation (two `mmap`s and the page faults behind them) cost more than the rest of the program: rattledex took 0.28 ms with it. The port keeps its tables on the stack, and the compiler still proves it never reads or writes out of bounds; a malformed stream only ends in a short length, which rattledex reports.

### Startup

- Rattle links its own runtime and no libc, so the binary is static and the kernel jumps straight to it: no dynamic loader, no symbols to bind
- Arguments are read in place, without copying them
- Nothing touches the heap. The output goes through an 8 KiB buffer on the stack and usually leaves in a single `write`; the random seed comes from `getrandom`, with no file to open

### Porting notes

Things about Rattle that shaped the code, found by measuring:

- Generic code is compiled once and reads its sizes and methods from tables that the runtime builds on first use. A `panic!` with a message makes the runtime build its tables before `main`, even if it never runs: about 55,000 instructions and 18 page faults per run. rattledex reports corrupt data by return value instead
- A function that returns a large array copies it into the caller, which touches its pages twice, so buffers are made where they are used
- The prover follows a pointer into a static only if the static is in the same crate, so the generated data is a module of the binary rather than a crate of its own

## Command-Line Options

| Option | Short | Description |
|--------|-------|-------------|
| `--random` | `-r` | Display random Pokemon (1/128 shiny) |
| `--shiny` | `-s` | Force shiny variant |
| `--hide-name` | | Don't print Pokemon name |
| `--help` | `-h` | Show help message |

## Requirements

- To run: x86-64 Linux with AVX2, and a terminal with ANSI color support
- To build: Rattle's compiler, Bazelisk, GNU make and Python 3 (for the tests)

## License

MIT. The build-time sprite encoder comes from [Rattle](https://github.com/anthropics/rattle), under the Apache License 2.0; it isn't part of the binary.

// Pokemon lookup and display, over the tables that tools/generate writes to src/pokedex.rs.

use crate::out::Out;
use crate::pokedex::{DATA, ENTRY_COUNT, KEYS, KEY_COUNT, MAX_SPRITES_LEN, POKEMON, POKEMON_COUNT, Pokemon, Span};

pub fn text(span: Span) -> &'static [u8] {
    let chunk = DATA[(span.start >> 16) as usize];
    let start = (span.start & 0xffff) as usize;
    &chunk[start..start + span.len as usize]
}

pub fn find(query: &[u8]) -> Option<&'static Pokemon> {
    if query.is_empty() {
        return None;
    }
    if query.iter().all(|c| c.is_ascii_digit()) {
        // Leading zeros are fine; a number past the Pokedex stops early, before it can overflow.
        let mut n: usize = 0;
        for &c in query {
            n = n * 10 + (c - b'0') as usize;
            if n > POKEMON_COUNT {
                return None;
            }
        }
        if n == 0 {
            return None;
        }
        return Some(&POKEMON[n - 1]);
    }

    let mut lower = [0u8; 64];
    if query.len() > lower.len() {
        return None;
    }
    let len = fold(&mut lower, query);
    let key = &lower[..len];
    let (mut lo, mut hi) = (0, KEY_COUNT);
    while lo < hi {
        let mid = (lo + hi) / 2;
        if text(KEYS[mid].key) < key {
            lo = mid + 1;
        } else {
            hi = mid;
        }
    }
    if lo == KEY_COUNT || text(KEYS[lo].key) != key {
        return None;
    }
    let index = KEYS[lo].index as usize;
    if index >= ENTRY_COUNT {
        return None;
    }
    Some(&POKEMON[index])
}

/// Spells a name the way the table does: lowercase, accented Latin letters included, with a
/// straight apostrophe for the curly one that phones and word processors type. Gives its length,
/// at most the query's.
fn fold(out: &mut [u8; 64], query: &[u8]) -> usize {
    let mut n = 0;
    let mut i = 0;
    while i < query.len() && n < out.len() {
        let c = query[i];
        if c == 0xe2 && i + 2 < query.len() && query[i + 1] == 0x80 && query[i + 2] == 0x99 {
            out[n] = b'\'';
            i += 3;
        } else {
            // After 0xc3, UTF-8 has À to Þ at 0x80 to 0x9e, 0x20 before their lowercase; 0x97 is ×.
            let accented = i > 0 && query[i - 1] == 0xc3 && c >= 0x80 && c <= 0x9e && c != 0x97;
            out[n] = if accented { c + 0x20 } else { c.to_ascii_lowercase() };
            i += 1;
        }
        n += 1;
    }
    n
}

/// One in 128 is shiny, as in the games. The species takes the seed's other bits; the
/// modulo's bias is under one part in ten million.
pub fn random(seed: u64) -> (&'static Pokemon, bool) {
    let shiny = seed & 127 == 0;
    let index = ((seed >> 7) % POKEMON_COUNT as u64) as usize;
    (&POKEMON[index], shiny)
}

/// Gives false if the sprite data doesn't inflate to its recorded size. Rattle builds the tables
/// behind `panic!`'s message at every start, even if it never runs, so the caller reports it.
pub fn write(out: &mut Out, pokemon: &Pokemon, shiny: bool, hide_name: bool) -> bool {
    if !hide_name {
        out.bytes(text(pokemon.name));
        out.byte(b'\n');
    }

    let regular_len = pokemon.regular_len as usize;
    let total = regular_len + pokemon.shiny_len as usize;
    let mut sprites = [0u8; MAX_SPRITES_LEN];
    let room = &mut sprites[..total];
    let inflated = crate::inflate::inflate(text(pokemon.sprites), room);
    if inflated != total {
        return false;
    }
    if shiny {
        render(out, &sprites[regular_len..total]);
    } else {
        render(out, &sprites[..regular_len]);
    }
    true
}

/// Draws an encoded sprite (layout documented in tools/generate) with half blocks, sending only the
/// SGR changes each cell needs.
fn render(out: &mut Out, sprite: &[u8]) {
    let width = sprite[0] as usize;
    let height = sprite[1] as usize;
    let palette_len = sprite[2] as usize | (sprite[3] as usize) << 8;
    let palette = &sprite[4..4 + 3 * palette_len];
    let cells = &sprite[4 + 3 * palette_len..];
    let wide = palette_len > 255;

    // Palette indices, where 0 is the terminal default.
    let mut fg = 0;
    let mut bg = 0;
    let mut i = 0;
    for _ in 0..height {
        for _ in 0..width {
            let top = pixel(cells, i, wide);
            let bottom = pixel(cells, i + 1, wide);
            i += 2;

            // Opaque tops use ▀ so their color lands in fg; a lone bottom pixel uses ▄.
            // A space only shows its background, so it keeps whatever foreground is active.
            let want_fg = if top != 0 { top } else if bottom != 0 { bottom } else { fg };
            let want_bg = if top != 0 { bottom } else { 0 };

            if want_fg != fg || want_bg != bg {
                out.bytes(b"\x1b[");
                if want_fg != fg {
                    put_color(out, b'3', palette, want_fg);
                    if want_bg != bg {
                        out.byte(b';');
                    }
                    fg = want_fg;
                }
                if want_bg != bg {
                    if want_bg == 0 {
                        out.bytes(b"49");
                    } else {
                        put_color(out, b'4', palette, want_bg);
                    }
                    bg = want_bg;
                }
                out.byte(b'm');
            }
            if top != 0 {
                out.bytes(b"\xe2\x96\x80"); // ▀
            } else if bottom != 0 {
                out.bytes(b"\xe2\x96\x84"); // ▄
            } else {
                out.byte(b' ');
            }
        }
        // Resetting before the newline keeps a set background from bleeding into scrolled lines,
        // and keeps each line self-contained for tools that print sprites beside other text.
        if fg != 0 || bg != 0 {
            out.bytes(b"\x1b[0m");
        }
        fg = 0;
        bg = 0;
        out.byte(b'\n');
    }
}

fn pixel(cells: &[u8], i: usize, wide: bool) -> usize {
    if wide {
        cells[2 * i] as usize | (cells[2 * i + 1] as usize) << 8
    } else {
        cells[i] as usize
    }
}

/// Appends `38;2;r;g;b`, or `48;...` for layer '4'.
fn put_color(out: &mut Out, layer: u8, palette: &[u8], index: usize) {
    out.byte(layer);
    out.bytes(b"8;2;");
    for channel in 0..3 {
        if channel > 0 {
            out.byte(b';');
        }
        let c = palette[3 * (index - 1) + channel];
        if c >= 100 {
            out.byte(b'0' + c / 100);
        }
        if c >= 10 {
            out.byte(b'0' + c / 10 % 10);
        }
        out.byte(b'0' + c % 10);
    }
}

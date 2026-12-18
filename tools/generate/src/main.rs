// Build-time sprite embedder. Replays every ANSI colorscript into a pixel grid, encodes it
// (layout below, drawn by src/render.rs), compresses each Pokemon's regular and shiny sprites
// as one raw DEFLATE stream with Rattle's verified encoder, and writes the `sprites` crate:
// sprites/src/lib.rs with the tables, and the data they index as one byte string.
//
// Usage: generate <pokemon.json> <colorscripts_dir> <output.rs>

use std::collections::HashMap;

/// Colors are 0xRRGGBB; -1 is transparent.
const TRANSPARENT: i32 = -1;

/// The highest level of the encoder, which plans each block for the fewest bytes.
const LEVEL: u8 = 10;

/// One terminal cell holds two vertical pixels.
#[derive(Clone, Copy)]
struct Cell {
    top: i32,
    bottom: i32,
}

struct Sprite {
    width: usize,
    cells: Vec<Cell>,
}

struct Species {
    idx: usize,
    slug: String,
    name: String,
}

struct Entry {
    idx: usize,
    slug: String,
    name: String,
    offset: usize,
    len: usize,
    regular_len: usize,
    shiny_len: usize,
}

fn fail(path: &str, what: &str) -> ! {
    panic!("{}: {}", path, what)
}

fn main() {
    let argv: Vec<String> = std::env::args().collect();
    if argv.len() != 4 {
        panic!("Usage: generate <pokemon.json> <colorscripts_dir> <output.rs>");
    }
    let json_path = &argv[1];
    let dir = &argv[2];

    let text = match std::fs::read(json_path) {
        Ok(text) => text,
        Err(_) => fail(json_path, "cannot read"),
    };
    let (species, forms) = read_pokedex(json_path, &text);

    let mut blob = Data { chunks: vec![Vec::new()] };
    let mut entries: Vec<Entry> = Vec::new();
    for s in &species {
        if s.idx != entries.len() + 1 {
            fail(json_path, "pokedex is not contiguous");
        }
        entries.push(add_entry(dir, &mut blob, s.idx, &s.slug, &s.name));
    }
    let pokemon_count = entries.len();
    for (owner, form) in &forms {
        let base = &species[*owner];
        let slug = format!("{}-{}", base.slug, form);
        let name = form_display_name(&base.name, form);
        entries.push(add_entry(dir, &mut blob, base.idx, &slug, &name));
    }

    // Earlier keys win on collision, preserving lookup precedence: slugs before names, species
    // before forms. The sort is stable, so among equal keys the first one stays first.
    let mut keys: Vec<(Vec<u8>, usize)> = Vec::new();
    for by_slug in [true, false] {
        for (i, e) in entries.iter().enumerate() {
            let text = if by_slug { &e.slug } else { &e.name };
            keys.push((text.as_bytes().to_ascii_lowercase(), i));
        }
    }
    keys.sort_by(|a, b| a.0.cmp(&b.0));
    keys.dedup_by(|later, earlier| later.0 == earlier.0);

    // The tables hold offsets into the data, which also holds every string once.
    let mut interned: HashMap<Vec<u8>, usize> = HashMap::new();
    let mut intern = |blob: &mut Data, text: &[u8]| -> usize {
        if let Some(start) = interned.get(text) {
            return *start;
        }
        let start = blob.add(text);
        interned.insert(text.to_vec(), start);
        start
    };

    let mut src: Vec<u8> = Vec::new();
    src.extend_from_slice(HEADER.as_bytes());
    let max_len = entries.iter().map(|e| e.regular_len + e.shiny_len).max().unwrap_or(0);
    put(&mut src, &["pub const POKEMON_COUNT: usize = ", &pokemon_count.to_string(), ";\n"]);
    put(&mut src, &["pub const ENTRY_COUNT: usize = ", &entries.len().to_string(), ";\n"]);
    put(&mut src, &["pub const KEY_COUNT: usize = ", &keys.len().to_string(), ";\n"]);
    put(&mut src, &["/// The most bytes that one Pokemon's two sprites inflate to.\n"]);
    put(&mut src, &["pub const MAX_SPRITES_LEN: usize = ", &max_len.to_string(), ";\n\n"]);

    put(&mut src, &["/// National dex species in order, followed by alternate forms.\n"]);
    put(&mut src, &["pub static POKEMON: [Pokemon; ENTRY_COUNT] = [\n"]);
    for e in &entries {
        let slug = intern(&mut blob, e.slug.as_bytes());
        let name = intern(&mut blob, e.name.as_bytes());
        let fields = [
            e.idx, slug, e.slug.len(), name, e.name.len(), e.offset, e.len, e.regular_len, e.shiny_len,
        ];
        put(&mut src, &["    p("]);
        for (i, field) in fields.iter().enumerate() {
            if i > 0 {
                src.extend_from_slice(b", ");
            }
            src.extend_from_slice(field.to_string().as_bytes());
        }
        src.extend_from_slice(b"),\n");
    }
    put(&mut src, &["];\n\n/// Lowercase slugs and names, sorted for binary search.\n"]);
    put(&mut src, &["pub static KEYS: [Key; KEY_COUNT] = [\n"]);
    for (key, index) in &keys {
        let start = intern(&mut blob, key);
        put(&mut src, &["    k(", &start.to_string(), ", ", &key.len().to_string(), ", ", &index.to_string(), "),\n"]);
    }
    put(&mut src, &["];\n\n"]);

    put(&mut src, &["/// Every sprite stream, then every string, in chunks that no span crosses.\n"]);
    put(&mut src, &["pub static DATA: [&[u8]; ", &blob.chunks.len().to_string(), "] = [\n"]);
    for chunk in &blob.chunks {
        put(&mut src, &["b\"\\\n"]);
        write_bytes(&mut src, chunk);
        src.extend_from_slice(b"\",\n");
    }
    src.extend_from_slice(b"];\n");

    if std::fs::write(&argv[3], &src).is_err() {
        fail(&argv[3], "cannot write");
    }
    println!(
        "{} entries, {} keys, {} bytes of data in {} chunks, largest pair {} bytes",
        entries.len(),
        keys.len(),
        blob.chunks.iter().map(|c| c.len()).sum::<usize>(),
        blob.chunks.len(),
        max_len
    );
}

/// The prover reads a string of at most 64 KiB, so the data is split into chunks of that size.
/// A span's start is its chunk's index times CHUNK, plus its offset in the chunk.
const CHUNK: usize = 1 << 16;

struct Data {
    chunks: Vec<Vec<u8>>,
}

impl Data {
    fn add(&mut self, bytes: &[u8]) -> usize {
        if self.chunks[self.chunks.len() - 1].len() + bytes.len() > CHUNK {
            self.chunks.push(Vec::new());
        }
        let index = self.chunks.len() - 1;
        let chunk = &mut self.chunks[index];
        let start = index * CHUNK + chunk.len();
        chunk.extend_from_slice(bytes);
        start
    }
}

// Writes bytes into a byte string, a line at a time.
fn write_bytes(src: &mut Vec<u8>, bytes: &[u8]) {
    let mut column = 0;
    for &byte in bytes {
        // Whitespace is escaped, since a continued line drops the next line's leading spaces.
        if byte.is_ascii_graphic() && byte != b'"' && byte != b'\\' {
            src.push(byte);
            column += 1;
        } else {
            src.extend_from_slice(b"\\x");
            src.push(HEX[(byte >> 4) as usize]);
            src.push(HEX[(byte & 15) as usize]);
            column += 4;
        }
        if column >= 96 {
            src.extend_from_slice(b"\\\n");
            column = 0;
        }
    }
}

const HEX: &[u8; 16] = b"0123456789abcdef";

const HEADER: &str = "// Generated by tools/generate from assets/; do not edit.

/// A byte range of DATA: its chunk times 65536 plus its offset, and its length.
#[derive(Clone, Copy)]
pub struct Span {
    pub start: u32,
    pub len: u32,
}

#[derive(Clone, Copy)]
pub struct Pokemon {
    pub idx: u16,
    pub slug: Span,
    pub name: Span,
    /// Raw DEFLATE stream of the encoded regular sprite followed by the shiny one.
    pub sprites: Span,
    pub regular_len: u32,
    pub shiny_len: u32,
}

#[derive(Clone, Copy)]
pub struct Key {
    pub key: Span,
    pub index: u16,
}

const fn p(idx: u16, slug: u32, slug_len: u32, name: u32, name_len: u32, start: u32, len: u32, regular_len: u32, shiny_len: u32) -> Pokemon {
    Pokemon {
        idx,
        slug: Span { start: slug, len: slug_len },
        name: Span { start: name, len: name_len },
        sprites: Span { start, len },
        regular_len,
        shiny_len,
    }
}

const fn k(start: u32, len: u32, index: u16) -> Key {
    Key { key: Span { start, len }, index }
}

";

fn put(out: &mut Vec<u8>, parts: &[&str]) {
    for part in parts {
        out.extend_from_slice(part.as_bytes());
    }
}

// Collects each species, and each alternate form with the index of the species it belongs to.
fn read_pokedex(path: &str, text: &[u8]) -> (Vec<Species>, Vec<(usize, String)>) {
    let mut species = Vec::new();
    let mut forms = Vec::new();
    let mut r = Json { text, pos: 0, path };
    r.expect(b'[');
    while r.next_element(b']') {
        let mut s = Species { idx: 0, slug: String::new(), name: String::new() };
        r.expect(b'{');
        while r.next_element(b'}') {
            let key = r.string();
            r.expect(b':');
            if key == "idx" {
                s.idx = r.number();
            } else if key == "slug" {
                s.slug = r.string();
            } else if key == "name" {
                r.expect(b'{');
                while r.next_element(b'}') {
                    let lang = r.string();
                    r.expect(b':');
                    if lang == "en" {
                        s.name = r.string();
                    } else {
                        r.skip();
                    }
                }
            } else if key == "forms" {
                r.expect(b'[');
                while r.next_element(b']') {
                    forms.push((species.len(), r.string()));
                }
            } else {
                r.skip();
            }
        }
        species.push(s);
    }
    r.space();
    if r.pos != text.len() {
        fail(path, "trailing data");
    }
    (species, forms)
}

/// Just enough JSON for the Pokedex.
struct Json<'a> {
    text: &'a [u8],
    pos: usize,
    path: &'a str,
}

impl<'a> Json<'a> {
    fn space(&mut self) {
        while self.pos < self.text.len() && matches!(self.text[self.pos], b' ' | b'\n' | b'\r' | b'\t') {
            self.pos += 1;
        }
    }

    fn peek(&mut self) -> u8 {
        self.space();
        if self.pos >= self.text.len() {
            fail(self.path, "unexpected end of JSON");
        }
        self.text[self.pos]
    }

    fn expect(&mut self, c: u8) {
        if self.peek() != c {
            fail(self.path, "malformed JSON");
        }
        self.pos += 1;
    }

    /// Steps over the comma between elements, and says whether another one follows before `close`.
    fn next_element(&mut self, close: u8) -> bool {
        let c = self.peek();
        if c == close {
            self.pos += 1;
            return false;
        }
        if c == b',' {
            self.pos += 1;
        }
        true
    }

    fn number(&mut self) -> usize {
        self.space();
        let mut n = 0;
        let start = self.pos;
        while self.pos < self.text.len() && self.text[self.pos].is_ascii_digit() {
            n = n * 10 + (self.text[self.pos] - b'0') as usize;
            self.pos += 1;
        }
        if self.pos == start {
            fail(self.path, "expected a number");
        }
        n
    }

    fn hex4(&mut self) -> u32 {
        let mut v = 0;
        for _ in 0..4 {
            if self.pos >= self.text.len() {
                fail(self.path, "bad escape");
            }
            let c = self.text[self.pos];
            let d = match c {
                b'0'..=b'9' => c - b'0',
                b'a'..=b'f' => c - b'a' + 10,
                b'A'..=b'F' => c - b'A' + 10,
                _ => fail(self.path, "bad escape"),
            };
            v = v * 16 + d as u32;
            self.pos += 1;
        }
        v
    }

    fn string(&mut self) -> String {
        self.expect(b'"');
        let mut out: Vec<u8> = Vec::new();
        loop {
            if self.pos >= self.text.len() {
                fail(self.path, "unterminated string");
            }
            let c = self.text[self.pos];
            self.pos += 1;
            if c == b'"' {
                break;
            }
            if c != b'\\' {
                out.push(c);
                continue;
            }
            if self.pos >= self.text.len() {
                fail(self.path, "bad escape");
            }
            let e = self.text[self.pos];
            self.pos += 1;
            match e {
                b'"' | b'\\' | b'/' => out.push(e),
                b'b' => out.push(8),
                b'f' => out.push(12),
                b'n' => out.push(b'\n'),
                b'r' => out.push(b'\r'),
                b't' => out.push(b'\t'),
                b'u' => {
                    let mut code = self.hex4();
                    if (0xD800..0xDC00).contains(&code) {
                        if self.pos + 2 > self.text.len() || self.text[self.pos] != b'\\' || self.text[self.pos + 1] != b'u' {
                            fail(self.path, "lone surrogate");
                        }
                        self.pos += 2;
                        let low = self.hex4();
                        if !(0xDC00..0xE000).contains(&low) {
                            fail(self.path, "lone surrogate");
                        }
                        code = 0x10000 + ((code - 0xD800) << 10) + (low - 0xDC00);
                    }
                    put_utf8(&mut out, code);
                }
                _ => fail(self.path, "bad escape"),
            }
        }
        match String::from_utf8(out) {
            Ok(s) => s,
            Err(_) => fail(self.path, "string is not UTF-8"),
        }
    }

    fn skip(&mut self) {
        match self.peek() {
            b'"' => {
                self.string();
            }
            b'{' => {
                self.pos += 1;
                while self.next_element(b'}') {
                    self.string();
                    self.expect(b':');
                    self.skip();
                }
            }
            b'[' => {
                self.pos += 1;
                while self.next_element(b']') {
                    self.skip();
                }
            }
            _ => {
                // A number, true, false or null.
                while self.pos < self.text.len() && !matches!(self.text[self.pos], b',' | b'}' | b']' | b' ' | b'\n' | b'\r' | b'\t') {
                    self.pos += 1;
                }
            }
        }
    }
}

fn put_utf8(out: &mut Vec<u8>, code: u32) {
    if code < 0x80 {
        out.push(code as u8);
    } else if code < 0x800 {
        out.push(0xC0 | (code >> 6) as u8);
        out.push(0x80 | (code & 0x3F) as u8);
    } else if code < 0x10000 {
        out.push(0xE0 | (code >> 12) as u8);
        out.push(0x80 | (code >> 6 & 0x3F) as u8);
        out.push(0x80 | (code & 0x3F) as u8);
    } else {
        out.push(0xF0 | (code >> 18) as u8);
        out.push(0x80 | (code >> 12 & 0x3F) as u8);
        out.push(0x80 | (code >> 6 & 0x3F) as u8);
        out.push(0x80 | (code & 0x3F) as u8);
    }
}

fn add_entry(dir: &str, blob: &mut Data, idx: usize, slug: &str, name: &str) -> Entry {
    let mut encoded: Vec<u8> = Vec::new();
    let regular = load_sprite(dir, "regular", slug);
    encode(&mut encoded, &regular);
    let regular_len = encoded.len();
    let shiny_path = format!("{}/shiny/{}", dir, slug);
    match std::fs::exists(&shiny_path) {
        Ok(true) => encode(&mut encoded, &load_sprite(dir, "shiny", slug)),
        _ => encode(&mut encoded, &regular),
    }

    // The encoder's bound: the input, plus five bytes for each stored block of up to 65535.
    let mut out: Vec<u8> = vec![0; encoded.len() + 5 * (encoded.len() / 65535 + 1)];
    let len = deflate::deflate(&encoded, LEVEL, deflate::Kernels::None, &mut out);
    let offset = blob.add(&out[..len]);
    Entry {
        idx,
        slug: slug.to_string(),
        name: name.to_string(),
        offset,
        len,
        regular_len,
        shiny_len: encoded.len() - regular_len,
    }
}

fn load_sprite(dir: &str, variant: &str, slug: &str) -> Sprite {
    let path = format!("{}/{}/{}", dir, variant, slug);
    let text = match std::fs::read(&path) {
        Ok(text) => text,
        Err(_) => fail(&path, "cannot read"),
    };
    crop(&path, &parse(&path, &text))
}

/// Replays the ANSI text like a terminal would, recording what each cell shows.
fn parse(path: &str, text: &[u8]) -> Sprite {
    let mut s = Sprite { width: 0, cells: Vec::new() };
    let mut row_start = 0;
    let mut fg = TRANSPARENT;
    let mut bg = TRANSPARENT;
    let mut i = 0;
    while i < text.len() {
        let rest = &text[i..];
        if rest.starts_with(b"\x1b[") {
            let end = match rest.iter().position(|&c| c == b'm') {
                Some(end) => end,
                None => fail(path, "bad escape"),
            };
            apply_sgr(path, &rest[2..end], &mut fg, &mut bg);
            i += end + 1;
        } else if rest[0] == b'\n' {
            let row_len = s.cells.len() - row_start;
            if row_len != 0 {
                if s.width != 0 && s.width != row_len {
                    fail(path, "ragged rows");
                }
                s.width = row_len;
            }
            row_start = s.cells.len();
            i += 1;
        } else if rest[0] == b' ' {
            s.cells.push(Cell { top: bg, bottom: bg });
            i += 1;
        } else if rest.starts_with("▀".as_bytes()) {
            s.cells.push(Cell { top: fg, bottom: bg });
            i += 3;
        } else if rest.starts_with("▄".as_bytes()) {
            s.cells.push(Cell { top: bg, bottom: fg });
            i += 3;
        } else {
            fail(path, "unexpected byte");
        }
    }
    if s.cells.len() != row_start {
        fail(path, "missing final newline");
    }
    if s.width == 0 {
        fail(path, "empty sprite");
    }
    s
}

fn apply_sgr(path: &str, params: &[u8], fg: &mut i32, bg: &mut i32) {
    let mut values: Vec<i32> = Vec::new();
    for part in params.split(|&c| c == b';') {
        let mut v: i32 = 0;
        for &c in part {
            if !c.is_ascii_digit() {
                fail(path, "bad escape");
            }
            v = v * 10 + (c - b'0') as i32;
            if v > 255 {
                fail(path, "bad escape");
            }
        }
        values.push(v);
    }

    let mut i = 0;
    while i < values.len() {
        let v = values[i];
        if v == 0 {
            *fg = TRANSPARENT;
            *bg = TRANSPARENT;
        } else if v == 39 {
            *fg = TRANSPARENT;
        } else if v == 49 {
            *bg = TRANSPARENT;
        } else if v == 38 || v == 48 {
            let color;
            if i + 2 < values.len() && values[i + 1] == 5 {
                color = xterm256(values[i + 2]);
                i += 2;
            } else if i + 4 < values.len() && values[i + 1] == 2 {
                color = values[i + 2] << 16 | values[i + 3] << 8 | values[i + 4];
                i += 4;
            } else {
                fail(path, "bad escape");
            }
            if v == 38 {
                *fg = color;
            } else {
                *bg = color;
            }
        } else {
            fail(path, "unsupported SGR");
        }
        i += 1;
    }
}

/// Resolves 256-color indices with xterm's default palette, so every sprite renders in truecolor.
fn xterm256(n: i32) -> i32 {
    const SYSTEM: [i32; 16] = [
        0x000000, 0xcd0000, 0x00cd00, 0xcdcd00, 0x0000ee, 0xcd00cd, 0x00cdcd, 0xe5e5e5, 0x7f7f7f, 0xff0000,
        0x00ff00, 0xffff00, 0x5c5cff, 0xff00ff, 0x00ffff, 0xffffff,
    ];
    const LEVELS: [i32; 6] = [0, 95, 135, 175, 215, 255];
    if n < 16 {
        return SYSTEM[n as usize];
    }
    if n < 232 {
        let i = (n - 16) as usize;
        return LEVELS[i / 36] << 16 | LEVELS[i / 6 % 6] << 8 | LEVELS[i % 6];
    }
    let gray = 8 + 10 * (n - 232);
    gray << 16 | gray << 8 | gray
}

fn is_blank(c: Cell) -> bool {
    c.top == TRANSPARENT && c.bottom == TRANSPARENT
}

/// Drops fully transparent border rows and columns.
fn crop(path: &str, s: &Sprite) -> Sprite {
    let height = s.cells.len() / s.width;
    let (mut top, mut bottom, mut left, mut right) = (height, 0, s.width, 0);
    for y in 0..height {
        for x in 0..s.width {
            if !is_blank(s.cells[y * s.width + x]) {
                top = top.min(y);
                bottom = bottom.max(y + 1);
                left = left.min(x);
                right = right.max(x + 1);
            }
        }
    }
    if top == height {
        fail(path, "empty sprite");
    }
    let mut out = Sprite { width: right - left, cells: Vec::new() };
    for y in top..bottom {
        out.cells.extend_from_slice(&s.cells[y * s.width + left..y * s.width + right]);
    }
    out
}

/// Writes the layout that src/render.rs draws: width, height, a little-endian u16 palette length,
/// the RGB palette, then a top and bottom palette index per cell where 0 is transparent. Indices
/// are u16 when the palette has more than 255 colors.
fn encode(out: &mut Vec<u8>, s: &Sprite) {
    let height = s.cells.len() / s.width;
    if s.width > 255 || height > 255 {
        panic!("sprite too large");
    }

    let mut palette: Vec<i32> = Vec::new();
    let mut index: HashMap<i32, usize> = HashMap::new();
    for c in &s.cells {
        for px in [c.top, c.bottom] {
            if px != TRANSPARENT && !index.contains_key(&px) {
                palette.push(px);
                index.insert(px, palette.len());
            }
        }
    }

    out.push(s.width as u8);
    out.push(height as u8);
    out.push((palette.len() & 0xFF) as u8);
    out.push((palette.len() >> 8) as u8);
    for &color in &palette {
        out.push((color >> 16) as u8);
        out.push((color >> 8 & 0xFF) as u8);
        out.push((color & 0xFF) as u8);
    }

    let wide = palette.len() > 255;
    for c in &s.cells {
        for px in [c.top, c.bottom] {
            let i = if px == TRANSPARENT { 0 } else { index[&px] };
            out.push((i & 0xFF) as u8);
            if wide {
                out.push((i >> 8) as u8);
            }
        }
    }
}

/// "charizard" and "mega-x" make "Charizard (Mega X)".
fn form_display_name(base_name: &str, form: &str) -> String {
    let mut out = format!("{} (", base_name);
    let mut capitalize = true;
    for c in form.chars() {
        if c == '-' {
            out.push(' ');
            capitalize = true;
        } else {
            out.push(if capitalize { c.to_ascii_uppercase() } else { c });
            capitalize = false;
        }
    }
    out.push(')');
    out
}

# braille-kit

The parts of braille software that are not translation: the [liblouis](https://liblouis.io) tables and what they say about themselves, braille ASCII, and the reading of embossed braille from Braille Ready Files (BRF) and the Portable Embosser Format (PEF). No unsafe code, no C dependencies.

The code comes from [Paperback](https://github.com/trypsynth/paperback)'s braille reader, so that other programs can use it too.

## Installation

```sh
cargo add braille-kit
```

Requires Rust 1.89 or newer.

## Tables

The liblouis tables come packed into the library, from the liblouis release that [`liblouis/README.md`](liblouis/README.md) names. Each table is compressed on its own, so a program unpacks only the tables that it reads.

```rust
use braille_kit::{BrailleCode, Tables};

let tables = Tables::embedded();
for table in tables.translation_tables() {
    println!("{}", table.label());
}

// The table for a braille code, as an eBraille book names one.
let code = BrailleCode { language: "en-Brai-US", system: "UEB grade2", cells: Some(6) };
assert_eq!(tables.table_for_code(code), Some("en-ueb-g2.ctb"));
```

To use the tables that a system's liblouis installed instead, read their folder, and turn off the default features:

```toml
braille-kit = { version = "0.1", default-features = false }
```

```rust
let tables = braille_kit::Tables::from_dir("/usr/share/liblouis/tables")?;
```

The crate doesn't translate braille. It gives a table's source with its includes inlined, for a translator such as [louis-rs](https://github.com/liblouis/louis-rs):

```rust
let source = tables.inlined_source("en-ueb-g2.ctb")?;
let translator = louis::Translator::from_table_source(&source, louis::Direction::Backward)?;
```

## Braille ASCII

Braille ASCII is different in each country. `Tables::braille_ascii` gives the cell for each character of a table's braille ASCII, for reading a file. `Tables::cell_ascii` gives the character for each cell, for writing one. As in liblouis, both come from the table's `display` rules and character definitions.

Some countries' files are often written with another braille ASCII than the one their liblouis table gives. DAISY Pipeline, for example, writes Norwegian files with Braillo's table. `ascii::NationalAscii` has these, with the code page each one is written in.

## Reading BRF and PEF files

```rust
use braille_kit::{brf, layout::Layout, pef::Pef};

let pages = brf::read(&bytes, &tables.braille_ascii("en-ueb-g2.ctb")?);
let pef = Pef::parse(&xml)?;
```

Pages are rows of Unicode braille. `brf::read_likeliest` reads a BRF in the braille ASCII that it was most likely written in. To choose, it back-translates a sample of the file with a function that you give it.

`layout::Layout` joins the rows of embossed pages back into paragraphs. It removes page numbers, running heads, guide dots, and box lines. It keeps where each page starts. It also finds contents entries, poems, and lists, which are laid out differently from paragraphs.

## License

MIT. The liblouis tables in `liblouis/tables` have their own license: the GNU Lesser General Public License, version 2.1 or later, except for a few tables that use version 3 or later. See [`liblouis/README.md`](liblouis/README.md).

//! The tables the build packs into the library.

use std::{io::Read, sync::LazyLock};

use flate2::read::GzDecoder;

use super::{Source, Table, Tables};
use crate::{Error, Result};

/// A translation table's file name, display name, and metadata.
type Described = (&'static str, Option<&'static str>, &'static [(&'static str, &'static str)]);

static PACKED: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/liblouis-tables.bin"));

// The build script writes `PACKED_INDEX`, each file's name and where its gzip member lies in `PACKED`, sorted by name, and `DESCRIBED`, each translation table's name, display name, and metadata.
include!(concat!(env!("OUT_DIR"), "/liblouis-tables.rs"));

static TABLES: LazyLock<Tables> = LazyLock::new(|| {
	let tables = DESCRIBED
		.iter()
		.map(|&(name, display_name, metadata)| {
			Table::new(
				name.to_owned(),
				display_name.map(str::to_owned),
				metadata.iter().map(|&(key, value)| (key.to_owned(), value.to_owned())).collect(),
			)
		})
		.collect();
	Tables::new(Source::Embedded, tables)
});

pub(super) fn tables() -> &'static Tables {
	&TABLES
}

fn entry(name: &str) -> Option<&'static (&'static str, usize, usize)> {
	PACKED_INDEX.binary_search_by(|(packed, ..)| (*packed).cmp(name)).ok().map(|index| &PACKED_INDEX[index])
}

pub(super) fn contains(name: &str) -> bool {
	entry(name).is_some()
}

pub(super) fn source(name: &str) -> Result<String> {
	let &(_, start, length) = entry(name).ok_or_else(|| Error::NoTable(name.to_owned()))?;
	let member = PACKED.get(start..start + length).ok_or_else(|| Error::Unpack(name.to_owned()))?;
	let mut source = Vec::new();
	GzDecoder::new(member).read_to_end(&mut source).map_err(|_| Error::Unpack(name.to_owned()))?;
	Ok(String::from_utf8_lossy(&source).into_owned())
}

//! Braille without a braille translator: the liblouis tables and what they say about themselves, braille ASCII, and the reading of embossed braille from Braille Ready Files (BRF) and the Portable Embosser Format (PEF).
//!
//! The crate does not translate. A program that translates or back-translates, with louis-rs or liblouis, gets its tables from [`Tables`], and gives this crate a function to back-translate with where it needs one, as [`brf::read_likeliest`] does.
//!
//! ```
//! # #[cfg(feature = "embedded-tables")] {
//! use braille_kit::{BrailleCode, Tables, brf, layout::Layout};
//!
//! let tables = Tables::embedded();
//! let code = BrailleCode { language: "en-Brai-US", system: "UEB grade2", cells: Some(6) };
//! let table = tables.table_for_code(code).unwrap();
//! assert_eq!(table, "en-ueb-g2.ctb");
//!
//! let pages = brf::read(b"  ,HELLO WORLD\r\n\x0c", &tables.braille_ascii(table)?);
//! let layout = Layout::of(&pages, true);
//! assert_eq!(layout.paragraphs, ["⠠⠓⠑⠇⠇⠕⠀⠺⠕⠗⠇⠙"]);
//! # }
//! # Ok::<(), braille_kit::Error>(())
//! ```

use std::{io, path::PathBuf};

pub mod ascii;
pub mod brf;
pub mod cell;
pub mod layout;
pub mod pef;
mod tables;

pub use tables::{BrailleCode, Table, Tables};

/// An embossed page, as its rows of Unicode braille.
pub type Page = Vec<String>;

/// What can go wrong.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
	/// There is no braille table with this name.
	#[error("there is no braille table named {0:?}")]
	NoTable(String),
	/// A packed table could not be unpacked.
	#[error("braille table {0:?} could not be unpacked")]
	Unpack(String),
	/// A file could not be read.
	#[error("could not read {}", .path.display())]
	Io {
		/// The file or folder.
		path: PathBuf,
		/// Why.
		#[source]
		source: io::Error,
	},
	/// A document is not well-formed XML.
	#[error("not well-formed XML")]
	Xml(#[from] roxmltree::Error),
	/// An XML document is not a PEF document.
	#[error("not a PEF document")]
	NotPef,
}

/// A result with this crate's [`Error`].
pub type Result<T, E = Error> = std::result::Result<T, E>;

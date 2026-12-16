//! The packed tables, and a tables folder read from disk.

use std::path::Path;

use braille_kit::{BrailleCode, Error, Tables};

#[test]
fn lists_the_tables_people_choose_by_name() {
	let tables = Tables::embedded().translation_tables();
	let ueb = tables.iter().find(|table| table.file_name() == "en-ueb-g2.ctb").expect("UEB grade 2 is listed");
	assert!(ueb.display_name().contains("nified"), "{}", ueb.display_name());
	assert!(
		tables.iter().all(|table| {
			!Path::new(table.file_name())
				.extension()
				.is_some_and(|extension| extension.eq_ignore_ascii_case("cti") || extension.eq_ignore_ascii_case("uti"))
		}),
		"included pieces are not offered"
	);
	let us = tables
		.iter()
		.find(|table| table.file_name() == "en-us-g2.ctb")
		.expect("tables without metadata are listed too");
	assert_eq!(us.display_name(), "English, U.S. Grade 2 (ABAE) table");
	assert_eq!(us.metadata(), &[] as &[(String, String)]);
	assert!(
		tables.windows(2).all(|pair| pair[0].display_name().to_lowercase() <= pair[1].display_name().to_lowercase())
	);
	let slovak = tables.iter().position(|table| table.file_name() == "sk-g1.ctb").expect("Slovak grade 1 is listed");
	let unnamed =
		tables.iter().position(|table| table.file_name() == "sk-sk-g1.utb").expect("unnamed tables are listed");
	assert!(unnamed.abs_diff(slovak) < 5, "a table named by its file sits among the named ones for its language");
	assert_eq!(tables[slovak].label(), "Slovak braille (sk-g1.ctb)");
	assert_eq!(tables[unnamed].label(), "sk-sk-g1.utb");
}

#[test]
fn finds_tables_and_pieces_by_name() {
	let tables = Tables::embedded();
	assert!(tables.table("en-ueb-g2.ctb").is_some());
	assert!(tables.table("en-ueb-chardefs.uti").is_none(), "a piece is no translation table");
	assert!(tables.contains("en-ueb-chardefs.uti"));
	assert!(!tables.contains("no-such-table.ctb"));
	assert_eq!(tables.table("en-ueb-g2.ctb").unwrap().get("language"), Some("en"));
}

#[test]
fn refuses_a_table_it_does_not_have() {
	let error = Tables::embedded().inlined_source("no-such-table.ctb").unwrap_err();
	assert!(matches!(&error, Error::NoTable(name) if name == "no-such-table.ctb"), "{error}");
}

#[test]
fn inlines_what_a_table_includes() {
	let source = Tables::embedded().inlined_source("en-ueb-g2.ctb").unwrap();
	assert!(!source.lines().any(|line| line.trim_start().starts_with("include ")), "includes are replaced");
	assert!(source.len() > Tables::embedded().source("en-ueb-g2.ctb").unwrap().len());
}

#[test]
fn gives_the_language_of_a_table() {
	let tables = Tables::embedded();
	assert_eq!(tables.language("en-ueb-g2.ctb"), "en");
	assert_eq!(tables.language("es-g1.ctb"), "es");
}

#[test]
fn writes_cells_in_the_braille_ascii_of_the_tables_country() {
	let tables = Tables::embedded();
	let french = tables.cell_ascii("fr-bfu-comp6.utb").unwrap();
	let reading = tables.braille_ascii("fr-bfu-comp6.utb").unwrap();
	let capital = reading.cell('¨').expect("French writes the capital sign as ¨");
	assert_eq!(french.character(capital), Some('¨'));
}

#[rstest::rstest]
#[case("en-Brai-US", "UEB grade2", Some(6), Some("en-ueb-g2.ctb"))]
#[case("en-Brai-US", "UEB grade1", Some(6), Some("en-ueb-g1.ctb"))]
#[case("en-Brai-US", "EBAE grade2", None, Some("en-us-g2.ctb"))]
#[case("de-Brai", "German grade2", Some(6), Some("de-g2.ctb"))]
// liblouis marks only the detailed German grade 0 and 1 tables as reading both ways.
#[case("de-Brai", "German grade1", None, Some("de-g1-detailed.ctb"))]
#[case("de-Brai", "German grade0", None, Some("de-g0-detailed.utb"))]
#[case("fr-Brai", "French grade2", None, Some("fr-bfu-g2.ctb"))]
#[case("fr-Brai", "French uncontracted no-grade", None, Some("fr-bfu-comp6.utb"))]
#[case("nl-Brai-NL", "Dutch grade0", Some(6), Some("nl-NL-g0.utb"))]
#[case("nl-Brai", "Dutch no-grade", None, Some("nl-NL-g0.utb"))]
#[case("xx-Brai", "Unknown grade2", None, None)]
fn finds_the_table_an_ebraille_book_names(
	#[case] language: &str,
	#[case] system: &str,
	#[case] cells: Option<u8>,
	#[case] table: Option<&str>,
) {
	assert_eq!(Tables::embedded().table_for_code(BrailleCode { language, system, cells }), table);
}

/// A tables folder, as a system's liblouis installs one, says the same as the packed tables, which come from such a folder.
#[test]
fn reads_a_tables_folder_as_the_packed_tables() {
	let dir = Tables::from_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/liblouis/tables")).unwrap();
	let embedded = Tables::embedded();
	assert_eq!(dir.translation_tables(), embedded.translation_tables());
	assert_eq!(dir.inlined_source("en-ueb-g2.ctb").unwrap(), embedded.inlined_source("en-ueb-g2.ctb").unwrap());
	assert_eq!(dir.braille_ascii("de-g2.ctb").unwrap(), embedded.braille_ascii("de-g2.ctb").unwrap());
	assert!(dir.contains("en-ueb-chardefs.uti"));
	assert!(matches!(dir.source("../Cargo.toml"), Err(Error::NoTable(_))), "a name cannot leave the folder");
}

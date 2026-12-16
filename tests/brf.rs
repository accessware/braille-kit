//! Braille Ready Files read and back-translated end to end, as Paperback reads them: in the braille ASCII the file is likeliest written in, rejoined into paragraphs, a paragraph to a line.

use braille_kit::{Tables, brf, cell::is_cell, layout::Layout};
use louis::{Direction, TranslationOptions, Translator};

const DEFAULT_TABLE: &str = "en-ueb-g2.ctb";

fn translator(table: &str) -> Translator {
	let source = Tables::embedded().inlined_source(table).expect("the table is packed");
	Translator::from_table_source(&source, Direction::Backward).expect("louis-rs compiles the table")
}

fn back_translate(translator: &Translator, paragraph: &str) -> String {
	translator.translate_with_options(paragraph, &TranslationOptions::default()).output().to_owned()
}

fn layout(table: &str, bytes: &[u8], translator: &Translator) -> Layout {
	let tables = Tables::embedded();
	let ascii = tables.braille_ascii(table).expect("the table is packed");
	let reading =
		brf::read_likeliest(bytes, &ascii, &tables.language(table), |paragraph| back_translate(translator, paragraph));
	Layout::of(&reading.pages, true)
}

fn read_with(table: &str, bytes: impl AsRef<[u8]>) -> String {
	let translator = translator(table);
	layout(table, bytes.as_ref(), &translator)
		.paragraphs
		.iter()
		.map(|paragraph| back_translate(&translator, paragraph) + "\n")
		.collect()
}

fn read(bytes: impl AsRef<[u8]>) -> String {
	read_with(DEFAULT_TABLE, bytes)
}

#[test]
fn back_translates_with_the_default_table() {
	assert_eq!(read(",! ,ORBIT ,R1D] #BJ IS ! _W'S MO/\n"), "The Orbit Reader 20 is the world's most\n");
}

#[test]
fn back_translates_with_the_table_asked_for() {
	assert_eq!(read_with("en-ueb-g1.ctb", "AB\n"), "ab\n");
	assert_eq!(read("AB\n"), "about\n");
}

/// A paragraph that runs onto the next page is one paragraph, and that page starts at its first word there.
#[test]
fn joins_a_paragraph_across_a_page() {
	let brf = "  HELLO HELLO HELLO HELLO HELLO HELLOS\r\n\x0c_W\r\n\x0c";
	assert_eq!(read(brf), "hello hello hello hello hello hellos world\n");
	let layout = layout(DEFAULT_TABLE, brf.as_bytes(), &translator(DEFAULT_TABLE));
	assert_eq!(layout.page_starts, [Some((0, 0)), Some((0, 37))]);
}

/// Older BRF files, such as the Internet Archive's, end their lines with a carriage return alone.
#[test]
fn reads_lines_ended_by_a_carriage_return_alone() {
	assert_eq!(
		read("  HELLO HELLO HELLO HELLO HELLO HELLOS\r_W\r\r  ,! ,ORBIT\r"),
		"hello hello hello hello hello hellos world\nThe Orbit\n"
	);
}

/// French braille ASCII writes the capital sign as ¨ and é as itself, as `fr-bfu-comp6.utb` defines them.
#[test]
fn reads_the_braille_ascii_of_the_tables_country() {
	assert_eq!(read_with("fr-bfu-comp6.utb", "¨le ¨président\n"), "Le Président\n");
	assert_eq!(read_with("fr-bfu-comp6.utb", b"\xa8le \xa8pr\xe9sident\n"), "Le Président\n");
}

/// The table still says which braille ASCII the file is in when it isn't back-translated, as French writes the capital sign `¨`, which North American Braille ASCII has no cell for.
#[test]
fn reads_braille_in_the_braille_ascii_of_its_tables_country() {
	let tables = Tables::embedded();
	let pages = brf::read("¨le ¨président\n".as_bytes(), &tables.braille_ascii("fr-bfu-comp6.utb").unwrap());
	let row = &pages[0][0];
	assert!(row.chars().all(is_cell), "{row}");
}

/// DAISY Pipeline writes Norwegian with Braillo's table, whose capital sign is `*` rather than liblouis's `´`.
#[test]
fn reads_norwegian_written_with_another_countrys_braille_ascii() {
	assert_eq!(read_with("no-no-g0.utb", "  *HEI *VERDEN, DETTE ER EN BOK.\r\n"), "Hei Verden, dette er en bok.\n");
}

/// Danish files are written in code page 850, so æ, ø, and å are bytes Windows-1252 has other characters for.
#[test]
fn reads_danish_written_in_code_page_850() {
	assert_eq!(
		read_with("da-dk-g16.ctb", b"det skal v\x91re en bog om s\x9b og \x86er.\r\n"),
		"det skal være en bog om sø og åer.\n"
	);
}

/// French braille ASCII writes the digits as themselves, as `fr-bfu-comp6.utb` defines them, rather than as the lowered North American cells.
#[test]
fn reads_digits_in_the_braille_ascii_of_the_tables_country() {
	assert_eq!(read_with("fr-bfu-comp6.utb", "000 morts\n"), "000 morts\n");
}

/// Slovak braille files are written in North American Braille ASCII, although `sk-g1.ctb` defines `,` as dot 2 and `*` as dots 3 and 5 and has no `display` rules.
#[test]
fn reads_slovak_files_as_north_american_braille_ascii() {
	assert_eq!(read_with("sk-g1.ctb", ",betsabe3 \\a!ko sk+:an* kr*sa\n"), "Betsabe: ťažko skúšaná krása\n");
}

/// A Czech file in North American Braille ASCII reads as one, rather than in Dotify's Czech braille ASCII, as `cs-g1.ctb` defines the same cells as `sk-g1.ctb` for it; the letters here are shared by both languages.
#[test]
fn reads_czech_files_as_north_american_braille_ascii() {
	assert_eq!(
		read_with("cs-g1.ctb", ",autor3 ,angela ,hunt1 \\a!ko sk+:an* kr*sa\n"),
		"Autor: Angela Hunt, ťažko skúšaná krása\n"
	);
}

/// Hungarian braille files are written in North American Braille ASCII, although `hu-hu-g1.ctb` writes `1` as dots 1 and 6 and `@` as dots 4 and 5, and has no cell for `*`. This is a library book's title page, in capitals with `@ [ ( )` for á ó ü ű.
#[test]
fn reads_hungarian_files_as_north_american_braille_ascii() {
	let title_page = concat!(
		"    .ARTHUR .CONAN .DOYLE3\r\n",
		"      .SHERLOCK .HOLMES\r\n",
		"         EML*KIRATAI\r\n",
		"   !.B)N(?I ELBE:*L*SEKZ\r\n",
		"\r\n",
		"    .KRITERION .KQ$VKIAD[1\r\n",
		"       .BUKAREST1 #AIGF\r\n",
		"         .FORD/TOTTA3\r\n",
		"        .KATONA .TAM@S\r\n",
	);
	assert_eq!(
		read_with("hu-hu-g1.ctb", title_page),
		"Arthur Conan Doyle:\nSherlock Holmes\nemlékiratai\n(Bűnügyi elbeszélések)\nKriterion Könyvkiadó,\nBukarest, 1976\nFordította:\nKatona Tamás\n"
	);
}

/// Other Hungarian books are written in lowercase, with `` ` { } `` for á ó ő, as on this library book's title page.
#[test]
fn reads_lowercase_hungarian_files_as_north_american_braille_ascii() {
	let title_page = concat!(
		"   .alan .alexander .milne\r\n",
		"\r\n",
		"          .micimack{\r\n",
		"\r\n",
		".ford/totta3 .karinthy .fri?es\r\n",
		"\r\n",
		"       .m{ra .kq$vkiad{\r\n",
		"\r\n",
		"..isbn3 #igh-#ifc-#dae-#hea-#f\r\n",
		"\r\n",
		"      .braille-v`lto<at\r\n",
		"        ..mv?o:3 #bjbb\r\n",
		"\r\n",
		"          k*tkqtetes\r\n",
		"\r\n",
		"         .els} kqtet\r\n",
	);
	assert_eq!(
		read_with("hu-hu-g1.ctb", title_page),
		"Alan Alexander Milne\nMicimackó\nFordította: Karinthy Frigyes\nMóra Könyvkiadó\nISBN: 978-963-415-851-6\nBraille-változat\nMVGYOSZ: 2022\nkétkötetes\nElső kötet\n"
	);
}

/// Spanish files from ONCE, as NLS lends them, are written in North American Braille ASCII, so a capital sign is `.` and á is `(`. This is a library book's title page.
#[test]
fn reads_spanish_files_as_north_american_braille_ascii() {
	let title_page = concat!(
		"          .EDUARDO .MENDOZA\r\n",
		"\r\n",
		"            .EL REY RECIBE\r\n",
		"\r\n",
		"               .O.N.C.E\r\n",
		"       .SERVICIO .BIBLIOGR(FICO\r\n",
		"          #JHJAE .BARCELONA\r\n",
	);
	assert_eq!(
		read_with("es-g1.ctb", title_page),
		"Eduardo Mendoza\nEl rey recibe\nONCE\nServicio Bibliográfico\n08015 Barcelona\n"
	);
}

/// A table's braille ASCII reads a NUL or a tab as the blank cell, so another country's has to as well, or a single one on a title page or a blank line would leave it a character unread and lose it the file.
#[test]
fn reads_nul_and_tabs_as_blank_in_another_countrys_braille_ascii() {
	let line = ".:*P ]:I *G3 .@D@M1 .*VA *S .?URI +JRA ITT VOLT1 DE NEM :[LT SEMMIT'\n";
	let text = read_with("hu-hu-g1.ctb", format!("\0\n{line}\t\n{line}"));
	assert!(text.contains("Szép őszi ég: Ádám, Éva"), "{text:?}");
}

/// UEB's tables display a capital A as the computer braille cell with dot 7, which is no six-dot braille file's.
#[test]
fn reads_capitals_as_north_american_braille_ascii_for_english() {
	assert_eq!(read("HELLO\n"), "hello\n");
}

#[test]
fn reads_a_brf_written_in_unicode_braille() {
	assert_eq!(
		read("  ⠓⠑⠇⠇⠕⠀⠓⠑⠇⠇⠕⠀⠓⠑⠇⠇⠕⠀⠓⠑⠇⠇⠕⠀⠓⠑⠇⠇⠕⠀⠓⠑⠇⠇⠕⠎\r\n⠸⠺\r\n"),
		"hello hello hello hello hello hellos world\n"
	);
}

/// A file that never indents a paragraph, as DAISY Pipeline's BRFs don't, is one long paragraph.
#[test]
fn reads_a_file_that_never_indents_a_paragraph() {
	assert_eq!(
		read_with("en-us-g1.ctb", "CAT AND DOG\n".repeat(1000)),
		format!("{}\n", ["cat and dog"; 1000].join(" "))
	);
}

//! Braille ASCII: the characters a braille file writes cells as. It differs by country.

use std::{borrow::Cow, collections::HashMap, str};

use encoding_rs::{WINDOWS_1250, WINDOWS_1252};

use crate::cell::{BLANK, from_dots, is_cell, north_american_cell};

/// The cell each character of a braille ASCII stands for, for reading a braille file.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BrailleAscii {
	cells: HashMap<char, char>,
}

impl BrailleAscii {
	/// North American Braille ASCII, in either case.
	#[must_use]
	pub fn north_american() -> Self {
		(' '..='~').filter_map(|character| Some((character, north_american_cell(character)?))).collect()
	}

	/// The cell `character` stands for, if this braille ASCII has one.
	#[must_use]
	pub fn cell(&self, character: char) -> Option<char> {
		self.cells.get(&character).copied()
	}

	/// The cell `character` stands for. A Unicode braille cell stands for itself, as some files named `.brf` are written in Unicode braille. A character this braille ASCII has no cell for is read as North American Braille ASCII, and otherwise kept as it is.
	#[must_use]
	pub fn read(&self, character: char) -> char {
		if is_cell(character) {
			return character;
		}
		self.cell(character).or_else(|| north_american_cell(character)).unwrap_or(character)
	}

	/// How many characters have a cell.
	#[must_use]
	pub fn len(&self) -> usize {
		self.cells.len()
	}

	/// Whether no character has a cell.
	#[must_use]
	pub fn is_empty(&self) -> bool {
		self.cells.is_empty()
	}
}

impl FromIterator<(char, char)> for BrailleAscii {
	/// From pairs of a character and its cell. The first pair for a character wins.
	fn from_iter<T: IntoIterator<Item = (char, char)>>(pairs: T) -> Self {
		let mut cells = HashMap::new();
		for (character, cell) in pairs {
			cells.entry(character).or_insert(cell);
		}
		Self { cells }
	}
}

/// The character each six-dot cell is written as, for writing a braille file.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CellAscii {
	characters: HashMap<char, char>,
}

impl CellAscii {
	/// The character `cell` is written as, if this braille ASCII has one.
	#[must_use]
	pub fn character(&self, cell: char) -> Option<char> {
		self.characters.get(&cell).copied()
	}
}

impl FromIterator<(char, char)> for CellAscii {
	/// From pairs of a cell and its character. The first pair for a cell wins.
	fn from_iter<T: IntoIterator<Item = (char, char)>>(pairs: T) -> Self {
		let mut characters = HashMap::new();
		for (cell, character) in pairs {
			characters.entry(cell).or_insert(character);
		}
		Self { characters }
	}
}

/// The one-cell `display` rules and character definitions of a table's source, in order: the character, its cell, and whether the rule is `nofor`, for back-translation only. As in liblouis, a table's braille ASCII comes from these. A braille file is six-dot, so a rule for a cell with dot 7 or 8 says nothing about one, such as the computer braille capital A, dots 1 and 7, that `en-ueb-g2.ctb` displays.
pub(crate) fn display_rules(source: &str) -> Vec<(char, char, bool)> {
	const OPCODES: [&str; 10] =
		["display", "space", "digit", "litdigit", "punctuation", "math", "sign", "letter", "uppercase", "lowercase"];
	let mut rules = Vec::new();
	for line in source.lines() {
		let fields: Vec<&str> = line.split_whitespace().collect();
		let prefixes = fields.iter().take_while(|field| matches!(**field, "noback" | "nofor")).count();
		let nofor = fields[..prefixes].contains(&"nofor");
		let (character, dots) = match &fields[prefixes..] {
			[opcode, character, dots, ..] if OPCODES.contains(opcode) => (character, dots),
			_ => continue,
		};
		if let (Some(character), Some(cell)) = (unescape(character), from_dots(dots))
			&& u32::from(cell) < 0x2840
		{
			rules.push((character, cell, nofor));
		}
	}
	rules
}

/// A table's character operand: the character itself, or an escape such as `\s` or `\x00a8`.
fn unescape(operand: &str) -> Option<char> {
	let mut characters = operand.chars();
	let first = characters.next()?;
	if first != '\\' {
		return (characters.next().is_none()).then_some(first);
	}
	let rest = characters.as_str();
	match rest {
		"s" => Some(' '),
		"t" => Some('\t'),
		"\\" => Some('\\'),
		_ => {
			let (kind, hex) = rest.split_at_checked(1)?;
			matches!(kind, "x" | "y" | "z").then_some(())?;
			char::from_u32(u32::from_str_radix(hex, 16).ok()?)
		}
	}
}

/// A braille file's text: UTF-8 when it is valid UTF-8, as a table's braille ASCII can use letters outside ASCII, and Windows-1252 otherwise.
#[must_use]
pub fn decode(bytes: &[u8]) -> Cow<'_, str> {
	str::from_utf8(bytes).map_or_else(|_| WINDOWS_1252.decode_without_bom_handling(bytes).0, Cow::Borrowed)
}

/// The code page a national braille ASCII's files are written in, when they are not UTF-8.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum CodePage {
	/// Windows-1252, Western European.
	Windows1252,
	/// Windows-1250, Central European.
	Windows1250,
	/// Code page 850, DOS Western European.
	Ibm850,
}

/// The braille ASCII of a country whose braille files are often written with another table than the one liblouis displays braille with, such as by DAISY Pipeline, whose tables come from Dotify's braille-utils.
#[derive(Debug, PartialEq, Eq)]
pub struct NationalAscii {
	name: &'static str,
	languages: &'static [&'static str],
	code_page: CodePage,
	/// The character for each of the 64 cells, in the order of the cell's dots as bits.
	cells: &'static str,
}

#[rustfmt::skip]
const NATIONAL: &[NationalAscii] = &[
	// Danish
	NationalAscii { name: "DA_DK", languages: &["da"], code_page: CodePage::Ibm850, cells: " a,b.k;l'cif/msp`e:h*o!r~djgæntq@å?ê-u(v\\îøë§xèç^û_ü)z\"à|ôwï#yùé" },
	// German
	NationalAscii { name: "DE_DE", languages: &["de"], code_page: CodePage::Windows1252, cells: " a,b.k;l\"cif|msp!e:h*o+r>djg`ntq'1?2-u(v$3960x~&<5/8)z={_4w7#y}%" },
	// Czech
	NationalAscii { name: "CS_CZ", languages: &["cs"], code_page: CodePage::Windows1250, cells: " a,b.k;l'cifímsp~e:h*o!r^djgéntq§á?ě-u(v$čóňúxžý¤š+ť)z\"w|ďř/#yůľ" },
	// Spanish
	NationalAscii { name: "ES_ES", languages: &["es"], code_page: CodePage::Windows1252, cells: " a,b.k;l'cif/msp@e:h}o+r^djg|ntq_1?2-u<v{3960x$&\"5*8>z=(%4w7#y)\\" },
	// Spanish, table 2
	NationalAscii { name: "ES_ES_TABLE_2", languages: &["es"], code_page: CodePage::Windows1252, cells: " a,b.k;l'cifímsp@e:h}o+r^djgÌntq_1?2-u<v{396óxé&\"5*8>z=á%4w7#yú\\" },
	// Italian, Firenze
	NationalAscii { name: "IT_IT_FIRENZE", languages: &["it"], code_page: CodePage::Windows1252, cells: " a,b'k;l\"cif/msp)e:h*o!r%djg&ntq(1?2-u<v#396^x\\@+5.8>z=[$4w7_y]0" },
	// Dutch, Braillo 031
	NationalAscii { name: "BRAILLO_6DOT_031_01", languages: &["nl"], code_page: CodePage::Windows1252, cells: " a,b'k;l&cif/msp|e:h*o!r]djgäntq@\\?ê-u}v{îöëòxè#~û.ü\"z=à[ôwï%yùé" },
	// Swedish, Braillo 046
	NationalAscii { name: "BRAILLO_6DOT_046_01", languages: &["sv"], code_page: CodePage::Windows1252, cells: " a,b'k;l^cif/msp!e:h*o+r\"djg[ntq_1?2-u<v%396]x\\&#5.8>z=($4w70y)@" },
	// Swedish, CX
	NationalAscii { name: "SV_SE_CX", languages: &["sv"], code_page: CodePage::Windows1252, cells: " a,b.k;l^cif/msp'e:h*o!r~djgäntq_å?ê-u(v@îöë§xèç\"û+ü)z=à|ôwï#yùé" },
	// Norwegian, Braillo 047
	NationalAscii { name: "BRAILLO_6DOT_047_01", languages: &["no", "nb", "nn"], code_page: CodePage::Windows1252, cells: " A,B.K;L`CIF/MSP'E:H@O!RaDJG[NTQ*]?r-U\"Vqm\\h&Xli_e%u$Z=k|dWg#Ynj" },
	// North American, which Slovak, Czech, and Hungarian files are written in although their tables define the same characters as other cells, and Spanish ones from ONCE, as NLS lends them
	NationalAscii { name: "NABCC", languages: &["sk", "cs", "hu", "es"], code_page: CodePage::Windows1252, cells: " A1B'K2L@CIF/MSP\"E3H9O6R^DJG>NTQ,*5<-U8V.%[$+X!&;:4\\0Z7(_?W]#Y)=" },
];

/// The upper half of code page 850, DOS Western European, which Danish braille files are written in.
const IBM850: &str = "ÇüéâäàåçêëèïîìÄÅÉæÆôöòûùÿÖÜø£Ø×ƒáíóúñÑªº¿®¬½¼¡«»░▒▓│┤ÁÂÀ©╣║╗╝¢¥┐└┴┬├─┼ãÃ╚╔╩╦╠═╬¤ðÐÊËÈıÍÎÏ┘┌█▄¦Ì▀ÓßÔÒõÕµþÞÚÛÙýÝ¯´\u{ad}±‗¾¶§÷¸°¨·¹³²■\u{a0}";

impl NationalAscii {
	/// Every national braille ASCII this crate knows.
	#[must_use]
	pub const fn all() -> &'static [Self] {
		NATIONAL
	}

	/// The national braille ASCII that files in `language` can be written in, such as `da`, as a primary language subtag.
	pub fn for_language(language: &str) -> impl Iterator<Item = &'static Self> + '_ {
		NATIONAL.iter().filter(move |table| table.languages.contains(&language))
	}

	/// The table's name, as Dotify names it, such as `DE_DE`.
	#[must_use]
	pub const fn name(&self) -> &'static str {
		self.name
	}

	/// The languages whose files are written in it.
	#[must_use]
	pub const fn languages(&self) -> &'static [&'static str] {
		self.languages
	}

	/// The code page its files are written in when they are not UTF-8.
	#[must_use]
	pub const fn code_page(&self) -> CodePage {
		self.code_page
	}

	/// A file's text: UTF-8 when it is valid UTF-8, and the table's code page otherwise.
	#[must_use]
	pub fn decode<'a>(&self, bytes: &'a [u8]) -> Cow<'a, str> {
		if let Ok(text) = str::from_utf8(bytes) {
			return Cow::Borrowed(text);
		}
		match self.code_page {
			CodePage::Windows1252 => WINDOWS_1252.decode_without_bom_handling(bytes).0,
			CodePage::Windows1250 => WINDOWS_1250.decode_without_bom_handling(bytes).0,
			CodePage::Ibm850 => {
				let upper: Vec<char> = IBM850.chars().collect();
				Cow::Owned(
					bytes
						.iter()
						.map(|&byte| {
							upper
								.get(usize::from(byte.wrapping_sub(0x80)))
								.copied()
								.filter(|_| byte >= 0x80)
								.unwrap_or_else(|| char::from(byte))
						})
						.collect(),
				)
			}
		}
	}

	/// The cell each character stands for. A letter the table writes in one case stands for the same cell in the other, as files are written in either, but Norwegian's capitals and small letters are different cells. A NUL, a tab, or a vertical tab is the blank cell, as in a liblouis table's own braille ASCII, so that a stray one is not a character left unread.
	#[must_use]
	pub fn braille_ascii(&self) -> BrailleAscii {
		let mut cells = HashMap::new();
		for (dots, character) in self.cells.chars().enumerate() {
			if let Some(cell) = char::from_u32(0x2800 + u32::try_from(dots).unwrap_or_default()) {
				cells.insert(character, cell);
			}
		}
		let same_letter: Vec<(char, char)> = cells
			.iter()
			.filter_map(|(&character, &cell)| {
				let other = if character.is_lowercase() {
					character.to_uppercase().next()
				} else {
					character.to_lowercase().next()
				};
				other.filter(|other| *other != character && !cells.contains_key(other)).map(|other| (other, cell))
			})
			.collect();
		cells.extend(same_letter);
		for blank in ['\0', '\t', '\x0b'] {
			cells.insert(blank, BLANK);
		}
		BrailleAscii { cells }
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn each_national_table_names_64_different_cells() {
		for table in NATIONAL {
			let mut unique: Vec<char> = table.cells.chars().collect();
			assert_eq!(unique.len(), 64, "{}", table.name);
			unique.sort_unstable();
			unique.dedup();
			assert_eq!(unique.len(), 64, "{}", table.name);
		}
	}

	#[test]
	fn reads_danish_letters_in_code_page_850() {
		let danish = NationalAscii::for_language("da").next().expect("a Danish table");
		assert_eq!(danish.decode(&[0x91, 0x86, 0x9b]), "æåø");
		assert_eq!(danish.braille_ascii().cell('æ'), Some('\u{281c}'));
	}

	#[test]
	fn keeps_norwegian_capitals_and_small_letters_apart() {
		let norwegian = NationalAscii::for_language("no").next().expect("a Norwegian table").braille_ascii();
		assert_eq!(norwegian.cell('A'), Some('\u{2801}'));
		assert_eq!(norwegian.cell('*'), Some('\u{2820}'));
		assert_ne!(norwegian.cell('a'), norwegian.cell('A'));
	}

	#[test]
	fn reads_display_rules_and_character_definitions() {
		let source =
			"display a 1\nnoback nofor sign ¨ 46\nnofor lowercase é 123456\nuppercase A 17\nletter \\x00e8 2346\n";
		assert_eq!(display_rules(source), [('a', '⠁', false), ('¨', '⠨', true), ('é', '⠿', true), ('è', '⠮', false)]);
	}

	#[test]
	fn reads_unknown_characters_as_north_american_braille_ascii() {
		let ascii: BrailleAscii = std::iter::once(('¨', '⠨')).collect();
		assert_eq!(ascii.read('¨'), '⠨');
		assert_eq!(ascii.read('A'), '⠁');
		assert_eq!(ascii.read('⠿'), '⠿');
		assert_eq!(ascii.read('ж'), 'ж');
	}
}

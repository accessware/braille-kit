//! Braille cells as Unicode braille (U+2800 to U+28FF), and North American Braille ASCII.

/// The blank cell, U+2800.
pub const BLANK: char = '\u{2800}';

/// The cell for each North American Braille ASCII character from space to underscore, indexed by the cell's dots as bits.
const NORTH_AMERICAN: &[u8; 64] = b" A1B'K2L@CIF/MSP\"E3H9O6R^DJG>NTQ,*5<-U8V.%[$+X!&;:4\\0Z7(_?W]#Y)=";

/// Whether `character` is a Unicode braille cell.
#[must_use]
pub const fn is_cell(character: char) -> bool {
	matches!(character, '\u{2800}'..='\u{28ff}')
}

/// The cell with the dots of `dots`, a dots operand of one cell as liblouis writes it, such as `1279`, or `0` for the blank cell.
#[must_use]
pub fn from_dots(dots: &str) -> Option<char> {
	if dots == "0" {
		return Some(BLANK);
	}
	let mut bits = 0;
	for digit in dots.chars() {
		let dot = digit.to_digit(10).filter(|dot| (1..=8).contains(dot))?;
		bits |= 1 << (dot - 1);
	}
	(bits != 0).then(|| char::from_u32(0x2800 + bits)).flatten()
}

/// Whether `cell` has dot 7 or dot 8, which six-dot braille, such as a Braille Ready File, has no room for.
#[must_use]
pub const fn is_eight_dot(cell: char) -> bool {
	matches!(cell, '\u{2840}'..='\u{28ff}')
}

/// The cell a North American Braille ASCII character stands for. Lowercase letters, and the four signs above them, stand for the same cells as capitals, as many files are written in either case.
#[must_use]
pub fn north_american_cell(character: char) -> Option<char> {
	let byte = u8::try_from(character).ok()?;
	let byte = if (0x60..0x7f).contains(&byte) { byte - 0x20 } else { byte };
	let dots = NORTH_AMERICAN.iter().position(|&known| known == byte)?;
	char::from_u32(0x2800 + u32::try_from(dots).ok()?)
}

/// The North American Braille ASCII character for a six-dot cell, in capitals. `None` for an eight-dot cell or a character that is not a cell.
#[must_use]
pub fn north_american_ascii(cell: char) -> Option<char> {
	if !is_cell(cell) || is_eight_dot(cell) {
		return None;
	}
	let dots = usize::try_from(u32::from(cell) - 0x2800).ok()?;
	NORTH_AMERICAN.get(dots).map(|&byte| char::from(byte))
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn north_american_braille_ascii_names_each_of_the_64_cells_once() {
		let mut characters = NORTH_AMERICAN.to_vec();
		characters.sort_unstable();
		characters.dedup();
		assert_eq!(characters.len(), 64);
		for (dots, &character) in NORTH_AMERICAN.iter().enumerate() {
			let cell = north_american_cell(char::from(character)).unwrap();
			assert_eq!(u32::from(cell), 0x2800 + u32::try_from(dots).unwrap());
			assert_eq!(north_american_ascii(cell), Some(char::from(character)));
		}
	}

	#[test]
	fn reads_lowercase_as_the_same_cells() {
		let cells =
			|text: &str| text.chars().map(|character| north_american_cell(character).unwrap()).collect::<String>();
		assert_eq!(cells("abc `{|}~"), cells("ABC @[\\]^"));
	}

	#[test]
	fn reads_dots_operands() {
		assert_eq!(from_dots("0"), Some(BLANK));
		assert_eq!(from_dots("1"), Some('⠁'));
		assert_eq!(from_dots("1279"), None);
		assert_eq!(from_dots("17"), Some('\u{2841}'));
		assert_eq!(from_dots(""), None);
	}

	#[test]
	fn has_no_ascii_for_eight_dot_cells() {
		assert_eq!(north_american_ascii('\u{2841}'), None);
		assert_eq!(north_american_ascii('a'), None);
	}
}

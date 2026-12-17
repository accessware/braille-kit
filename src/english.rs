//! Which of the two English braille codes a book is in, EBAE or UEB. A Braille Ready File or PEF doesn't say, and each code comes out garbled through the other's table.
//!
//! ```
//! use braille_kit::{cell::north_american_cell, english::{self, EnglishCode}};
//!
//! // "to the store", "by the road" and "into the town", with "to", "by" and "into" joined to the next word as only EBAE writes them.
//! let row: String = "6! /ORE 0! ROAD 96! T[N".chars().map(|c| north_american_cell(c).unwrap()).collect();
//! let pages = vec![vec![row; 4]];
//! assert_eq!(english::code_of(&pages), Some(EnglishCode::Ebae));
//! assert_eq!(EnglishCode::Ebae.grade2_table(), "en-us-g2.ctb");
//! ```

use crate::{Page, cell::north_american_ascii};

/// One of the two English braille codes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum EnglishCode {
	/// English Braille, American Edition, which most American books were in before UEB.
	Ebae,
	/// Unified English Braille.
	Ueb,
}

impl EnglishCode {
	/// The liblouis table for the code's grade 2, contracted braille.
	#[must_use]
	pub const fn grade2_table(self) -> &'static str {
		match self {
			Self::Ebae => "en-us-g2.ctb",
			Self::Ueb => "en-ueb-g2.ctb",
		}
	}
}

/// The code the pages are in, from signs only one of the two uses, or `None` when they don't say clearly, as a short note or a book in another language doesn't.
///
/// EBAE's signs are contractions UEB dropped: "to", "into" and "by" joined to the next word, "com" at the start of a word, and "ble" after a letter, which in UEB starts a number there. EBAE's parentheses open with the same cell as "to". UEB's signs are its round brackets, capital passages and grade 1 passages, which EBAE doesn't have. A book is taken to be in a code when it has at least 10 of that code's signs and 8 times as many as the other's; each code's books carry dozens or hundreds of their own signs and next to none of the other's.
///
/// The older British code joins words as EBAE does, so a book in it is taken to be in EBAE, which reads it far better than UEB.
#[must_use]
pub fn code_of(pages: &[Page]) -> Option<EnglishCode> {
	let (mut ebae, mut ueb) = (0_usize, 0_usize);
	for row in pages.iter().flatten() {
		let ascii: String = row.chars().map(|cell| north_american_ascii(cell).unwrap_or(' ')).collect();
		ueb += ["\"<", "\">", ",,,", ";;;"].iter().map(|sign| ascii.matches(sign).count()).sum::<usize>();
		ebae += ascii.split(' ').map(ebae_signs).sum::<usize>();
	}
	if ebae >= 10 && ebae >= 8 * (ueb + 1) {
		Some(EnglishCode::Ebae)
	} else if ueb >= 5 && ueb >= 8 * (ebae + 1) {
		Some(EnglishCode::Ueb)
	} else {
		None
	}
}

fn ebae_signs(word: &str) -> usize {
	let cells: Vec<char> = word.chars().collect();
	let is_letter = |at: usize| cells.get(at).is_some_and(char::is_ascii_alphabetic);
	// A word goes on with a letter or a contraction such as "the", which these cells stand for.
	let goes_on = |at: usize| is_letter(at) || cells.get(at).is_some_and(|cell| "!&=()*%?$]\\[+/".contains(*cell));
	let joined = match cells.as_slice() {
		['6' | '0' | '-' | '7', ..] => goes_on(1),
		['9', '6', ..] => goes_on(2),
		_ => false,
	};
	// A number sign after a letter starts a number in either code when digits, a decimal point or a comma follow it.
	let ble = (1..cells.len())
		.filter(|&at| {
			cells[at] == '#'
				&& is_letter(at - 1)
				&& !cells.get(at + 1).is_some_and(|next| "ABCDEFGHIJ41".contains(*next))
		})
		.count();
	usize::from(joined) + ble
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::cell::north_american_cell;

	fn pages(ascii: &str, times: usize) -> Vec<Page> {
		let rows: Vec<String> =
			ascii.lines().map(|line| line.chars().map(|c| north_american_cell(c).unwrap_or(c)).collect()).collect();
		vec![rows.iter().cycle().take(rows.len() * times).cloned().collect()]
	}

	#[test]
	fn joined_words_and_ble_are_ebae() {
		assert_eq!(code_of(&pages(",HE W5T 6! /ORE 0! ROAD\n,! TA# IS 96! ROOM\n", 3)), Some(EnglishCode::Ebae));
	}

	#[test]
	fn round_brackets_and_capital_passages_are_ueb() {
		assert_eq!(code_of(&pages(",SEE \"<P#E\"> & \"<P#F\">\n,,,ALL CAPS HERE,'\n", 3)), Some(EnglishCode::Ueb));
	}

	#[test]
	fn a_number_after_a_letter_is_not_ble() {
		assert_eq!(code_of(&pages("SEE E#4A & F#1JJJ\n", 20)), None);
	}

	#[test]
	fn a_few_signs_either_way_say_nothing() {
		assert_eq!(code_of(&pages("6! /ORE \"<P#E\">\n", 1)), None);
		assert_eq!(code_of(&pages(",HELLO WORLD\n", 50)), None);
	}

	#[test]
	fn a_book_mostly_in_one_code_with_a_few_of_the_other_s_signs_is_in_the_first() {
		let mut ascii = ",SEE \"<P#E\"> & \"<P#F\">\n".repeat(10);
		ascii.push_str("6! /ORE\n");
		assert_eq!(code_of(&pages(&ascii, 1)), Some(EnglishCode::Ueb));
	}
}

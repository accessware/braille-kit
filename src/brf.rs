//! Braille Ready Files: braille ASCII, wrapped to an embosser's line length, with a form feed after each page.

use crate::{
	Page,
	ascii::{BrailleAscii, NationalAscii, decode},
	cell::{BLANK, is_cell},
	layout::Layout,
};

/// A BRF's pages, as rows of Unicode braille, from its text.
///
/// A page ends with a form feed, and an embosser's last one often leaves an empty page after it, which is dropped. Rows end with a line feed, a carriage return and a line feed, or, in older files, a carriage return alone. The file ends at a Ctrl+Z, if it has one: DOS programs ended files with one, and CP/M ones padded their last record with them.
///
/// Each character is read with [`BrailleAscii::read`].
#[must_use]
pub fn pages(text: &str, braille_ascii: &BrailleAscii) -> Vec<Page> {
	let characters: Vec<char> = text.chars().take_while(|&character| character != END_OF_FILE).collect();
	let mut text = String::with_capacity(characters.len());
	for (index, &character) in characters.iter().enumerate() {
		match character {
			'\r' if characters.get(index + 1) == Some(&'\n') => {}
			'\r' => text.push('\n'),
			'\n' | '\x0c' => text.push(character),
			_ => text.push(braille_ascii.read(character)),
		}
	}
	let mut pages: Vec<Page> = text.split('\x0c').map(|page| page.lines().map(str::to_owned).collect()).collect();
	while pages.len() > 1 && pages.last().is_some_and(|page| page.iter().all(|row| is_blank(row))) {
		pages.pop();
	}
	pages
}

/// The end-of-file mark of DOS and CP/M, Ctrl+Z, which stands for nothing in braille ASCII.
const END_OF_FILE: char = '\x1a';

/// Whether `bytes` could be a BRF: text with no more than one control character in a hundred, other than the line ends, form feeds, and tabs a BRF has, up to a Ctrl+Z if it has one.
///
/// It tells a braille file from another program's file with the same extension, as programs other than braille translators have used `.brl`. Bytes outside ASCII are let through, as some countries' braille ASCII uses them, and so is Unicode braille.
#[must_use]
pub fn is_braille_ascii(bytes: &[u8]) -> bool {
	let bytes = bytes.split(|&byte| char::from(byte) == END_OF_FILE).next().unwrap_or_default();
	let controls =
		bytes.iter().filter(|&&byte| byte < 0x20 && !matches!(byte, b'\t' | b'\n' | 0x0b | 0x0c | b'\r')).count();
	!bytes.is_empty() && controls * 100 <= bytes.len()
}

/// A BRF's pages from its bytes, decoded with [`decode`].
#[must_use]
pub fn read(bytes: &[u8], braille_ascii: &BrailleAscii) -> Vec<Page> {
	pages(&decode(bytes), braille_ascii)
}

/// A BRF read in the braille ASCII it was most likely written in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reading {
	/// The pages.
	pub pages: Vec<Page>,
	/// The national braille ASCII the file was read in, or `None` for the one the caller gave.
	pub national: Option<&'static NationalAscii>,
}

/// How many cells of a file's paragraphs are back-translated to judge its braille ASCII by: enough for a few hundred words, skipping the title pages at the start.
const SAMPLE_CELLS: usize = 6000;

/// Reads a BRF in the braille ASCII it was most likely written in.
///
/// Countries don't all write braille ASCII one way. DAISY Pipeline, for one, writes Norwegian, Swedish, Danish, Spanish, and Italian files with other tables than the one liblouis displays braille with. So a file is read with `braille_ascii`, usually the one of the table it is back-translated with (see [`crate::Tables::braille_ascii`]), and with each [`NationalAscii`] of `language`, a primary language subtag such as `no`. The likeliest wins, and `braille_ascii` wins when none is likelier.
///
/// A reading is likelier when it leaves fewer characters unread, then fewer characters outside ASCII that aren't letters, which a file read in the wrong code page is full of. Then a sample of each reading is back-translated with `back_translate`, which takes a paragraph of Unicode braille and gives its print, and the reading with more words that read as words wins.
#[must_use]
pub fn read_likeliest(
	bytes: &[u8],
	braille_ascii: &BrailleAscii,
	language: &str,
	back_translate: impl Fn(&str) -> String,
) -> Reading {
	let others: Vec<&'static NationalAscii> = NationalAscii::for_language(language).collect();
	if others.is_empty() {
		return Reading { pages: read(bytes, braille_ascii), national: None };
	}
	let candidate = |text: &str, ascii: &BrailleAscii| {
		let pages = pages(text, ascii);
		(Likeness::of(text, &pages, &back_translate), pages)
	};
	let (mut best, pages) = candidate(&decode(bytes), braille_ascii);
	let mut reading = Reading { pages, national: None };
	for national in others {
		let (likeness, pages) = candidate(&national.decode(bytes), &national.braille_ascii());
		if likeness.is_likelier_than(&best) {
			best = likeness;
			reading = Reading { pages, national: Some(national) };
		}
	}
	reading
}

/// How likely a braille ASCII is the one a file was written in.
struct Likeness {
	/// Characters it has no cell for, which the right one has none of.
	unread: usize,
	/// Characters outside ASCII that aren't letters, which a file read in the wrong code page is full of, as Danish æ read in Windows-1252 is ‘.
	odd: usize,
	/// Of a sample of the file's words, how many read as words, and how many there are.
	like_words: u64,
	words: u64,
}

impl Likeness {
	fn of(text: &str, pages: &[Page], back_translate: &impl Fn(&str) -> String) -> Self {
		let unread =
			pages.iter().flatten().flat_map(|row| row.chars()).filter(|&character| !is_cell(character)).count();
		let odd = text
			.chars()
			.filter(|&character| !character.is_ascii() && !character.is_alphabetic() && !is_cell(character))
			.count();
		let (like_words, words) = word_likeness(&Layout::of(pages, true), back_translate);
		Self { unread, odd, like_words, words }
	}

	/// Fewer characters left unread, then fewer odd ones, and then more words reading as words out of all of them, compared without dividing.
	fn is_likelier_than(&self, other: &Self) -> bool {
		(self.unread, self.odd) < (other.unread, other.odd)
			|| ((self.unread, self.odd) == (other.unread, other.odd)
				&& u128::from(self.like_words) * u128::from(other.words)
					> u128::from(other.like_words) * u128::from(self.words))
	}
}

/// Of a sample of the file's words, how many read as words, and how many there are. A wrong braille ASCII turns letters into digits and signs, and leaves cells the table has no print for.
fn word_likeness(layout: &Layout, back_translate: &impl Fn(&str) -> String) -> (u64, u64) {
	let mut cells = 0;
	let mut sample: Vec<String> = Vec::new();
	for paragraph in layout.paragraphs.iter().skip(layout.paragraphs.len() / 10) {
		if cells >= SAMPLE_CELLS {
			break;
		}
		// A paragraph is cut at a blank cell where the sample is full, as a file that never indents one is a single paragraph.
		let room = SAMPLE_CELLS - cells;
		let paragraph: Vec<char> = paragraph.chars().collect();
		let end = if paragraph.len() > room {
			paragraph[..room].iter().rposition(|&cell| cell == BLANK).unwrap_or(room)
		} else {
			paragraph.len()
		};
		cells += paragraph.len();
		sample.push(paragraph[..end].iter().collect());
	}
	sample
		.iter()
		.map(|paragraph| words_like_words(&back_translate(paragraph)))
		.fold((0, 0), |a, b| (a.0 + b.0, a.1 + b.1))
}

/// A word reads as one when, without the punctuation around it, it is letters, perhaps with an apostrophe or a hyphen, or a number. Signs such as `*` or `|` stuck to a word aren't punctuation, as a capital sign read in the wrong braille ASCII is.
fn words_like_words(text: &str) -> (u64, u64) {
	// Only what opens a word comes before it, so a capital sign read as a full stop, ".servicio", isn't a word.
	let opening = |character: char| "\"'([«„“‘‚¡¿–—…-".contains(character);
	let closing = |character: char| ".,;:!?\"')]»“”’–—…-/".contains(character);
	let mut like = 0;
	let mut all = 0;
	for word in text.split_whitespace() {
		if word.chars().all(|character| opening(character) || closing(character)) {
			continue;
		}
		let core = word.trim_start_matches(opening).trim_end_matches(closing);
		all += 1;
		let letters = !core.is_empty()
			&& core.chars().all(|character| character.is_alphabetic() || matches!(character, '\'' | '’' | '-'));
		let number = !core.is_empty()
			&& core.chars().all(|character| character.is_ascii_digit() || matches!(character, '.' | ',' | ':' | '-'));
		if letters || number {
			like += 1;
		}
	}
	(like, all)
}

fn is_blank(row: &str) -> bool {
	row.chars().all(|character| character == BLANK || character == ' ')
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn splits_pages_at_form_feeds_and_drops_the_empty_last_one() {
		let pages = read(b"AB\r\nC\x0cD\r\n\x0c", &BrailleAscii::north_american());
		assert_eq!(pages, [vec!["⠁⠃".to_owned(), "⠉".to_owned()], vec!["⠙".to_owned()]]);
	}

	#[test]
	fn reads_rows_ended_by_a_carriage_return_alone() {
		let pages = read(b"A\rB\r", &BrailleAscii::north_american());
		assert_eq!(pages, [vec!["⠁".to_owned(), "⠃".to_owned()]]);
	}

	#[test]
	fn ends_the_file_at_a_ctrl_z() {
		let pages = read(b"AB\r\n\x0c\x1a\x1a\x1aJUNK", &BrailleAscii::north_american());
		assert_eq!(pages, [vec!["⠁⠃".to_owned()]]);
	}

	#[test]
	fn tells_braille_ascii_from_another_programs_file() {
		assert!(is_braille_ascii(b",! ,ORBIT ,R1D] #BJ\r\n\x0c\x1a\0\x01\x02"));
		assert!(is_braille_ascii("⠓⠊".as_bytes()));
		assert!(!is_braille_ascii(b"BRL\0\x01\x02\x03 v4 \x05\x06\x07\x08\x0e\x0f"));
		assert!(!is_braille_ascii(b""));
	}

	#[test]
	fn reads_unicode_braille_as_it_is() {
		let pages = read("⠓⠊".as_bytes(), &BrailleAscii::north_american());
		assert_eq!(pages, [vec!["⠓⠊".to_owned()]]);
	}

	#[test]
	fn counts_words_that_read_as_words() {
		assert_eq!(words_like_words("Hello, world. 1976 \"quoted\" .servicio x*y --"), (4, 6));
	}
}

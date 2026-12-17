//! Embossed braille rejoined into paragraphs: what a reader, or a back-translator, needs from pages that were wrapped to an embosser's line length and page height.

use std::{collections::HashMap, iter, mem};

use crate::{Page, cell::BLANK};

/// Dots 3 and 6, the hyphen, which a word broken across lines ends with.
const HYPHEN: char = '\u{2824}';

/// The number sign, dots 3456.
pub(crate) const NUMBER_SIGN: char = '\u{283c}';

/// A line indented this far is centered, as a heading is, rather than starting a paragraph.
const CENTERED_INDENT: usize = 4;

/// A centered first line repeated on this many pages is a running head.
const RUNNING_HEAD_PAGES: usize = 3;

/// The braille rejoined into paragraphs, and where in them each page begins.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Layout {
	/// The paragraphs, as Unicode braille, with a blank cell between words.
	pub paragraphs: Vec<String>,
	/// The paragraph and cell each page's first line starts at, or `None` for pages after the last text.
	pub page_starts: Vec<Option<(usize, usize)>>,
	/// The paragraphs the file says are headings. A BRF says nothing of the kind.
	pub headings: Vec<usize>,
}

/// How [`Layout::with`] reads embossed pages.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct Options {
	strip_running_heads: bool,
	line_width: Option<usize>,
}

impl Options {
	/// Running heads kept, and the line width measured from the pages.
	#[must_use]
	pub const fn new() -> Self {
		Self { strip_running_heads: false, line_width: None }
	}

	/// Whether to leave out a running head, a centered first line that repeats on several pages. Kept, it is a paragraph of its own.
	#[must_use]
	pub const fn strip_running_heads(mut self, strip: bool) -> Self {
		self.strip_running_heads = strip;
		self
	}

	/// The cells a line holds, when the file says, as a PEF's `cols` does. Otherwise it is measured from the lines, and a file of a page or so, which may have no full line, is taken to hold 40.
	#[must_use]
	pub const fn line_width(mut self, cells: usize) -> Self {
		self.line_width = Some(cells);
		self
	}
}

impl Layout {
	/// The pages laid out with [`Options`] that leave out running heads when `strip_running_heads` is on, and measure the line width.
	#[must_use]
	pub fn of(pages: &[Page], strip_running_heads: bool) -> Self {
		Self::with(pages, Options::new().strip_running_heads(strip_running_heads))
	}

	/// Embossed braille wraps paragraphs at the line length, marks a new paragraph by indenting it, centers headings, and breaks a word only at a hyphen it already has. Pages are padded with blank cells, and number themselves at the end of their first or last line.
	///
	/// [`Options`] say whether a running head is left out, and may give the line width.
	#[must_use]
	#[expect(clippy::too_many_lines, reason = "one pass over the lines, whose rules share its state")]
	pub fn with(pages: &[Page], options: Options) -> Self {
		// Each line's length before its page number is taken off, as the transcriber left room for the number.
		let lengths: Vec<Vec<usize>> = pages
			.iter()
			.map(|page| {
				page.iter().map(|line| line.replace(' ', "\u{2800}").trim_end_matches(BLANK).chars().count()).collect()
			})
			.collect();
		let width = options.line_width.unwrap_or_else(|| line_width(&lengths));
		let pages: Vec<Vec<String>> = pages.iter().map(page_lines).collect();
		let margin = left_margin(&pages);
		let listed: Vec<bool> =
			pages.iter().zip(&lengths).map(|(lines, lengths)| is_listed(lines, lengths, width, margin)).collect();
		let running_heads = if options.strip_running_heads { running_heads(&pages) } else { Vec::new() };
		let mut layout = Self::default();
		let mut current: Option<String> = None;
		// The open paragraph's length in cells, kept as it grows: counting it again for each line is quadratic in a book with no paragraph breaks.
		let mut current_cells = 0;
		let mut waiting_pages = Vec::new();
		let mut led_to_next = false;
		// Whether the last paragraph was a contents entry, and whether the open one started right after one.
		let mut after_entry = false;
		let mut opened_after_entry = false;
		let mut opened_at = 0;
		// The indent of the open entry's run-over lines, once it has one deeper than its first line.
		let mut run_over_at = None;
		// The indent and length of the open paragraph's last line, and whether it was the paragraph's first.
		let mut previous: Option<(usize, usize, bool)> = None;
		let is_running_head = |line_index: usize, line: &String| line_index == 0 && running_heads.contains(line);
		// The lines from one on, across pages, without running heads.
		let following = |page_index: usize, line_index: usize| {
			pages[page_index][line_index.min(pages[page_index].len())..].iter().chain(
				pages[page_index + 1..].iter().flat_map(|page| {
					page.iter().enumerate().filter(|(index, line)| !is_running_head(*index, line)).map(|(_, line)| line)
				}),
			)
		};
		for (page_index, lines) in pages.iter().enumerate() {
			layout.page_starts.push(None);
			waiting_pages.push(page_index);
			for (line_index, line) in lines.iter().enumerate() {
				if is_running_head(line_index, line) {
					continue;
				}
				let indent = indent_of(line);
				let content: String = line.chars().skip(indent).collect();
				if content.is_empty() || is_box_line(&content) {
					layout.finish(&mut current);
					run_over_at = None;
					after_entry = false;
					continue;
				}
				let guided = without_guide_dots(&content);
				#[expect(clippy::option_if_let_else, reason = "two arms read more plainly than two closures")]
				let (guided, led) = match without_page_number_gap(&guided) {
					Some(joined) => (joined, true),
					None => (guided.clone(), guided != content),
				};
				// A line of guide dots alone leads from an entry on the line before to its page number on the next.
				if guided.is_empty() {
					led_to_next = true;
					continue;
				}
				let content = guided;
				let after_dots = led_to_next;
				// A contents entry ends at its page number, after its guide dots. The next starts at the margin, as a paragraph's run-on line does, so it's told apart by the dots.
				let ends_entry = led || mem::take(&mut led_to_next);
				// Embossed braille wraps a line only where the next word doesn't fit, so a line with room left for it ended there on purpose, as a line of verse or a list's item does, whatever the indents.
				let first_word = content.chars().take_while(|&cell| cell != BLANK).count();
				let wraps = after_dots
					|| current.as_deref().is_some_and(ends_in_broken_word)
					|| previous.is_some_and(|(_, length, _)| length + 1 + first_word > width);
				// A paragraph's wrapped words go on further out, at the book's margin, so at the indent of its indented first line is the next paragraph. On a page laid out as a list, as an index, a recipe, or a poem is, an item starts at the margin and goes on further in. Elsewhere, a line two cells further in goes on an item that runs over: it stays further in, or comes back out after a short line.
				let wrapped_on = current.is_some()
					&& wraps
					&& previous.is_some_and(|(previous_indent, _, opened)| {
						// a paragraph on such a page is indented as anywhere else
						if listed[page_index] && opened_at == margin {
							indent > previous_indent || (indent == previous_indent && indent != margin && !opened)
						} else {
							indent < previous_indent
								|| (indent == previous_indent && (indent == margin || !opened))
								|| (indent == previous_indent + 2
									&& following(page_index, line_index + 1).next().is_some_and(|after| {
										let after_indent = indent_of(after);
										let after_word =
											after.chars().skip(after_indent).take_while(|&cell| cell != BLANK).count();
										// an item running over two lines or more stays further in, where a paragraph's words go back out
										after_word > 0
											&& (after_indent == indent
												|| (after_indent == previous_indent
													&& lengths[page_index][line_index] + 1 + after_word <= width))
									}))
						}
					});
				// A centered heading ends where it does on purpose, with room left for the next line's first word, where a paragraph indented as far, as a picture's description is, wraps. Contents entries are indented as far as a centered heading, and aren't one.
				let ends_on_purpose = following(page_index, line_index + 1).next().is_none_or(|next| {
					let next_word = next.chars().skip(indent_of(next)).take_while(|&cell| cell != BLANK).count();
					next_word == 0 || lengths[page_index][line_index] + 1 + next_word <= width
				});
				let standalone = (!wrapped_on && ends_on_purpose && indent >= CENTERED_INDENT && !after_entry)
					|| is_separator(&content);
				// An entry's run-on line is indented, where a paragraph's first line is, and ends the entry with its dots. It's indented less than the entry's first line, as one indented further is an entry under a heading.
				let runs_on = indent > 0
					&& indent < opened_at
					&& !standalone
					&& ends_entry
					&& current.is_some()
					&& opened_after_entry;
				// An entry whose first line has no page number can instead run over onto lines indented further, as poetry contents do: two cells beyond the deepest entry.
				let runs_over = current.is_some()
					&& opened_after_entry
					&& !standalone
					&& indent > opened_at
					&& run_over_at.map_or_else(
						|| entry_runs_over(following(page_index, line_index), opened_at),
						|at| at == indent,
					);
				if runs_over {
					run_over_at = Some(indent);
				}
				let breaks = !wrapped_on;
				if (breaks && !runs_on && !runs_over) || standalone {
					if current.is_some() {
						after_entry = false;
					}
					layout.finish(&mut current);
				}
				if current.is_none() {
					opened_after_entry = after_entry;
					opened_at = indent;
				}
				let paragraph_index = layout.paragraphs.len();
				let paragraph = current.get_or_insert_with(String::new);
				if paragraph.is_empty() {
					current_cells = 0;
				} else if !ends_in_broken_word(paragraph) {
					paragraph.push(BLANK);
					current_cells += 1;
				}
				let cell = current_cells;
				let opened = cell == 0;
				for page in mem::take(&mut waiting_pages) {
					layout.page_starts[page] = Some((paragraph_index, cell));
				}
				paragraph.push_str(&content);
				current_cells += content.chars().count();
				previous = Some((indent, lengths[page_index][line_index], opened));
				if standalone || ends_entry {
					layout.finish(&mut current);
					after_entry = ends_entry;
				}
				if current.is_none() {
					run_over_at = None;
				}
			}
		}
		layout.finish(&mut current);
		layout
	}

	/// Ends the open paragraph, if there is one.
	pub(crate) fn finish(&mut self, current: &mut Option<String>) {
		if let Some(paragraph) = current.take() {
			self.paragraphs.push(paragraph);
		}
	}
}

/// The guide dots of a contents page, a run of dot 5 cells between an entry and its page number, read as one space, as print's leaders are: three or more in a row, or two between spaces, are never text.
fn without_guide_dots(line: &str) -> String {
	let mut out = String::with_capacity(line.len());
	let mut cells = line.chars().peekable();
	while let Some(cell) = cells.next() {
		if cell != GUIDE_DOT {
			out.push(cell);
			continue;
		}
		let mut run = 1;
		while cells.next_if_eq(&GUIDE_DOT).is_some() {
			run += 1;
		}
		// An entry that nearly fills its line leaves room for only two, a pair with a space on either side.
		let alone = (out.is_empty() || out.ends_with(BLANK)) && cells.peek().is_none_or(|&next| next == BLANK);
		if run < 2 || (run == 2 && !alone) {
			out.extend(iter::repeat_n(GUIDE_DOT, run));
			continue;
		}
		while cells.next_if_eq(&BLANK).is_some() {}
		if !out.is_empty() && !out.ends_with(BLANK) && cells.peek().is_some() {
			out.push(BLANK);
		}
	}
	out.trim_end_matches(BLANK).to_string()
}

/// A contents entry with no room for guide dots ends its line in blank cells and its page number instead. Returns the line with them read as one space, as its guide dots would be.
fn without_page_number_gap(line: &str) -> Option<String> {
	let cells: Vec<char> = line.chars().collect();
	let token_start = cells.iter().rposition(|&cell| cell == BLANK)? + 1;
	let token = &cells[token_start..];
	let blanks = cells[..token_start].iter().rev().take_while(|&&cell| cell == BLANK).count();
	let is_page_number = token.len() <= 6
		&& token.first() == Some(&NUMBER_SIGN)
		&& token.last().is_some_and(|&cell| is_digit_cell(cell));
	(is_page_number && blanks >= 3 && blanks < token_start).then(|| {
		let mut joined: String = cells[..token_start - blanks].iter().collect();
		joined.push(BLANK);
		joined.extend(token);
		joined
	})
}

/// Whether a page is laid out as a list rather than in paragraphs: an index, a recipe, or a poem starts each item at the margin and runs it over further in, where a paragraph is indented and goes on at the margin. Such a page has a few items that end with room to spare and are followed by another at the margin, more of them than paragraphs that do and are followed by an indented one, and an item that runs over. A page that never indents a line, as DAISY Pipeline writes them, is in paragraphs.
fn is_listed(lines: &[String], lengths: &[usize], width: usize, margin: usize) -> bool {
	// a page's footnotes alone, a list of their own, don't make it one
	const FEW_ITEMS: usize = 3;
	let first_word = |line: &str| line.chars().skip(indent_of(line)).take_while(|&cell| cell != BLANK).count();
	let (mut items, mut paragraphs, mut run_overs) = (0, 0, 0);
	for index in 0..lines.len().saturating_sub(1) {
		let (line, next) = (&lines[index], &lines[index + 1]);
		if line.is_empty() || next.is_empty() || indent_of(line) != margin {
			continue;
		}
		let room = lengths[index] + 1 + first_word(next) <= width;
		let deeper = indent_of(next) > margin;
		match (room, deeper) {
			(true, false) => items += 1,
			(true, true) => paragraphs += 1,
			(false, true)
				if lines.get(index + 2).is_some_and(|after| !after.is_empty() && indent_of(after) == margin) =>
			{
				run_overs += 1;
			}
			_ => {}
		}
	}
	run_overs > 0 && items >= FEW_ITEMS && items > paragraphs
}

/// The indent a book's lines go on at: none, or the cell or so some leave blank down the left of every line. It's the least that a good share of its lines have, as a title page's lines can start at the edge.
fn left_margin(pages: &[Vec<String>]) -> usize {
	let indents: Vec<usize> =
		pages.iter().flatten().filter(|line| !line.is_empty()).map(|line| indent_of(line)).collect();
	let mut counts: HashMap<usize, usize> = HashMap::new();
	for &indent in &indents {
		*counts.entry(indent).or_default() += 1;
	}
	counts
		.into_iter()
		.filter(|&(_, count)| count * 20 >= indents.len())
		.map(|(indent, _)| indent)
		.min()
		.unwrap_or_default()
}

/// How many cells the file's lines hold: about as long as its longest, leaving out the odd one a transcriber ran past the margin. A file of a page or so, such as a title page, may have no line that long, and is taken to hold the 40 most braille is embossed with.
fn line_width(lengths: &[Vec<usize>]) -> usize {
	const FEW_LINES: usize = 200;
	const COMMON_WIDTH: usize = 40;
	let mut lengths: Vec<usize> = lengths.iter().flatten().copied().filter(|&length| length > 0).collect();
	lengths.sort_unstable();
	let width = lengths.get(lengths.len() * 199 / 200).copied().unwrap_or_default();
	if lengths.len() < FEW_LINES { width.max(COMMON_WIDTH) } else { width }
}

fn indent_of(line: &str) -> usize {
	line.chars().take_while(|&character| character == BLANK).count()
}

/// Whether the lines from here run an unfinished contents entry over rather than start entries under it as a heading: they stay at one indent deeper than the entry's until one ends in guide dots, and the line after that comes back out to the entry's indent or less.
fn entry_runs_over<'a>(mut lines: impl Iterator<Item = &'a String>, entry_indent: usize) -> bool {
	let Some(first) = lines.next() else { return false };
	let indent = indent_of(first);
	let mut line = first;
	// An entry runs over a few lines at most, and a page of text at one indent mustn't be scanned again for each of its lines.
	for _ in 0..8 {
		let content: String = line.chars().skip(indent).collect();
		if content.is_empty() || is_box_line(&content) {
			return false;
		}
		let led = without_guide_dots(&content) != content || without_page_number_gap(&content).is_some();
		let next = lines.next();
		if led {
			return next.is_none_or(|next| next.is_empty() || indent_of(next) <= entry_indent);
		}
		match next {
			Some(next) if indent_of(next) == indent => line = next,
			_ => return false,
		}
	}
	false
}

/// Dot 5, which guide dots are made of.
const GUIDE_DOT: char = '\u{2810}';

/// A line ends in a word broken at its hyphen when its last cell is the hyphen and it isn't a dash. UEB and German write a dash as ⠠⠤, and most codes as ⠤⠤. French and Italian write one as ⠸⠤, and Polish and Czech as ⠤, standing as a word of their own: French ⠃⠸⠤ is "belle-" broken. A word that starts with a hyphen too, as a page number written "-15-" does, isn't broken either. The next line goes on a broken word, so no space joins them.
fn ends_in_broken_word(line: &str) -> bool {
	let word: Vec<char> = line.chars().rev().take_while(|&cell| cell != BLANK).collect();
	match word.as_slice() {
		[HYPHEN] | [HYPHEN, HYPHEN | '\u{2820}', ..] | [HYPHEN, '\u{2838}'] | [HYPHEN, .., HYPHEN] => false,
		[HYPHEN, ..] => true,
		_ => false,
	}
}

/// A page's lines without the blank cells padding them, their page numbers, or the blank lines at the page's end.
fn page_lines(page: &Page) -> Vec<String> {
	let mut lines: Vec<String> =
		page.iter().map(|line| line.replace(' ', "\u{2800}").trim_end_matches(BLANK).to_string()).collect();
	let last = lines.iter().rposition(|line| !line.is_empty()).unwrap_or_default();
	for index in [0, last] {
		if let Some(line) = lines.get_mut(index) {
			*line = without_page_number(line);
		}
	}
	while lines.last().is_some_and(String::is_empty) {
		lines.pop();
	}
	lines
}

/// A braille page number ends a line after a run of blank cells, or stands alone on it: a number sign and digits, perhaps after a letter for a continuation page, as in ⠁⠼⠁.
pub(crate) fn without_page_number(line: &str) -> String {
	let cells: Vec<char> = line.chars().collect();
	let token_start = cells.iter().rposition(|&cell| cell == BLANK).map_or(0, |index| index + 1);
	let token = &cells[token_start..];
	let blanks = cells[..token_start].iter().rev().take_while(|&&cell| cell == BLANK).count();
	let is_page_number =
		token.len() <= 6 && token.contains(&NUMBER_SIGN) && token.last().is_some_and(|&cell| is_digit_cell(cell));
	if is_page_number && token_start > 0 && (blanks >= 3 || blanks == token_start) {
		cells[..token_start - blanks].iter().collect()
	} else {
		line.to_string()
	}
}

/// The cells of the letters a to j, which are the digits after a number sign.
pub(crate) const fn is_digit_cell(cell: char) -> bool {
	matches!(
		cell,
		'\u{2801}'
			| '\u{2803}'
			| '\u{2809}'
			| '\u{2819}'
			| '\u{2811}'
			| '\u{280b}'
			| '\u{281b}'
			| '\u{2813}'
			| '\u{280a}'
			| '\u{281a}'
	)
}

/// A line of dots 2356 above a box, as print draws around a sidebar, or of dots 1245 below one. It is formatting, not text, so it only ends the paragraph before it.
fn is_box_line(content: &str) -> bool {
	content.chars().count() >= 6
		&& ['\u{2836}', '\u{281b}'].iter().any(|&cell| content.chars().all(|character| character == cell))
}

/// A line of hyphens or colons marks where a print page turns, and belongs to neither paragraph around it.
fn is_separator(content: &str) -> bool {
	content.chars().take_while(|&cell| cell == HYPHEN || cell == '\u{2812}').count() >= 6
}

/// Centered first lines that repeat on enough pages to be a running head rather than text. A line at the margin that opens several pages is text, as a speaker's name in a play is.
fn running_heads(pages: &[Vec<String>]) -> Vec<String> {
	let mut counts: HashMap<&str, usize> = HashMap::new();
	for first in pages
		.iter()
		.filter_map(|page| page.first())
		.filter(|line| !line.is_empty() && indent_of(line) >= CENTERED_INDENT)
	{
		*counts.entry(first.as_str()).or_default() += 1;
	}
	counts.into_iter().filter(|&(_, count)| count >= RUNNING_HEAD_PAGES).map(|(line, _)| line.to_string()).collect()
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::cell::north_american_cell;

	fn cells(ascii: &str) -> String {
		ascii.chars().map(|character| north_american_cell(character).unwrap_or(character)).collect()
	}

	fn layout(pages: &[&[&str]], strip_running_heads: bool) -> Layout {
		let pages: Vec<Page> = pages.iter().map(|page| page.iter().map(|line| cells(line)).collect()).collect();
		Layout::of(&pages, strip_running_heads)
	}

	#[test]
	fn joins_wrapped_lines_and_words_broken_at_a_hyphen() {
		let layout = layout(&[&["  SELF-", "3TA9$ BOOK ) ! SAME DEGREE ( LOVE & C>E", "R1D]"]], true);
		assert_eq!(layout.paragraphs, [cells("SELF-3TA9$ BOOK ) ! SAME DEGREE ( LOVE & C>E R1D]")]);
	}

	/// A full line ending in a dash wrapped before the next word, which keeps its space.
	#[test]
	fn a_dash_ending_a_line_is_no_broken_word() {
		let french = layout(&[&["  ,! PARIS APP>T#ENTS PAUVRES OU GAIS _-", "SONT HO/ILES"]], true);
		assert_eq!(french.paragraphs, [cells(",! PARIS APP>T#ENTS PAUVRES OU GAIS _- SONT HO/ILES")]);
		let polish = layout(&[&["  A GDY WRO#ILI DO DOMU NAD WIECZOREM -", "BYLO JUZ CIEMNO"]], true);
		assert_eq!(polish.paragraphs, [cells("A GDY WRO#ILI DO DOMU NAD WIECZOREM - BYLO JUZ CIEMNO")]);
		let belle = layout(&[&["  ,ELLE ALLA VOIR SA SOEUR ET SA B_-", "S]"]], true);
		assert_eq!(
			belle.paragraphs,
			[cells(",ELLE ALLA VOIR SA SOEUR ET SA B_-S]")],
			"French belle- broken at its hyphen"
		);
	}

	/// A Christmas Carol from the Internet Archive writes its print page numbers as lines of their own.
	#[test]
	fn a_page_number_between_hyphens_is_no_broken_word() {
		let layout = layout(&[&["  -#AE-", "8,NO?+6\"", "  ,! G\\D SPIRIT"]], true);
		assert!(
			layout.paragraphs.iter().all(|paragraph| !paragraph.starts_with(&cells("-#AE-8"))),
			"{:?}",
			layout.paragraphs
		);
	}

	#[test]
	fn reads_guide_dots_as_one_space() {
		let contents = layout(
			&[&[
				"  ,HOT ,COCOA \"\"\"\"\"\"\"\"\"\"\"\" #DF",
				"  ,A LONG ,T\\LE",
				"\"\"\"\"\"\"\"\"\"\"\"\"\"\"\"\"\"\"\"\"",
				"#DG",
			]],
			true,
		);
		assert_eq!(contents.paragraphs, [cells(",HOT ,COCOA #DF"), cells(",A LONG ,T\\LE #DG")]);
		let nearly_full = layout(&[&["  ,SALADS & ,SALAD ,DRESS+S \"\" #BFA", "  ,WORD\"\"S"]], true);
		assert_eq!(nearly_full.paragraphs, [cells(",SALADS & ,SALAD ,DRESS+S #BFA"), cells(",WORD\"\"S")]);
	}

	/// A contents page starts each entry at the margin and indents its run-on lines, the other way round from paragraphs, so an entry ends at its page number.
	#[test]
	fn ends_a_contents_entry_after_its_guide_dots() {
		let contents = layout(
			&[&[
				",,TABLE ,,SERVICE & ,,ETIQUETTE \"\"\"\" #CA",
				",,BEV]AGES \"\"\"\"\"\"\"\"\"\"\"\"\"\"\" #DD",
				",A LONG ,T\\LE",
				"\"\"\"\"\"\"\"\"\"\"\"\"\"\"\"\"\"\"\"\"",
				"#DG",
				",SUMM>Y \"\"\"\"\"\"\"\"\" #DH",
				"    ,EQUIVAL5T ,WEI<TS &",
				"  ,MEASURES \"\"\"\"\"\"\"\" #A",
				",,M1L ,,PLANN+3",
				"    ,M1L ,PLANN+ \"\"\"\"\"\" #AA",
				"  ,AN INDENT$ ,P>AGRAPH",
			]],
			true,
		);
		assert_eq!(
			contents.paragraphs,
			[
				cells(",,TABLE ,,SERVICE & ,,ETIQUETTE #CA"),
				cells(",,BEV]AGES #DD"),
				cells(",A LONG ,T\\LE #DG"),
				cells(",SUMM>Y #DH"),
				cells(",EQUIVAL5T ,WEI<TS & ,MEASURES #A"),
				cells(",,M1L ,,PLANN+3"),
				cells(",M1L ,PLANN+ #AA"),
				cells(",AN INDENT$ ,P>AGRAPH")
			]
		);
	}

	/// Poetry contents run an entry over onto lines indented two cells beyond the deepest entry, as in this collection from NLS, where the entry's first line has no page number, unlike a heading's entries under it.
	#[test]
	fn runs_a_contents_entry_over_onto_deeper_lines() {
		let contents = layout(
			&[&[
				"  XXX4 ,FI% @& ,WILDLIFE \"\"\"\"\"\" #BFB",
				"  XXXI4 ,D\\BLE ,VIEW ( !",
				"    ,ADIRONDACKS Z ,REFLECT$ OV]",
				"    ,P>K \"\"\"\"\"\"\"\"\"\"\" #BFD",
				"  XXXII4 ,! ,VALKYRIE \"\"\"\"\"\" #BFE",
				",! ,ABSURD ,MAN ,SUITE \"\"\"\"\"\" #BFF",
				"  ,AUGU/9IAN \"\"\"\"\"\"\"\"\"\" #BFG",
				",,P>T ,,TWO",
				"  ,A ,P\\M \"\"\"\"\"\"\"\"\"\"\"\" #BFH",
				"  ,ANO!R ,P\\M \"\"\"\"\"\"\"\" #BFI",
			]],
			true,
		);
		assert_eq!(
			contents.paragraphs,
			[
				cells("XXX4 ,FI% @& ,WILDLIFE #BFB"),
				cells("XXXI4 ,D\\BLE ,VIEW ( ! ,ADIRONDACKS Z ,REFLECT$ OV] ,P>K #BFD"),
				cells("XXXII4 ,! ,VALKYRIE #BFE"),
				cells(",! ,ABSURD ,MAN ,SUITE #BFF"),
				cells(",AUGU/9IAN #BFG"),
				cells(",,P>T ,,TWO"),
				cells(",A ,P\\M #BFH"),
				cells(",ANO!R ,P\\M #BFI"),
			]
		);
	}

	/// An entry that leaves no room for guide dots ends in blank cells and its page number, as in this anthology from NLS.
	#[test]
	fn ends_a_contents_entry_at_a_page_number_after_blank_cells() {
		let contents = layout(
			&[&[
				"        ,,,\"P I3 LOVE & C>E,' \"\"\"\" #AB",
				".1,UNSPOOL+ ,NICOLE ,LEE ,S*RO$]   #AB",
				".7,ROSA%>ON ,T1*ES ,ME TO ,BR1!3",
				"  ,ON ,ANIMALS1 ,4ABILITIES1 &",
				"  ,9TIMACIES.' ,ADA ,HUBRIG \"\"\"\"\"\" #BG",
				".7,! ,LA/ ,WALK.' ,MELISSA ,HUNG   #CI",
				".7,! ,5D \"\"\"\"\"\"\"\"\"\"\"\"\"\"\"\"\"\"\" #EA",
			]],
			true,
		);
		assert_eq!(
			contents.paragraphs,
			[
				cells(",,,\"P I3 LOVE & C>E,' #AB"),
				cells(".1,UNSPOOL+ ,NICOLE ,LEE ,S*RO$] #AB"),
				cells(".7,ROSA%>ON ,T1*ES ,ME TO ,BR1!3 ,ON ,ANIMALS1 ,4ABILITIES1 & ,9TIMACIES.' ,ADA ,HUBRIG #BG"),
				cells(".7,! ,LA/ ,WALK.' ,MELISSA ,HUNG #CI"),
				cells(".7,! ,5D #EA"),
			]
		);
	}

	#[test]
	fn keeps_the_space_after_a_dash_that_ends_a_line() {
		let layout = layout(
			&[&["  ,! HAIR ,- ,BOBI'S THICK1 %9Y COAT,-", ",CAN'T ,TOM $ITS ! L;GE/ LIV+ DOG M]E--", "?AN ANY O!R4"]],
			true,
		);
		assert_eq!(
			layout.paragraphs,
			[cells(",! HAIR ,- ,BOBI'S THICK1 %9Y COAT,- ,CAN'T ,TOM $ITS ! L;GE/ LIV+ DOG M]E-- ?AN ANY O!R4")]
		);
	}

	#[test]
	fn starts_a_paragraph_at_an_indent_or_a_blank_line() {
		let layout = layout(&[&["  ,WE WANT TO IMBUE ? BOOK ) ! SAME", "DEGREE4", "  ?REE", "", "F\\R"]], true);
		assert_eq!(
			layout.paragraphs,
			[cells(",WE WANT TO IMBUE ? BOOK ) ! SAME DEGREE4"), cells("?REE"), cells("F\\R")]
		);
	}

	/// Embossed braille wraps a line only where the next word doesn't fit, so a line with room left for it ends there on purpose, whatever the indents: as each line of a poem does, here from a collection from NLS, which runs a long line over two cells further in.
	#[test]
	fn keeps_a_line_that_ends_on_purpose() {
		let layout = layout(
			&[&[
				",E S (T5 \"O HAS TO MAKE A S.D",
				"( T]RIBLE PA9 Z ?\\< 9 B.D.S WOODS",
				"\"O'S C&LELIT D9N] AT ,ELEV5 ,MADISON",
				"  ,P>K",
				") XS :ITE L95S SAD Z MILK & SILV]W>E",
			]],
			true,
		);
		assert_eq!(
			layout.paragraphs,
			[
				cells(",E S (T5 \"O HAS TO MAKE A S.D"),
				cells("( T]RIBLE PA9 Z ?\\< 9 B.D.S WOODS"),
				cells("\"O'S C&LELIT D9N] AT ,ELEV5 ,MADISON ,P>K"),
				cells(") XS :ITE L95S SAD Z MILK & SILV]W>E"),
			]
		);
	}

	/// A paragraph whose last line has no room for the next paragraph's first word still ends there: the next one starts at the indent of its first line, where its own words would go on at the margin, as in this novel from NLS.
	#[test]
	fn starts_a_paragraph_after_one_whose_last_line_is_full() {
		let layout = layout(
			&[&[
				"  8,NO4 ,X'S N L X'S .18 W$D+1 ,$DIE40",
				"  8,! 9VITA;N SAYS .1:ITE .1TIE1",
				",CECILIA40",
				"  8,X'S .1,S+APORE1 ,$DIE1 & NO \"O \"!",
			]],
			true,
		);
		assert_eq!(
			layout.paragraphs,
			[
				cells("8,NO4 ,X'S N L X'S .18 W$D+1 ,$DIE40"),
				cells("8,! 9VITA;N SAYS .1:ITE .1TIE1 ,CECILIA40"),
				cells("8,X'S .1,S+APORE1 ,$DIE1 & NO \"O \"!"),
			]
		);
	}

	/// A book can leave a cell blank down the left of every line, so a paragraph's wrapped lines are indented as well: it's still told by its first line being indented further, as in this book from NLS.
	#[test]
	fn reads_a_paragraph_whose_lines_are_all_indented() {
		let layout = layout(
			&[&[
				"   ,S =A FEW \"DS WE _H BE5 CAT*+ UP 9",
				" E>LY-MORN+ 3V]S,N :ILE SITT+ 2S ! POOL",
				" (! ,$ISON ,WA?ALL ,HOTEL 9 ,JACKSON1",
				"   ,MISSISSIPPI4",
			]],
			true,
		);
		assert_eq!(
			layout.paragraphs,
			[
				cells(
					",S =A FEW \"DS WE _H BE5 CAT*+ UP 9 E>LY-MORN+ 3V]S,N :ILE SITT+ 2S ! POOL (! ,$ISON ,WA?ALL ,HOTEL 9 ,JACKSON1"
				),
				cells(",MISSISSIPPI4"),
			]
		);
	}

	/// A sidebar is boxed in by a line of dots 2356 above it and one of dots 1245 below, which are only formatting, as in this cookbook from NLS.
	#[test]
	fn reads_a_box_without_its_box_lines() {
		let layout = layout(
			&[&[
				"  ,LEONEL'S NEI<BORS SD X BE/3 ? OLD DOG",
				"DID .1\"S?+ \"R4",
				"",
				"7777777777777777777777777777777777777777",
				"^7,FATTY ,ACIDS ,HELP ,HAIR ,GR[3^' ,F !",
				"F/ MO;T WE MET ,BOBI1 \"O ?+ T /RUCK U 0",
				"GGGGGGGGGGGGGGGGGGGGGGGGGGGGGGGGGGGGGGGG",
				"  ,WE WANT TO IMBUE ? BOOK ) ! SAME",
			]],
			true,
		);
		assert_eq!(
			layout.paragraphs,
			[
				cells(",LEONEL'S NEI<BORS SD X BE/3 ? OLD DOG DID .1\"S?+ \"R4"),
				cells("^7,FATTY ,ACIDS ,HELP ,HAIR ,GR[3^' ,F ! F/ MO;T WE MET ,BOBI1 \"O ?+ T /RUCK U 0"),
				cells(",WE WANT TO IMBUE ? BOOK ) ! SAME"),
			]
		);
	}

	#[test]
	fn keeps_a_centered_heading_apart_from_the_text_after_it() {
		let layout = layout(&[&["          ,! ,ORBIT", ",! ,ORBIT IS"]], true);
		assert_eq!(layout.paragraphs, [cells(",! ,ORBIT"), cells(",! ,ORBIT IS")]);
	}

	#[test]
	fn drops_page_numbers_and_padding() {
		let layout = layout(
			&[&[
				"                                      #A",
				"  ,LEONEL'S NEI<BORS SD X BE/3 ? OLD DOG  ",
				"_H BE5       #A#B",
				"",
				"",
			]],
			true,
		);
		assert_eq!(layout.paragraphs, [cells(",LEONEL'S NEI<BORS SD X BE/3 ? OLD DOG _H BE5")]);
	}

	/// A continuation page numbers itself with a letter before the number, as in ⠁⠼⠁.
	#[test]
	fn drops_a_continuation_page_number() {
		assert_eq!(without_page_number(&cells("SERVICES HAVE SOME       A#A")), cells("SERVICES HAVE SOME"));
		assert_eq!(without_page_number(&cells("IN #ABC YE>S")), cells("IN #ABC YE>S"));
	}

	#[test]
	fn drops_a_running_head_only_when_asked() {
		let pages: &[&[&str]] = &[
			&["  ,WE WANT TO IMBUE ? BOOK ) ! SAME"],
			&["                ,H", "DEGREE ( LOVE & C>E ! ,=\"E ,PETS WE'VE"],
			&["                ,H", "DESCRIB$ 5JOY$ \"?\\T _! L;G LIVES4 ,\"? A"],
			&["                ,H", "J\\RNEY4"],
		];
		assert_eq!(
			layout(pages, true).paragraphs,
			[cells(
				",WE WANT TO IMBUE ? BOOK ) ! SAME DEGREE ( LOVE & C>E ! ,=\"E ,PETS WE'VE DESCRIB$ 5JOY$ \"?\\T _! L;G LIVES4 ,\"? A J\\RNEY4"
			)]
		);
		// Kept, a running head is a line of its own, which the text below it doesn't wrap onto.
		assert_eq!(
			layout(pages, false).paragraphs,
			[
				cells(",WE WANT TO IMBUE ? BOOK ) ! SAME"),
				cells(",H"),
				cells("DEGREE ( LOVE & C>E ! ,=\"E ,PETS WE'VE"),
				cells(",H"),
				cells("DESCRIB$ 5JOY$ \"?\\T _! L;G LIVES4 ,\"? A"),
				cells(",H"),
				cells("J\\RNEY4"),
			]
		);
	}

	#[test]
	fn keeps_a_speakers_name_that_opens_several_pages() {
		let pages: &[&[&str]] = &[
			&["PROTHOE4", "  ,! GODS PROTECT Y1 _W HE>T6"],
			&["PROTHOE4", "  ,CLOSE Y EYES & RE/ A MO;T4"],
			&["PROTHOE4", "  ,I W /& BY Y SIDE4"],
		];
		assert_eq!(
			layout(pages, true).paragraphs.iter().filter(|paragraph| **paragraph == cells("PROTHOE4")).count(),
			3
		);
	}

	#[test]
	fn marks_pages_without_text_where_the_next_text_starts() {
		let layout = layout(&[&["  ,WE WANT TO IMBUE ? BOOK ) ! SAME"], &[], &["DEGREE4"], &[]], true);
		assert_eq!(layout.page_starts, [Some((0, 0)), Some((0, 34)), Some((0, 34)), None]);
	}

	#[test]
	fn joins_lines_wrapped_at_a_width_it_is_given() {
		let page: &[&str] = &[
			"  ,WE WANT TO IMBUE ? BOOK ) !",
			"SAME DEGREE ( LOVE & C>E ! ,=\"E",
			",PETS WE'VE DESCRIB$ 5JOY$ \"?\\T",
			"_! L;G LIVES4",
		];
		// Measured, a short file is taken to be 40 cells wide, so each line seems to stop early on purpose.
		assert_eq!(layout(&[page], true).paragraphs.len(), 4);
		let pages: Vec<Page> = vec![page.iter().map(|line| cells(line)).collect()];
		let layout = Layout::with(&pages, Options::new().line_width(32));
		assert_eq!(
			layout.paragraphs,
			[cells(
				",WE WANT TO IMBUE ? BOOK ) ! SAME DEGREE ( LOVE & C>E ! ,=\"E ,PETS WE'VE DESCRIB$ 5JOY$ \"?\\T _! L;G LIVES4"
			)]
		);
	}

	#[test]
	fn counts_a_word_broken_across_pages_without_a_space() {
		let layout = layout(&[&["  ,WE WANT TO IMBUE ? BOOK ) ! SAME DE-"], &["GREE ( LOVE4"], &["  ,NEXT4"]], true);
		assert_eq!(layout.paragraphs[0], cells(",WE WANT TO IMBUE ? BOOK ) ! SAME DE-GREE ( LOVE4"));
		assert_eq!(layout.page_starts, [Some((0, 0)), Some((0, 37)), Some((1, 0))]);
	}

	#[test]
	fn separates_a_print_page_line_from_the_text_around_it() {
		let layout = layout(&[&["  ONE", "-----------------------#BC", "TWO"]], true);
		assert_eq!(layout.paragraphs, [cells("ONE"), cells("-----------------------#BC"), cells("TWO")]);
	}
}

//! liblouis tables: what each says about itself, the table for a braille code, a table's source with its includes, and its braille ASCII.

use std::{
	cmp::Reverse,
	collections::HashMap,
	fs,
	path::{Path, PathBuf},
};

use crate::{
	Error, Result,
	ascii::{BrailleAscii, CellAscii, display_rules},
};

#[cfg(feature = "embedded-tables")]
mod embedded;
mod scan;

/// A translation table, as it describes itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Table {
	file_name: String,
	display_name: String,
	metadata: Vec<(String, String)>,
}

impl Table {
	/// Its file name, such as `en-ueb-g2.ctb`, by which liblouis and louis-rs know it.
	#[must_use]
	pub fn file_name(&self) -> &str {
		&self.file_name
	}

	/// The name it gives itself for people, or its file name when it gives none.
	#[must_use]
	pub fn display_name(&self) -> &str {
		&self.display_name
	}

	/// The name with its file name after it, since tables with much the same name, such as two called "Slovak braille" and "Slovak Braille Table", can only be told apart by their files.
	#[must_use]
	pub fn label(&self) -> String {
		if self.display_name == self.file_name {
			self.file_name.clone()
		} else {
			format!("{} ({})", self.display_name, self.file_name)
		}
	}

	/// liblouis's `#+key: value` metadata, with lowercase keys, in the order the table gives it. Empty for a table that has none, such as `en-us-g2.ctb`.
	#[must_use]
	pub fn metadata(&self) -> &[(String, String)] {
		&self.metadata
	}

	/// The first value of the metadata key `key`, which is lowercase, such as `language`.
	#[must_use]
	pub fn get(&self, key: &str) -> Option<&str> {
		self.metadata.iter().find(|(known, _)| known == key).map(|(_, value)| value.as_str())
	}

	fn new(file_name: String, display_name: Option<String>, metadata: Vec<(String, String)>) -> Self {
		let display_name = display_name.unwrap_or_else(|| file_name.clone());
		Self { file_name, display_name, metadata }
	}
}

/// A braille code as an eBraille book names it: the language of its `xx-Brai` tag, and its `a11y:brailleSystem`, such as `UEB grade2` or `German grade1 comp8`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BrailleCode<'a> {
	/// A language tag, such as `en-Brai-US`.
	pub language: &'a str,
	/// The braille system, such as `UEB grade2`.
	pub system: &'a str,
	/// Six-dot or eight-dot braille, when the book says.
	pub cells: Option<u8>,
}

#[derive(Debug)]
enum Source {
	#[cfg(feature = "embedded-tables")]
	Embedded,
	Dir(PathBuf),
}

/// A set of liblouis tables: the ones packed into the library, or a liblouis tables folder.
#[derive(Debug)]
pub struct Tables {
	source: Source,
	/// The translation tables, sorted by display name without regard to case, then by file name.
	translation: Vec<Table>,
	/// Where each translation table is in `tables`, by file name.
	by_name: HashMap<String, usize>,
}

impl Tables {
	/// The liblouis tables packed into the library, from the liblouis release that `liblouis/README.md` names.
	#[cfg(feature = "embedded-tables")]
	#[must_use]
	pub fn embedded() -> &'static Self {
		embedded::tables()
	}

	/// The tables in a liblouis tables folder, such as Debian's `/usr/share/liblouis/tables`. Reads every translation table in it, to learn what it says about itself.
	///
	/// # Errors
	///
	/// Returns an error if the folder or one of its tables cannot be read.
	pub fn from_dir(dir: impl Into<PathBuf>) -> Result<Self> {
		let dir = dir.into();
		let io = |source| Error::Io { path: dir.clone(), source };
		let mut tables = Vec::new();
		for entry in fs::read_dir(&dir).map_err(io)? {
			let path = entry.map_err(io)?.path();
			let Some(name) = path.file_name().and_then(|name| name.to_str()) else { continue };
			if !scan::is_translation_table(name) || !path.is_file() {
				continue;
			}
			let bytes = fs::read(&path).map_err(|source| Error::Io { path: path.clone(), source })?;
			let source = String::from_utf8_lossy(&bytes);
			tables.push(Table::new(name.to_owned(), scan::display_name(&source), scan::metadata(&source)));
		}
		Ok(Self::new(Source::Dir(dir), tables))
	}

	fn new(source: Source, mut tables: Vec<Table>) -> Self {
		// Without regard to case, or the tables named only by a lowercase file name would all come after the named ones.
		tables.sort_by_cached_key(|table| (table.display_name.to_lowercase(), table.file_name.clone()));
		let by_name = tables.iter().enumerate().map(|(index, table)| (table.file_name.clone(), index)).collect();
		Self { source, translation: tables, by_name }
	}

	/// The translation tables a person can choose from, sorted by name: whole tables, not the `.cti` and `.uti` pieces they include, display tables, or hyphenation dictionaries.
	#[must_use]
	pub fn translation_tables(&self) -> &[Table] {
		&self.translation
	}

	/// The translation table with the file name `name`.
	#[must_use]
	pub fn table(&self, name: &str) -> Option<&Table> {
		self.by_name.get(name).map(|&index| &self.translation[index])
	}

	/// Whether there is a file named `name` among the tables, of any kind.
	#[must_use]
	pub fn contains(&self, name: &str) -> bool {
		match &self.source {
			#[cfg(feature = "embedded-tables")]
			Source::Embedded => embedded::contains(name),
			Source::Dir(dir) => is_plain_name(name) && dir.join(name).is_file(),
		}
	}

	/// The source of the file named `name`, as it is, with its `include` lines.
	///
	/// # Errors
	///
	/// Returns an error if there is no such file, or it cannot be read.
	pub fn source(&self, name: &str) -> Result<String> {
		match &self.source {
			#[cfg(feature = "embedded-tables")]
			Source::Embedded => embedded::source(name),
			Source::Dir(dir) => {
				if !is_plain_name(name) {
					return Err(Error::NoTable(name.to_owned()));
				}
				let path = dir.join(name);
				match fs::read(&path) {
					Ok(bytes) => Ok(String::from_utf8_lossy(&bytes).into_owned()),
					Err(error) if error.kind() == std::io::ErrorKind::NotFound => Err(Error::NoTable(name.to_owned())),
					Err(source) => Err(Error::Io { path, source }),
				}
			}
		}
	}

	/// The table `name` and everything it includes, as one source, for a translator that reads includes only from files on disk, as louis-rs does when it compiles a table from its source. Hyphenation dictionaries are left out.
	///
	/// # Errors
	///
	/// Returns an error if the table, or a file it includes, is not among the tables or cannot be read.
	pub fn inlined_source(&self, name: &str) -> Result<String> {
		let mut source = String::new();
		let mut included = Vec::new();
		self.inline(name, &mut included, &mut source)?;
		Ok(source)
	}

	fn inline(&self, name: &str, included: &mut Vec<String>, source: &mut String) -> Result<()> {
		if included.iter().any(|done| done == name) {
			return Ok(());
		}
		let table = self.source(name)?;
		included.push(name.to_owned());
		for line in table.lines() {
			if let ["include", file, ..] = line.split_whitespace().collect::<Vec<_>>().as_slice() {
				if !Path::new(file).extension().is_some_and(|extension| extension.eq_ignore_ascii_case("dic")) {
					self.inline(file, included, source)?;
				}
			} else {
				source.push_str(line);
			}
			source.push('\n');
		}
		Ok(())
	}

	/// The cell each character of the table's braille ASCII stands for: what a braille file written with the table means. Braille ASCII differs by country, and a table gives the characters its country writes cells as, which is what liblouis writes a braille file with: German writes "hello world" as `heqo w?ld`, and Norwegian marks a capital with `´`. As in liblouis, they come from the `display` rules and the character definitions of one cell, such as French `lowercase é 123456`, and the first rule for a character wins.
	///
	/// # Errors
	///
	/// Returns an error if the table, or a file it includes, is not among the tables or cannot be read.
	pub fn braille_ascii(&self, name: &str) -> Result<BrailleAscii> {
		let rules = display_rules(&self.inlined_source(name)?);
		Ok(rules.into_iter().map(|(character, cell, _)| (character, cell)).collect())
	}

	/// The character the table writes each six-dot cell as, for writing a braille file: the other way round from [`Tables::braille_ascii`], from the same rules, without those for back-translation only (`nofor`). The first rule for a cell wins.
	///
	/// # Errors
	///
	/// Returns an error if the table, or a file it includes, is not among the tables or cannot be read.
	pub fn cell_ascii(&self, name: &str) -> Result<CellAscii> {
		let rules = display_rules(&self.inlined_source(name)?);
		Ok(rules.into_iter().filter(|(_, _, nofor)| !nofor).map(|(character, cell, _)| (cell, character)).collect())
	}

	/// The language of the table `name`, as a lowercase primary language subtag such as `en`: from its metadata, or from its file name when it has none, as `es-g1.ctb` doesn't.
	#[must_use]
	pub fn language(&self, name: &str) -> String {
		let named = self.table(name).and_then(|table| table.get("language"));
		let language = named.unwrap_or(name).trim();
		language
			.split(|character: char| !character.is_ascii_alphabetic())
			.next()
			.unwrap_or_default()
			.to_ascii_lowercase()
	}

	/// The table for `code`, found as liblouis finds one, by the `#+` metadata tables describe themselves with: the same language and grade, and computer braille only for a computer code. A table that also names the code's system, such as `ueb`, or the language's region, wins, then one that reads both ways, then the shortest name, which is the plain table rather than a variant. `None` when no table matches.
	#[must_use]
	pub fn table_for_code(&self, code: BrailleCode) -> Option<&str> {
		let mut subtags = code.language.split('-');
		let language = subtags.next().unwrap_or_default().to_ascii_lowercase();
		let region = subtags
			.find(|subtag| subtag.len() == 2 && !subtag.eq_ignore_ascii_case("Brai"))
			.map(str::to_ascii_lowercase);
		let words: Vec<String> = code.system.split_whitespace().map(str::to_ascii_lowercase).collect();
		let grade = words.iter().find_map(|word| word.strip_prefix("grade")?.parse::<u8>().ok());
		let computer = words.iter().any(|word| word.starts_with("comp"));
		// A code without a grade number may name its contraction in words, as DAISY Pipeline's `French uncontracted no-grade` does.
		let contraction = if words.iter().any(|word| word == "uncontracted") {
			Some("no")
		} else if words.iter().any(|word| word == "contracted") {
			Some("full")
		} else {
			None
		};
		let systems: Vec<&str> = words
			.iter()
			.map(String::as_str)
			.filter(|word| !word.starts_with("grade") && *word != "no-grade" && !word.starts_with("comp"))
			.collect();
		// A word of the code that some table names as its system, such as `ueb` or `bfu`, rather than a language's name, such as `german`.
		let is_system = |word: &str| {
			self.translation
				.iter()
				.any(|table| table.get("system").is_some_and(|system| system.eq_ignore_ascii_case(word)))
		};
		let named_system = systems.iter().copied().find(|word| is_system(word));
		// U.S. grade 2 (EBAE) and grade 1 carry no metadata.
		if language == "en" && systems.contains(&"ebae") {
			let name = if grade == Some(1) { "en-us-g1.ctb" } else { "en-us-g2.ctb" };
			return self.table(name).map(Table::file_name);
		}
		self.translation
			.iter()
			.filter_map(|table| {
				let get = |key: &str| table.get(key).map(str::to_ascii_lowercase);
				let table_language = get("language")?;
				let (table_primary, table_region) = table_language
					.split_once('-')
					.map_or((table_language.as_str(), None), |(primary, region)| (primary, Some(region)));
				if table_primary != language {
					return None;
				}
				let is_computer = get("type").is_some_and(|kind| kind == "computer");
				if is_computer != computer {
					return None;
				}
				let table_grade = get("grade").and_then(|grade| grade.parse::<u8>().ok()).or_else(|| {
					match get("contraction").as_deref() {
						Some("full") => Some(2),
						Some("partial") => Some(1),
						Some("no") => Some(0),
						_ => None,
					}
				});
				if grade.is_some() && table_grade != grade {
					return None;
				}
				if grade.is_none()
					&& let Some(contraction) = contraction
					&& get("contraction").as_deref() != Some(contraction)
				{
					return None;
				}
				if let (Some(cells), Some(dots)) = (code.cells, get("dots").and_then(|dots| dots.parse::<u8>().ok()))
					&& cells != dots
				{
					return None;
				}
				let system = get("system");
				if named_system.is_some() && system.is_some() && system.as_deref() != named_system {
					return None;
				}
				let mut score = 0;
				if system.is_some() && system.as_deref() == named_system {
					score += 4;
				}
				let table_region =
					table_region.map(str::to_owned).or_else(|| get("region")?.split('-').nth(1).map(str::to_owned));
				if region.is_some() && region == table_region {
					score += 2;
				}
				if get("direction").is_none_or(|direction| direction != "forward") {
					score += 1;
				}
				Some((score, Reverse(table.file_name.len()), table.file_name.as_str()))
			})
			.max()
			.map(|(_, _, name)| name)
	}
}

/// A file name alone, without a folder, so that a name a document gives cannot read a file outside the tables folder.
fn is_plain_name(name: &str) -> bool {
	!name.is_empty() && !name.contains(['/', '\\']) && name != "." && name != ".." && !name.contains(':')
}

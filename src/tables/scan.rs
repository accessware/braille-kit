//! What a liblouis table says about itself. The build script reads this file too, to describe the packed tables, so it uses nothing from the rest of the crate.

/// Whether a file is a whole translation table, rather than a piece that tables include (`.cti`, `.uti`), a display table (`.dis`), or a hyphenation dictionary (`.dic`).
pub fn is_translation_table(name: &str) -> bool {
	[".ctb", ".utb", ".tbl"].iter().any(|extension| name.ends_with(extension))
}

/// The name a table gives itself for people: its `#-display-name:`, or the first line naming the table, as older tables have, such as `en-us-g2.ctb`.
pub fn display_name(source: &str) -> Option<String> {
	let named = |prefix: &str| {
		source
			.lines()
			.find_map(|line| line.strip_prefix(prefix))
			.map(str::trim)
			.filter(|name| !name.is_empty())
			.map(str::to_owned)
	};
	named("#-display-name:").or_else(|| named("# liblouis:"))
}

/// liblouis's own `#+key: value` metadata, with lowercase keys, by which liblouis finds a table for a braille code.
pub fn metadata(source: &str) -> Vec<(String, String)> {
	source
		.lines()
		.filter_map(|line| line.strip_prefix("#+")?.split_once(':'))
		.map(|(key, value)| (key.trim().to_lowercase(), value.trim().to_owned()))
		.filter(|(key, value)| !key.is_empty() && !value.is_empty())
		.collect()
}

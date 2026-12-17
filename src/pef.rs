//! The Portable Embosser Format (PEF), from the DAISY Consortium: volumes, sections, pages, and rows of Unicode braille, with Dublin Core metadata.

use roxmltree::{Document, Node, ParsingOptions};

use crate::{Error, Page, Result};

const PEF_NAMESPACE: &str = "http://www.daisy.org/ns/2008/pef";

const DUBLIN_CORE_NAMESPACE: &str = "http://purl.org/dc/elements/1.1/";

/// A PEF document.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Pef {
	/// The Dublin Core metadata, as each element's local name, such as `title`, and its text, in order.
	pub metadata: Vec<(String, String)>,
	/// The volumes.
	pub volumes: Vec<Volume>,
}

/// One volume of a PEF document.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Volume {
	/// The page size and sides the volume gives its sections.
	pub format: Format,
	/// The sections.
	pub sections: Vec<Section>,
}

/// One section of a volume, which starts on a new sheet.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Section {
	/// The page size and sides, the volume's unless the section gives its own.
	pub format: Format,
	/// The pages.
	pub pages: Vec<Page>,
}

/// The page size and sides of a volume or a section.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Format {
	/// Cells in a row.
	pub cols: u32,
	/// Rows on a page.
	pub rows: u32,
	/// The space between rows, in quarters of a row. Zero is the usual space.
	pub row_gap: u32,
	/// Whether the pages are embossed on both sides of the paper (interpoint).
	pub duplex: bool,
}

impl Format {
	fn of(node: Node, inherited: Self) -> Self {
		let number = |name: &str, default: u32| {
			node.attribute(name).and_then(|value| value.trim().parse().ok()).unwrap_or(default)
		};
		Self {
			cols: number("cols", inherited.cols),
			rows: number("rows", inherited.rows),
			row_gap: number("rowgap", inherited.row_gap),
			duplex: node.attribute("duplex").map_or(inherited.duplex, |value| value.trim() == "true"),
		}
	}
}

impl Pef {
	/// Reads a PEF document.
	///
	/// A row's text is its cells: some embossing software ends each row's text with a line break, which is markup, not braille, so line breaks and tabs in a row are left out.
	///
	/// # Errors
	///
	/// Returns an error if `xml` is not well-formed XML, or its root is not a PEF `pef` element.
	pub fn parse(xml: &str) -> Result<Self> {
		let document =
			Document::parse_with_options(xml, ParsingOptions { allow_dtd: true, ..ParsingOptions::default() })?;
		let root = document.root_element();
		if root.tag_name().namespace() != Some(PEF_NAMESPACE) || root.tag_name().name() != "pef" {
			return Err(Error::NotPef);
		}
		let metadata = root
			.descendants()
			.filter(|node| node.tag_name().namespace() == Some(DUBLIN_CORE_NAMESPACE))
			.filter_map(|node| {
				let text = node.text()?.trim();
				(!text.is_empty()).then(|| (node.tag_name().name().to_owned(), text.to_owned()))
			})
			.collect();
		let volumes = children(root, "body")
			.flat_map(|body| children(body, "volume"))
			.map(|volume| {
				let format = Format::of(volume, Format::default());
				let sections = children(volume, "section")
					.map(|section| Section { format: Format::of(section, format), pages: pages(section) })
					.collect();
				Volume { format, sections }
			})
			.collect();
		Ok(Self { metadata, volumes })
	}

	/// The text of the first Dublin Core element named `name`, such as `title`, `creator`, or `language`.
	#[must_use]
	pub fn dublin_core(&self, name: &str) -> Option<&str> {
		self.metadata.iter().find(|(known, _)| known == name).map(|(_, value)| value.as_str())
	}

	/// Every page of every volume, in order.
	pub fn pages(&self) -> impl Iterator<Item = &Page> {
		self.volumes.iter().flat_map(Volume::pages)
	}

	/// The cells a line holds, for [`crate::layout::Options::line_width`]: the widest section's, or `None` for a file with no sections.
	#[must_use]
	pub fn line_width(&self) -> Option<usize> {
		self.volumes.iter().flat_map(|volume| &volume.sections).map(|section| section.format.cols as usize).max()
	}
}

impl Volume {
	/// Every page of every section, in order.
	pub fn pages(&self) -> impl Iterator<Item = &Page> {
		self.sections.iter().flat_map(|section| &section.pages)
	}
}

fn children<'a, 'input>(node: Node<'a, 'input>, name: &'static str) -> impl Iterator<Item = Node<'a, 'input>> {
	node.children()
		.filter(move |child| child.tag_name().namespace() == Some(PEF_NAMESPACE) && child.tag_name().name() == name)
}

fn pages(section: Node) -> Vec<Page> {
	children(section, "page")
		.map(|page| {
			children(page, "row")
				.map(|row| {
					row.text()
						.unwrap_or_default()
						.chars()
						.filter(|&character| !matches!(character, '\n' | '\r' | '\t'))
						.collect()
				})
				.collect()
		})
		.collect()
}

#[cfg(test)]
mod tests {
	use super::*;

	const TWO_VOLUMES: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<pef xmlns="http://www.daisy.org/ns/2008/pef" version="2008-1">
<head><meta xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:format>application/x-pef+xml</dc:format><dc:title>The Fall of the House of Usher</dc:title><dc:creator>Edgar Allan Poe</dc:creator></meta></head>
<body>
<volume cols="28" rows="4" rowgap="0" duplex="true">
<section><page><row>⠁⠃
</row>
<row>⠉</row></page><page><row/></page></section>
<section duplex="false" cols="40"><page><row>⠙</row></page></section>
</volume>
<volume cols="30" rows="25" rowgap="0" duplex="false"><section><page><row>⠑</row></page></section></volume>
</body></pef>"#;

	#[test]
	fn reads_volumes_sections_pages_and_rows() {
		let pef = Pef::parse(TWO_VOLUMES).unwrap();
		assert_eq!(pef.volumes.len(), 2);
		let first = &pef.volumes[0];
		assert_eq!(first.format, Format { cols: 28, rows: 4, row_gap: 0, duplex: true });
		assert_eq!(first.sections[0].pages, [vec!["⠁⠃".to_owned(), "⠉".to_owned()], vec![String::new()]]);
		assert_eq!(first.sections[1].format, Format { cols: 40, rows: 4, row_gap: 0, duplex: false });
		let rows: Vec<&str> = pef.pages().flatten().map(String::as_str).collect();
		assert_eq!(rows, ["⠁⠃", "⠉", "", "⠙", "⠑"]);
	}

	#[test]
	fn gives_the_widest_sections_line_width() {
		assert_eq!(Pef::parse(TWO_VOLUMES).unwrap().line_width(), Some(40));
	}

	#[test]
	fn reads_dublin_core_metadata() {
		let pef = Pef::parse(TWO_VOLUMES).unwrap();
		assert_eq!(pef.dublin_core("title"), Some("The Fall of the House of Usher"));
		assert_eq!(pef.dublin_core("creator"), Some("Edgar Allan Poe"));
		assert_eq!(pef.dublin_core("language"), None);
	}

	#[test]
	fn refuses_xml_that_is_not_pef() {
		let error = Pef::parse(r#"<?xml version="1.0"?><html xmlns="http://www.w3.org/1999/xhtml"/>"#).unwrap_err();
		assert!(matches!(error, Error::NotPef), "{error}");
		assert!(matches!(Pef::parse("<pef"), Err(Error::Xml(_))));
	}
}

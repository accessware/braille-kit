//! Braille books from NLS BARD.
//!
//! A book is a zip, or a folder, of BRF volumes and a braille package (`.bopf`). The package is an Open eBook 1.0 package. It names the book, its braille code, and its volumes in order.
//!
//! Older packages give the code in `brl:brailleCode` ("EBAE"), and newer ones in `brl:code` ("ueb"), with the grade in `brl:contractionLevel`. `dc:Format` says it again ("BRF/UEB contracted"). Reading a book with the table its code names matters most for the many older books in EBAE, which UEB garbles.

use std::{
	fs::{self, File},
	io::{BufReader, Read, Seek},
	path::{Component, Path},
};

use roxmltree::{Document, Node, ParsingOptions};
use zip::ZipArchive;

use crate::{BrailleCode, Error, Result};

/// The most bytes read from one volume. A BRF volume is rarely more than a megabyte, and the limit keeps a damaged or hostile zip from filling memory.
const MAX_VOLUME_BYTES: u64 = 64 << 20;

/// What a braille package says about its book.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Package {
	/// The title, without the punctuation that catalog titles end with before a subtitle the record leaves out, as in "Cooking without looking :".
	pub title: String,
	/// The author.
	pub author: String,
	/// The language, such as `en`.
	pub language: String,
	/// The braille code and grade, as a braille system that [`crate::Tables::table_for_code`] reads, such as "EBAE grade2".
	pub system: String,
	/// The paths of the volumes, relative to the package, in reading order.
	pub volumes: Vec<String>,
}

/// A braille book: its package, and the bytes of each volume, in order.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Book {
	/// The package.
	pub package: Package,
	/// Each volume's BRF bytes.
	pub volumes: Vec<Vec<u8>>,
}

impl Package {
	/// Reads a braille package.
	///
	/// # Errors
	///
	/// Returns an error if `xml` is not well-formed XML.
	pub fn parse(xml: &str) -> Result<Self> {
		let document =
			Document::parse_with_options(xml, ParsingOptions { allow_dtd: true, ..ParsingOptions::default() })?;
		let elements = || document.descendants().filter(Node::is_element);
		let named = |name: &str| {
			elements()
				.find(|node| node.tag_name().name().eq_ignore_ascii_case(name))
				.and_then(|node| node.text())
				.map(|text| text.trim().to_string())
		};
		let meta = |name: &str| {
			elements()
				.find(|node| node.tag_name().name() == "meta" && node.attribute("name") == Some(name))
				.and_then(|node| node.attribute("content"))
				.map(|content| content.trim().to_string())
				.filter(|content| !content.is_empty())
		};
		let format = named("Format").unwrap_or_default();
		// "BRF/UEB contracted": the code after the slash, and whether it's contracted.
		let format_code =
			format.split_once('/').and_then(|(_, rest)| rest.split_whitespace().next()).map(str::to_string);
		let code = meta("brl:brailleCode").or_else(|| meta("brl:code")).or(format_code).unwrap_or_default();
		let format_words = format.to_ascii_lowercase();
		let grade = meta("brl:contractionLevel").or_else(|| {
			if format_words.contains("uncontracted") {
				Some("1".to_string())
			} else {
				format_words.contains("contracted").then(|| "2".to_string())
			}
		});
		let system = match grade {
			Some(grade) if !code.is_empty() => format!("{code} grade{grade}"),
			_ => code,
		};
		let manifest: Vec<(String, String)> = elements()
			.filter(|node| node.tag_name().name() == "item")
			.filter_map(|node| Some((node.attribute("id")?.to_string(), node.attribute("href")?.to_string())))
			.collect();
		let mut volumes: Vec<String> = elements()
			.filter(|node| node.tag_name().name() == "itemref")
			.filter_map(|node| {
				manifest
					.iter()
					.find(|(id, _)| Some(id.as_str()) == node.attribute("idref"))
					.map(|(_, href)| href.clone())
			})
			.filter(|href| !href.to_ascii_lowercase().ends_with(".bopf"))
			.collect();
		if volumes.is_empty() {
			volumes = manifest
				.into_iter()
				.map(|(_, href)| href)
				.filter(|href| href.to_ascii_lowercase().ends_with(".brf"))
				.collect();
		}
		let title = named("Title").unwrap_or_default().trim_end_matches([' ', ':', ';', '/', ',']).to_string();
		Ok(Self {
			title,
			author: named("Creator").unwrap_or_default(),
			language: named("Language").unwrap_or_default(),
			system,
			volumes,
		})
	}

	/// The book's braille code, for [`crate::Tables::table_for_code`]. BARD books are six-dot braille.
	#[must_use]
	pub fn braille_code(&self) -> BrailleCode<'_> {
		BrailleCode { language: &self.language, system: &self.system, cells: Some(6) }
	}

	/// Whether the package lists a volume with the file name `file_name`, in any folder, without regard to case.
	#[must_use]
	pub fn lists(&self, file_name: &str) -> bool {
		self.volumes.iter().any(|href| href.rsplit('/').next().is_some_and(|name| name.eq_ignore_ascii_case(file_name)))
	}
}

/// Reads a book from a zip that holds a braille package and the volumes it lists.
///
/// # Errors
///
/// Returns [`Error::NotBard`] if the zip has no braille package, so that a caller can try it as another kind of zip. Returns another error if the zip or the package cannot be read, or a volume the package lists is missing or too large.
pub fn read_zip(path: &Path) -> Result<Book> {
	let file = File::open(path).map_err(|source| Error::Io { path: path.to_path_buf(), source })?;
	read_zip_from(BufReader::new(file))
}

/// Reads a book from a zip, as [`read_zip`] does, from any reader.
///
/// # Errors
///
/// As [`read_zip`].
pub fn read_zip_from(reader: impl Read + Seek) -> Result<Book> {
	let mut archive = ZipArchive::new(reader)?;
	// A name that is not valid text is no package's.
	let Some(name) = archive
		.file_names()
		.filter_map(|name| name.ok().map(std::borrow::Cow::into_owned))
		.find(|name| name.to_ascii_lowercase().ends_with(".bopf") && is_relative_path(name))
	else {
		return Err(Error::NotBard);
	};
	let package = Package::parse(&String::from_utf8_lossy(&read_entry(&mut archive, &name)?))?;
	let folder = name.rsplit_once('/').map_or("", |(folder, _)| folder);
	let volumes = package
		.volumes
		.iter()
		.map(|href| {
			if !is_relative_path(href) {
				return Err(Error::MissingVolume(href.clone()));
			}
			let entry = if folder.is_empty() { href.clone() } else { format!("{folder}/{href}") };
			read_entry(&mut archive, &entry).map_err(|error| match error {
				Error::Zip(zip::result::ZipError::FileNotFound) => Error::MissingVolume(href.clone()),
				error => error,
			})
		})
		.collect::<Result<_>>()?;
	Ok(Book { package, volumes })
}

/// Reads a book from its braille package on disk, and the volumes beside it.
///
/// # Errors
///
/// Returns an error if the package cannot be read, or a volume it lists is missing, outside its folder, or too large.
pub fn read_folder(package: &Path) -> Result<Book> {
	let xml = fs::read(package).map_err(|source| Error::Io { path: package.to_path_buf(), source })?;
	let package_info = Package::parse(&String::from_utf8_lossy(&xml))?;
	let folder = package.parent().unwrap_or_else(|| Path::new("."));
	let volumes = package_info
		.volumes
		.iter()
		.map(|href| {
			if !is_relative_path(href) {
				return Err(Error::MissingVolume(href.clone()));
			}
			let path = folder.join(href);
			let file = File::open(&path).map_err(|_| Error::MissingVolume(href.clone()))?;
			read_limited(file, href).map_err(|error| match error {
				Error::Io { source, .. } => Error::Io { path: path.clone(), source },
				error => error,
			})
		})
		.collect::<Result<_>>()?;
	Ok(Book { package: package_info, volumes })
}

/// The braille package beside a lone volume that lists it. A folder can hold several books, so only a package that lists this file counts. One volume of a book, opened on its own, is read with the code its book's package names.
#[must_use]
pub fn package_beside(volume: &Path) -> Option<Package> {
	let name = volume.file_name()?.to_str()?;
	fs::read_dir(volume.parent()?)
		.ok()?
		.flatten()
		.map(|entry| entry.path())
		.filter(|path| path.extension().is_some_and(|extension| extension.eq_ignore_ascii_case("bopf")))
		.filter_map(|path| Package::parse(&String::from_utf8_lossy(&fs::read(path).ok()?)).ok())
		.find(|package| package.lists(name))
}

fn read_entry<R: Read + Seek>(archive: &mut ZipArchive<R>, name: &str) -> Result<Vec<u8>> {
	read_limited(archive.by_name(name)?, name)
}

fn read_limited(reader: impl Read, name: &str) -> Result<Vec<u8>> {
	let mut bytes = Vec::new();
	reader
		.take(MAX_VOLUME_BYTES + 1)
		.read_to_end(&mut bytes)
		.map_err(|source| Error::Io { path: name.into(), source })?;
	if bytes.len() as u64 > MAX_VOLUME_BYTES {
		return Err(Error::TooLarge(name.to_owned()));
	}
	Ok(bytes)
}

/// A path of plain names under the package's folder, which can't reach a file outside it.
fn is_relative_path(path: &str) -> bool {
	!path.is_empty()
		&& !path.contains('\\')
		&& Path::new(path).components().all(|component| matches!(component, Component::Normal(_)))
}

#[cfg(test)]
mod tests {
	use std::io::{Cursor, Write};

	use zip::{ZipWriter, write::SimpleFileOptions};

	use super::*;

	const EBAE: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<package xmlns="http://openebook.org/namespaces/oeb-package/1.0/" xmlns:dc="http://purl.org/dc/elements/1.0/">
<metadata><dc-metadata><dc:Title>Cooking without looking :</dc:Title><dc:Creator role="aut">Tipps, Esther Knudson</dc:Creator><dc:Language>en</dc:Language><dc:Format>BRF/EBAE contracted</dc:Format></dc-metadata>
<x-metadata><meta name="brl:brailleCode" content="EBAE"/><meta name="brl:contractionLevel" content="2"/></x-metadata></metadata>
<manifest><item id="vol1" href="13478v01.brf" media-type="text/brf"/><item id="vol2" href="13478v02.brf" media-type="text/brf"/><item id="bopf" href="13478.bopf" media-type="text/xml"/></manifest>
<spine><itemref idref="vol1"/><itemref idref="vol2"/></spine></package>"#;

	const UEB: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE package PUBLIC "+//ISBN 0-9673008-1-9//DTD OEB 1.0.1 Package//EN" "oebpkg101.dtd">
<package unique-identifier="uid" xmlns="http://openebook.org/namespaces/oeb-package/1.0/">
<metadata><dc-metadata xmlns:dc="http://purl.org/dc/elements/1.0/"><dc:Creator>Kwan, Kevin</dc:Creator><dc:Title>Crazy rich Asians</dc:Title><dc:Language>en</dc:Language><dc:Format>BRF/UEB contracted</dc:Format></dc-metadata>
<x-metadata><meta name="brl:code" content="ueb"></meta><meta name="brl:contractionLevel" content="2"></meta></x-metadata></metadata>
<manifest><item media-type="text/xml" id="bopf" href="26528.bopf"></item><item media-type="text/plain" id="brf01" href="26528v01.brf"></item><item media-type="text/plain" id="brf02" href="26528v02.brf"></item></manifest>
<spine><itemref idref="brf01"></itemref><itemref idref="brf02"></itemref></spine></package>"#;

	/// A new, empty folder for one test.
	fn temp_dir(name: &str) -> std::path::PathBuf {
		let dir = std::env::temp_dir().join(format!("braille-kit-{name}-{}", std::process::id()));
		let _ = fs::remove_dir_all(&dir);
		fs::create_dir_all(&dir).unwrap();
		dir
	}

	#[test]
	fn reads_an_older_package_naming_ebae() {
		let package = Package::parse(EBAE).expect("a package");
		assert_eq!(package.title, "Cooking without looking");
		assert_eq!(package.author, "Tipps, Esther Knudson");
		assert_eq!(package.volumes, ["13478v01.brf", "13478v02.brf"]);
		assert_eq!(package.system, "EBAE grade2");
		assert_eq!(package.braille_code(), BrailleCode { language: "en", system: "EBAE grade2", cells: Some(6) });
	}

	#[test]
	fn reads_a_newer_package_naming_ueb_with_a_doctype() {
		let package = Package::parse(UEB).expect("a package");
		assert_eq!(package.title, "Crazy rich Asians");
		assert_eq!(package.volumes, ["26528v01.brf", "26528v02.brf"]);
		assert_eq!(package.system, "ueb grade2");
	}

	#[test]
	fn takes_the_code_from_the_format_when_no_meta_names_it() {
		let package = Package::parse(
			&UEB.replace(
				r#"<meta name="brl:code" content="ueb"></meta><meta name="brl:contractionLevel" content="2"></meta>"#,
				"",
			)
			.replace("UEB contracted", "UEB uncontracted"),
		)
		.expect("a package");
		assert_eq!(package.system, "UEB grade1");
	}

	#[test]
	fn finds_the_package_that_lists_a_lone_volume() {
		let dir = temp_dir("beside");
		fs::write(dir.join("13478.bopf"), EBAE).unwrap();
		fs::write(dir.join("26528.bopf"), UEB).unwrap();
		for volume in ["26528v02.brf", "13478v01.brf", "other.brf"] {
			fs::write(dir.join(volume), ",HELLO\r\n").unwrap();
		}
		let title = |volume: &str| package_beside(&dir.join(volume)).map(|package| package.title);
		assert_eq!(title("26528v02.brf").as_deref(), Some("Crazy rich Asians"));
		assert_eq!(title("13478v01.brf").as_deref(), Some("Cooking without looking"));
		assert_eq!(title("other.brf"), None);
		fs::remove_dir_all(dir).unwrap();
	}

	#[test]
	fn reads_a_book_from_its_folder() {
		let dir = temp_dir("folder");
		fs::write(dir.join("26528.bopf"), UEB).unwrap();
		fs::write(dir.join("26528v01.brf"), "ONE").unwrap();
		fs::write(dir.join("26528v02.brf"), "TWO").unwrap();
		let book = read_folder(&dir.join("26528.bopf")).unwrap();
		assert_eq!(book.volumes, [b"ONE".to_vec(), b"TWO".to_vec()]);
		fs::remove_file(dir.join("26528v02.brf")).unwrap();
		assert!(
			matches!(read_folder(&dir.join("26528.bopf")), Err(Error::MissingVolume(href)) if href == "26528v02.brf")
		);
		fs::remove_dir_all(dir).unwrap();
	}

	fn zip(files: &[(&str, &str)]) -> Cursor<Vec<u8>> {
		let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
		for (name, contents) in files {
			writer.start_file(*name, SimpleFileOptions::default()).unwrap();
			writer.write_all(contents.as_bytes()).unwrap();
		}
		Cursor::new(writer.finish().unwrap().into_inner())
	}

	#[test]
	fn reads_a_book_from_a_zip_with_its_volumes_in_a_folder() {
		let book = read_zip_from(zip(&[
			("26528/26528.bopf", UEB),
			("26528/26528v01.brf", "ONE"),
			("26528/26528v02.brf", "TWO"),
		]))
		.unwrap();
		assert_eq!(book.package.title, "Crazy rich Asians");
		assert_eq!(book.volumes, [b"ONE".to_vec(), b"TWO".to_vec()]);
	}

	#[test]
	fn a_zip_without_a_package_is_not_a_bard_book() {
		assert!(matches!(read_zip_from(zip(&[("book.brf", "ONE")])), Err(Error::NotBard)));
		assert!(matches!(
			read_zip_from(zip(&[("26528.bopf", UEB), ("26528v01.brf", "ONE")])),
			Err(Error::MissingVolume(href)) if href == "26528v02.brf"
		));
	}

	#[test]
	fn a_volume_outside_the_book_is_refused() {
		let escaping = UEB.replace("href=\"26528v01.brf\"", "href=\"../secret.brf\"");
		assert!(matches!(
			read_zip_from(zip(&[("26528.bopf", &escaping), ("26528v02.brf", "TWO")])),
			Err(Error::MissingVolume(href)) if href == "../secret.brf"
		));
		assert!(!is_relative_path("/etc/passwd"));
		assert!(!is_relative_path("C:\\secret.brf"));
		assert!(is_relative_path("26528/26528v01.brf"));
	}
}

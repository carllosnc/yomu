use super::*;
use std::fs;
use std::io::Write;
use tempfile::TempDir;
use zip::write::SimpleFileOptions;

fn create_minimal_epub(path: &Path) {
    let file = fs::File::create(path).expect("create epub");
    let mut zip = zip::ZipWriter::new(file);
    let opts = SimpleFileOptions::default();

    let container_xml = r#"<?xml version="1.0"?>
<container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container">
  <rootfiles>
    <rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/>
  </rootfiles>
</container>"#;

    let opf = r#"<?xml version="1.0" encoding="utf-8"?>
<package xmlns="http://www.idpf.org/2007/opf" version="3.0">
  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
    <dc:title>Duna</dc:title>
    <dc:creator>Frank Herbert</dc:creator>
    <meta name="cover" content="cover-img"/>
  </metadata>
  <manifest>
    <item id="ch1" href="ch1.xhtml" media-type="application/xhtml+xml"/>
    <item id="cover-img" href="images/cover.png" media-type="image/png" properties="cover-image"/>
  </manifest>
  <spine>
    <itemref idref="ch1"/>
  </spine>
</package>"#;

    let ch1 = r#"<?xml version="1.0" encoding="utf-8"?>
<html xmlns="http://www.w3.org/1999/xhtml">
  <head><title>Chapter 1</title></head>
  <body>
    <h1>Arrakis</h1>
    <p>Fear is the mind-killer.</p>
    <blockquote>Walk without rhythm.</blockquote>
    <img src="images/cover.png" alt="Cover"/>
  </body>
</html>"#;

    for (name, content) in [
        ("mimetype", b"application/epub+zip".as_slice()),
        ("META-INF/container.xml", container_xml.as_bytes()),
        ("OEBPS/content.opf", opf.as_bytes()),
        ("OEBPS/ch1.xhtml", ch1.as_bytes()),
        ("OEBPS/images/cover.png", b"pngbytes".as_slice()),
    ] {
        zip.start_file(name, opts).expect("start");
        zip.write_all(content).expect("write");
    }
    zip.finish().expect("finish");
}

#[test]
fn opens_minimal_epub_extracts_metadata_toc_and_blocks() {
    let dir = TempDir::new().expect("tempdir");
    let epub = dir.path().join("duna.epub");
    create_minimal_epub(&epub);

    let reader = TextBookReader::open(&epub).expect("open epub");
    assert_eq!(reader.metadata().title.as_deref(), Some("Duna"));
    assert_eq!(reader.metadata().author.as_deref(), Some("Frank Herbert"));
    assert_eq!(reader.chapter_count(), 1);
    assert_eq!(reader.toc().len(), 1);
    assert_eq!(
        reader.cover_bytes().expect("cover"),
        Some(b"pngbytes".to_vec())
    );

    let ch = reader.chapter(0).expect("chapter 0");
    assert_eq!(ch.title, "Chapter 1");
    assert_eq!(
        ch.blocks,
        vec![
            TextBlock::Heading {
                level: 1,
                text: "Arrakis".into(),
            },
            TextBlock::Paragraph("Fear is the mind-killer.".into()),
            TextBlock::Quote("Walk without rhythm.".into()),
            TextBlock::ImageRef {
                href: "OEBPS/images/cover.png".into(),
                alt: "Cover".into(),
            },
        ]
    );
}

#[test]
fn opens_txt_and_markdown_files() {
    let dir = TempDir::new().expect("tempdir");
    let md = dir.path().join("notes.md");
    fs::write(&md, "# Title\n\nFirst paragraph.\n\n> A wise quote\n").expect("write md");

    let reader = TextBookReader::open(&md).expect("open md");
    assert_eq!(reader.chapter_count(), 1);
    let ch = reader.chapter(0).expect("chapter");
    assert_eq!(
        ch.blocks,
        vec![
            TextBlock::Heading {
                level: 1,
                text: "Title".into(),
            },
            TextBlock::Paragraph("First paragraph.".into()),
            TextBlock::Quote("A wise quote".into()),
        ]
    );
}

#[test]
fn corrupted_epub_returns_error() {
    let dir = TempDir::new().expect("tempdir");
    let bad = dir.path().join("bad.epub");
    fs::write(&bad, b"corrupted").expect("write");
    assert!(TextBookReader::open(&bad).is_err());
}

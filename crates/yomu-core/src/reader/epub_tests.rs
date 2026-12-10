use std::io::Write;
use tempfile::TempDir;
use zip::write::SimpleFileOptions;

use crate::reader::epub_parse::{extract_xhtml_title, parse_xhtml_blocks};
use crate::reader::text_book::{TextBlock, TextBookReader};

#[test]
fn parses_xhtml_with_doctype_entities_void_tags_and_div_text() {
    let html = r#"<?xml version="1.0" encoding="utf-8"?>
<!DOCTYPE html PUBLIC "-//W3C//DTD XHTML 1.1//EN" "http://www.w3.org/TR/xhtml11/DTD/xhtml11.dtd">
<html xmlns="http://www.w3.org/1999/xhtml">
  <head>
    <meta charset="utf-8">
    <title>Test &mdash; Chapter</title>
    <style>body { color: black; }</style>
  </head>
  <body>
    <div>Loose&nbsp;text&rsquo;s here<br>next line & AT&T</div>
    <p><img src="../Images/fig%201.png" alt="Fig 1"></p>
    <ul><li>First item</li></ul>
  </body>
</html>"#;

    assert_eq!(
        extract_xhtml_title(html).as_deref(),
        Some("Test \u{2014} Chapter")
    );
    let (blocks, _) = parse_xhtml_blocks(html, "OEBPS/Text").expect("parse xhtml");
    assert_eq!(
        blocks,
        vec![
            TextBlock::Paragraph("Loose text\u{2019}s here next line & AT&T".into()),
            TextBlock::ImageRef {
                href: "OEBPS/Images/fig 1.png".into(),
                alt: "Fig 1".into(),
            },
            TextBlock::ListItem {
                marker: "•".into(),
                text: "First item".into(),
            },
        ]
    );
}

#[test]
fn opens_realistic_epub_with_doctype_entities_ncx_and_percent_encoded_paths() {
    let dir = TempDir::new().expect("tempdir");
    let epub = dir.path().join("real.epub");
    let file = std::fs::File::create(&epub).expect("create epub");
    let mut zip = zip::ZipWriter::new(file);
    let opts = SimpleFileOptions::default();

    let container_xml = "\u{FEFF}<?xml version=\"1.0\"?>
<container version=\"1.0\" xmlns=\"urn:oasis:names:tc:opendocument:xmlns:container\">
  <rootfiles>
    <rootfile full-path=\"OEBPS/content.opf\" media-type=\"application/oebps-package+xml\"/>
  </rootfiles>
</container>";

    let opf = r#"<?xml version="1.0" encoding="utf-8"?>
<!DOCTYPE package>
<package xmlns="http://www.idpf.org/2007/opf" version="2.0">
  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
    <dc:title>Real &amp; Book</dc:title>
    <dc:creator>Author</dc:creator>
    <meta name="cover" content="cover-page"/>
  </metadata>
  <manifest>
    <item id="ncx" href="toc.ncx" media-type="application/x-dtbncx+xml"/>
    <item id="cover-page" href="Text/cover.xhtml" media-type="application/xhtml+xml"/>
    <item id="cover-img" href="Images/cover%20art.jpg" media-type="image/jpeg"/>
    <item id="ch1" href="Text/Chapter%2001.xhtml" media-type="application/xhtml+xml"/>
  </manifest>
  <spine toc="ncx">
    <itemref idref="ch1"/>
  </spine>
</package>"#;

    let ncx = r#"<?xml version="1.0" encoding="utf-8"?>
<!DOCTYPE ncx PUBLIC "-//NISO//DTD ncx 2005-1//EN" "http://www.daisy.org/z3986/2005/ncx-2005-1.dtd">
<ncx xmlns="http://www.daisy.org/z3986/2005/ncx/" version="2005-1">
  <navMap>
    <navPoint id="np1" playOrder="1">
      <navLabel><text>Prologue &mdash; Begin</text></navLabel>
      <content src="Text/Chapter%2001.xhtml#start"/>
    </navPoint>
  </navMap>
</ncx>"#;

    let ch1 = r#"<?xml version="1.0" encoding="utf-8"?>
<!DOCTYPE html PUBLIC "-//W3C//DTD XHTML 1.1//EN" "http://www.w3.org/TR/xhtml11/DTD/xhtml11.dtd">
<html xmlns="http://www.w3.org/1999/xhtml">
  <head><title>Real &amp; Book</title></head>
  <body>
    <p>Hello&nbsp;world&hellip;</p>
  </body>
</html>"#;

    for (name, bytes) in [
        ("mimetype", b"application/epub+zip".as_slice()),
        ("META-INF/container.xml", container_xml.as_bytes()),
        ("OEBPS/content.opf", opf.as_bytes()),
        ("OEBPS/toc.ncx", ncx.as_bytes()),
        ("OEBPS/Text/Chapter 01.xhtml", ch1.as_bytes()),
        ("OEBPS/Images/cover art.jpg", b"jpgbytes".as_slice()),
    ] {
        zip.start_file(name, opts).expect("start");
        zip.write_all(bytes).expect("write");
    }
    zip.finish().expect("finish");

    let reader = TextBookReader::open(&epub).expect("open realistic epub");
    assert_eq!(reader.metadata().title.as_deref(), Some("Real & Book"));
    assert_eq!(reader.toc().len(), 1);
    assert_eq!(reader.toc()[0].title, "Prologue \u{2014} Begin");
    assert_eq!(
        reader.cover_bytes().expect("cover"),
        Some(b"jpgbytes".to_vec())
    );

    let ch = reader.chapter(0).expect("chapter 0");
    assert_eq!(
        ch.blocks,
        vec![TextBlock::Paragraph("Hello world\u{2026}".into())]
    );
}

#[test]
fn parses_nested_ncx_toc_fragments_and_chapter_anchors() {
    let ncx = r#"<?xml version="1.0" encoding="utf-8"?>
<ncx xmlns="http://www.daisy.org/z3986/2005/ncx/" version="2005-1">
  <navMap>
    <navPoint id="p1" playOrder="1">
      <navLabel><text>PART I</text></navLabel>
      <content src="part1.xhtml"/>
      <navPoint id="p1-1" playOrder="2">
        <navLabel><text>I</text></navLabel>
        <content src="part1.xhtml#ch1"/>
      </navPoint>
      <navPoint id="p1-2" playOrder="3">
        <navLabel><text>II</text></navLabel>
        <content src="part1.xhtml#ch2"/>
      </navPoint>
    </navPoint>
  </navMap>
</ncx>"#;

    let toc = crate::reader::epub_toc::parse_ncx_toc(ncx, "OEBPS");
    assert_eq!(toc.len(), 3);
    assert_eq!(
        (
            toc[0].title.as_str(),
            toc[0].depth,
            toc[0].fragment.as_deref()
        ),
        ("PART I", 0, None)
    );
    assert_eq!(
        (
            toc[1].title.as_str(),
            toc[1].depth,
            toc[1].fragment.as_deref()
        ),
        ("I", 1, Some("ch1"))
    );
    assert_eq!(
        (
            toc[2].title.as_str(),
            toc[2].depth,
            toc[2].fragment.as_deref()
        ),
        ("II", 1, Some("ch2"))
    );

    let html = r#"<html xmlns="http://www.w3.org/1999/xhtml">
      <body>
        <h1 id="ch1">Chapter I</h1>
        <p>First paragraph.</p>
        <h1 id="ch2">Chapter II</h1>
        <p>Second paragraph.</p>
      </body>
    </html>"#;
    let (blocks, anchors) = parse_xhtml_blocks(html, "OEBPS").expect("parse xhtml");
    assert_eq!(blocks.len(), 4);
    assert_eq!(anchors.get("ch1").copied(), Some(0));
    assert_eq!(anchors.get("ch2").copied(), Some(2));
}

#[test]
fn parse_xhtml_repairs_unquoted_attributes_and_preserves_br_paragraphs() {
    let html = r#"<div><p align=center><font size="2">“Line one</font><br></br><font size="2">line two.”</font><a></a><sup><small><a filepos=0000957665>[1]</a></small></sup></p></div>"#;
    let (blocks, _) = parse_xhtml_blocks(html, "").expect("parse xhtml");
    assert_eq!(
        blocks,
        vec![TextBlock::Paragraph("“Line one line two.”[1]".into())]
    );
}

#[test]
fn parse_xhtml_styles_lists_separators_headings_and_quote_classes() {
    let html = r#"<div>
      <p><font size="7">Main Title</font></p>
      <p class="epigraph">Short epigraph.</p>
      <hr/>
      <ol start="3"><li>Third</li><li>Fourth</li></ol>
    </div>"#;
    let (blocks, _) = parse_xhtml_blocks(html, "").expect("parse xhtml");
    assert_eq!(
        blocks,
        vec![
            TextBlock::Heading {
                level: 1,
                text: "Main Title".into(),
            },
            TextBlock::Quote("Short epigraph.".into()),
            TextBlock::Separator,
            TextBlock::ListItem {
                marker: "3.".into(),
                text: "Third".into(),
            },
            TextBlock::ListItem {
                marker: "4.".into(),
                text: "Fourth".into(),
            },
        ]
    );
}

#[test]
fn parse_xhtml_preserves_inline_bold_and_italic_spans() {
    let html = r#"<div><p>Normal <b>bold</b>, <em>italic</em>, and <strong><i>both</i></strong>.</p></div>"#;
    let (blocks, _) = parse_xhtml_blocks(html, "").expect("parse xhtml");
    assert_eq!(
        blocks,
        vec![TextBlock::RichParagraph {
            text: "Normal bold, italic, and both.".into(),
            spans: vec![
                crate::TextSpan {
                    start: 7,
                    end: 11,
                    style: crate::InlineStyleKind::Bold,
                },
                crate::TextSpan {
                    start: 13,
                    end: 19,
                    style: crate::InlineStyleKind::Italic,
                },
                crate::TextSpan {
                    start: 25,
                    end: 29,
                    style: crate::InlineStyleKind::BoldItalic,
                },
            ],
        }]
    );
}

#[test]
fn parse_xhtml_preserves_anchor_href_links_and_ignores_anchor_targets() {
    let html = r##"<div><p><a id="top"></a>See <a href="https://example.com"><b>Example</b></a> or <a href="#note">note</a>.</p></div>"##;
    let (blocks, anchors) = parse_xhtml_blocks(html, "").expect("parse xhtml");
    assert_eq!(anchors.get("top"), Some(&0));
    assert_eq!(
        blocks,
        vec![TextBlock::RichParagraph {
            text: "See Example or note.".into(),
            spans: vec![
                crate::TextSpan {
                    start: 4,
                    end: 11,
                    style: crate::InlineStyleKind::LinkBold,
                },
                crate::TextSpan {
                    start: 15,
                    end: 19,
                    style: crate::InlineStyleKind::Link,
                },
            ],
        }]
    );
}

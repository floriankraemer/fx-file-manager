//! The PROPFIND request body and the parser for its multi-status answer.

use quick_xml::Reader;
use quick_xml::escape::unescape;
use quick_xml::events::Event;
use std::time::SystemTime;

pub(super) const PROPFIND_BODY: &str = r#"<?xml version="1.0" encoding="utf-8"?><d:propfind xmlns:d="DAV:"><d:prop><d:resourcetype/><d:getcontentlength/><d:getlastmodified/><d:getetag/></d:prop></d:propfind>"#;

#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Resource {
    pub href: String,
    pub is_dir: bool,
    pub size: Option<u64>,
    pub modified: Option<SystemTime>,
}

#[derive(Clone, Copy)]
enum Field {
    Href,
    Length,
    Modified,
}

#[derive(Default)]
struct Collector {
    items: Vec<Resource>,
    current: Option<Resource>,
    field: Option<Field>,
    text: String,
}

impl Collector {
    fn start(&mut self, name: &str) {
        match name {
            "response" => self.current = Some(Resource::default()),
            "href" => self.begin(Field::Href),
            "getcontentlength" => self.begin(Field::Length),
            "getlastmodified" => self.begin(Field::Modified),
            "collection" => self.mark_collection(),
            _ => {}
        }
    }

    fn end(&mut self, name: &str) {
        match name {
            "response" => self.items.extend(self.current.take()),
            "href" | "getcontentlength" | "getlastmodified" => self.finish_field(),
            _ => {}
        }
    }

    fn begin(&mut self, field: Field) {
        self.field = Some(field);
        self.text.clear();
    }

    fn mark_collection(&mut self) {
        if let Some(resource) = &mut self.current {
            resource.is_dir = true;
        }
    }

    fn push_text(&mut self, text: &str) {
        if self.field.is_some() {
            self.text.push_str(text);
        }
    }

    fn finish_field(&mut self) {
        let (Some(field), Some(resource)) = (self.field.take(), self.current.as_mut()) else {
            return;
        };
        let value = self.text.trim();
        match field {
            Field::Href => resource.href = value.to_owned(),
            Field::Length => resource.size = value.parse().ok(),
            Field::Modified => resource.modified = httpdate::parse_http_date(value).ok(),
        }
    }
}

pub(super) fn parse_multistatus(xml: &str) -> Result<Vec<Resource>, String> {
    let mut reader = Reader::from_str(xml);
    let mut collector = Collector::default();
    loop {
        match reader
            .read_event()
            .map_err(|e| format!("malformed XML: {e}"))?
        {
            Event::Start(e) => collector.start(e.local_name().as_ref()),
            Event::Empty(e) => {
                collector.start(e.local_name().as_ref());
                collector.end(e.local_name().as_ref());
            }
            Event::End(e) => collector.end(e.local_name().as_ref()),
            Event::Text(t) => collector.push_text(&t),
            Event::GeneralRef(r) => collector.push_text(&resolve_reference(&r)),
            Event::Eof => return Ok(collector.items),
            _ => {}
        }
    }
}

fn resolve_reference(name: &str) -> String {
    let entity = format!("&{name};");
    unescape(&entity).map_or_else(|_| entity.clone(), |text| text.into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::UNIX_EPOCH;

    const SAMPLE: &str = r#"<?xml version="1.0"?>
<D:multistatus xmlns:D="DAV:">
  <D:response>
    <D:href>/dav/</D:href>
    <D:propstat><D:prop><D:resourcetype><D:collection/></D:resourcetype><D:getcontentlength/></D:prop></D:propstat>
  </D:response>
  <D:response>
    <D:href>/dav/a&amp;b.txt</D:href>
    <D:propstat><D:prop>
      <D:resourcetype/>
      <D:getcontentlength>42</D:getcontentlength>
      <D:getlastmodified>Sun, 06 Nov 1994 08:49:37 GMT</D:getlastmodified>
    </D:prop></D:propstat>
  </D:response>
  <D:response>
    <D:href>/dav/sub/</D:href>
    <D:propstat><D:prop><D:resourcetype><D:collection></D:collection></D:resourcetype></D:prop></D:propstat>
  </D:response>
</D:multistatus>"#;

    #[test]
    fn parses_collections_files_sizes_and_times() {
        let items = parse_multistatus(SAMPLE).unwrap();
        assert_eq!(items.len(), 3);
        assert_eq!(
            (items[0].href.as_str(), items[0].is_dir, items[0].size),
            ("/dav/", true, None)
        );
        assert_eq!(
            (items[1].href.as_str(), items[1].is_dir, items[1].size),
            ("/dav/a&b.txt", false, Some(42))
        );
        assert_eq!(
            items[1].modified,
            Some(UNIX_EPOCH + std::time::Duration::from_secs(784_111_777))
        );
        assert!(items[2].is_dir);
    }

    #[test]
    fn works_with_any_namespace_prefix_or_none() {
        for xml in [
            r#"<d:multistatus xmlns:d="DAV:"><d:response><d:href>/x</d:href><d:propstat><d:prop><d:getcontentlength>3</d:getcontentlength></d:prop></d:propstat></d:response></d:multistatus>"#,
            r#"<multistatus xmlns="DAV:"><response><href>/x</href><propstat><prop><getcontentlength>3</getcontentlength></prop></propstat></response></multistatus>"#,
            r#"<ns0:multistatus xmlns:ns0="DAV:"><ns0:response><ns0:href> /x </ns0:href><ns0:propstat><ns0:prop><ns0:getcontentlength>3</ns0:getcontentlength></ns0:prop></ns0:propstat></ns0:response></ns0:multistatus>"#,
        ] {
            let items = parse_multistatus(xml).unwrap();
            assert_eq!(
                items,
                [Resource {
                    href: "/x".to_owned(),
                    is_dir: false,
                    size: Some(3),
                    modified: None
                }],
                "{xml}"
            );
        }
    }

    #[test]
    fn empty_or_invalid_lengths_and_dates_become_none() {
        let xml = r#"<d:multistatus xmlns:d="DAV:"><d:response><d:href>/x</d:href><d:getcontentlength>abc</d:getcontentlength><d:getlastmodified>yesterday</d:getlastmodified></d:response></d:multistatus>"#;
        let item = &parse_multistatus(xml).unwrap()[0];
        assert_eq!((item.size, item.modified), (None, None));
    }

    #[test]
    fn xml_entities_in_hrefs_are_resolved() {
        let xml = r#"<d:multistatus xmlns:d="DAV:"><d:response><d:href>/a&lt;b&gt;&quot;c&apos;&amp;d</d:href></d:response></d:multistatus>"#;
        assert_eq!(parse_multistatus(xml).unwrap()[0].href, "/a<b>\"c'&d");
    }

    #[test]
    fn a_document_without_responses_is_empty() {
        assert!(
            parse_multistatus(r#"<d:multistatus xmlns:d="DAV:"/>"#)
                .unwrap()
                .is_empty()
        );
        assert!(parse_multistatus("").unwrap().is_empty());
    }

    #[test]
    fn mismatched_tags_are_an_error() {
        assert!(
            parse_multistatus("<a><b></a>")
                .unwrap_err()
                .starts_with("malformed XML")
        );
    }

    #[test]
    fn collection_markers_outside_a_response_are_ignored() {
        assert!(
            parse_multistatus(r#"<d:multistatus xmlns:d="DAV:"><d:collection/></d:multistatus>"#)
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn the_request_body_is_well_formed_xml() {
        assert!(parse_multistatus(PROPFIND_BODY).is_ok());
    }
}

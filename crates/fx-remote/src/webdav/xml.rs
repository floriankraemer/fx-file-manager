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

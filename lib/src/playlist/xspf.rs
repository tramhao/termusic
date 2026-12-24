use anyhow::Result;
use quick_xml::Reader;
use quick_xml::events::Event;

use super::{PlaylistValue, push_xml_text};

#[derive(Debug, Clone, PartialEq)]
pub struct XSPFItem {
    /// According to the spec, a `track` MAY contain exactly one `title`
    pub title: Option<String>,
    /// According to the spec, a `track` MAY contain exactly one `location`, though we require one, otherwise the track is ignored
    pub location: PlaylistValue,
    /// According to the spec, a `track` MAY contain zero or more `identifier` (only last will be used here though)
    pub identifier: Option<String>,
}

/// A temporary storage to build a [`XSPFItem`] while still being in a element and not having all values
#[derive(Debug, Clone, PartialEq, Default)]
struct PrivateItem {
    pub title: Option<String>,
    pub location: Option<PlaylistValue>,
    pub identifier: Option<String>,
}

impl PrivateItem {
    /// Try to transform the current item into a [`XSPFItem`], on fail reset to default values for next loop
    fn try_into_xspf_item_and_reset(&mut self) -> Option<XSPFItem> {
        if let Some(location) = self.location.take() {
            return Some(XSPFItem {
                title: self.title.take(),
                location,
                identifier: self.identifier.take(),
            });
        }

        self.reset();

        None
    }

    /// Reset a self reference to be all the default value for the next loop
    #[inline]
    fn reset(&mut self) {
        *self = Self::default();
    }
}

/// XSPF or "XML Shareable Playlist Format", based on XML (as the name implies).
///
/// <https://www.xspf.org/spec>
pub fn decode(content: &str) -> Result<Vec<XSPFItem>> {
    let mut list: Vec<XSPFItem> = vec![];
    let mut current_item = PrivateItem::default();

    let mut reader = Reader::from_str(content);
    let mut xml_stack = Vec::with_capacity(4);
    // all text since the last start / end tag
    let mut text = String::new();
    let mut buf = Vec::new();
    let decoder = reader.decoder();
    loop {
        match reader.read_event_into(&mut buf) {
            // Ok(Event::Empty(ref e)) => {}
            Ok(Event::Start(ref e)) => {
                xml_stack.push(decoder.decode(e.name().as_ref())?.to_lowercase());
                text.clear();
            }
            Ok(Event::End(_)) => {
                let path = xml_stack.join("/");
                let value = text.trim();
                if !value.is_empty() {
                    match path.as_str() {
                        "playlist/tracklist/track/title" => {
                            current_item.title.replace(value.to_string());
                        }
                        "playlist/tracklist/track/location" => {
                            let mut p_value = PlaylistValue::try_from_str(value)?;
                            p_value.file_url_to_path()?;
                            current_item.location.replace(p_value);
                        }
                        "playlist/tracklist/track/identifier" => {
                            current_item.identifier.replace(value.to_string());
                        }
                        _ => (),
                    }
                }
                text.clear();

                if path == "playlist/tracklist/track" {
                    if let Some(transformed) = current_item.try_into_xspf_item_and_reset() {
                        list.push(transformed);
                    } else {
                        warn!("Element could not be transformed into a valid item, ignoring!");
                    }
                }
                xml_stack.pop();
            }
            Ok(ref e @ (Event::Text(_) | Event::CData(_) | Event::GeneralRef(_))) => {
                push_xml_text(&mut text, e, decoder)?;
            }
            Ok(Event::Eof) => break,
            Err(e) => {
                error!("Error at position {}: {e:?}", reader.buffer_position());
                break;
            }
            _ => (), // There are several other `Event`s we do not consider here
        }
        buf.clear();
    }

    Ok(list)
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;
    use reqwest::Url;

    #[test]
    fn xspf() {
        let s = r#"<?xml version="1.0" encoding="UTF-8"?>
<playlist version="1" xmlns="http://xspf.org/ns/0/">
    <trackList>
    <track>
        <title>Title</title>
        <identifier>Identifier</identifier>
        <location>http://this.is.an.example</location>
    </track>
    <track>
        <title>Title2</title>
        <identifier>Identifier2</identifier>
        <location>http://this.is.an.example2</location>
    </track>
    </trackList>
</playlist>"#;
        let items = decode(s);
        assert!(items.is_ok());
        let items = items.unwrap();
        assert_eq!(items.len(), 2);
        assert_eq!(
            items[0].location,
            PlaylistValue::Url(Url::parse("http://this.is.an.example").unwrap())
        );
        assert_eq!(items[0].title, Some("Title".to_string()));
        assert_eq!(items[0].identifier, Some("Identifier".to_string()));
        assert_eq!(
            items[1].location,
            PlaylistValue::Url(Url::parse("http://this.is.an.example2").unwrap())
        );
        assert_eq!(items[1].title, Some("Title2".to_string()));
        assert_eq!(items[1].identifier, Some("Identifier2".to_string()));
    }

    #[test]
    fn should_ignore_tracks_without_location() {
        let s = r#"<?xml version="1.0" encoding="UTF-8"?>
<playlist version="1" xmlns="http://xspf.org/ns/0/">
    <trackList>
    <track>
        <title>Title</title>
        <identifier>Identifier</identifier>
        <location>http://this.is.an.example</location>
    </track>
    <track>
        <title>Title2</title>
        <identifier>Identifier2</identifier>
    </track>
    <track>
        <title>Title3</title>
        <identifier>Identifier2</identifier>
        <location>http://this.is.an.example2</location>
    </track>
    </trackList>
</playlist>"#;
        let items = decode(s).unwrap();
        assert_eq!(items.len(), 2);
    }

    #[test]
    fn should_resolve_references() {
        let s = r#"<?xml version="1.0" encoding="UTF-8"?>
<playlist version="1" xmlns="http://xspf.org/ns/0/">
    <trackList>
    <track>
        <title>Rock &amp; Roll &#8211; Live</title>
        <identifier>a&lt;b</identifier>
        <location>http://this.is.an.example/?id=1&amp;format=mp3</location>
    </track>
    <track>
        <title><![CDATA[Rock & Roll]]></title>
        <location>
            /music/Simon &amp; Garfunkel/America.mp3
        </location>
    </track>
    </trackList>
</playlist>"#;
        let items = decode(s).unwrap();
        assert_eq!(
            items,
            [
                XSPFItem {
                    title: Some("Rock & Roll \u{2013} Live".to_string()),
                    location: PlaylistValue::Url(
                        Url::parse("http://this.is.an.example/?id=1&format=mp3").unwrap()
                    ),
                    identifier: Some("a<b".to_string()),
                },
                XSPFItem {
                    title: Some("Rock & Roll".to_string()),
                    location: PlaylistValue::Path("/music/Simon & Garfunkel/America.mp3".into()),
                    identifier: None,
                },
            ]
        );
    }
}
